use axum::{body::to_bytes, http::StatusCode};
use bytes::Bytes;
use futures::StreamExt;
use reqwest::header::{HeaderMap, HeaderValue, CONTENT_TYPE};
use serde_json::json;
use std::io::Write;

use super::*;
use crate::proxy::error::ProxyError;

async fn buffered_body(response: Response) -> Bytes {
    to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("read buffered response body")
}

#[tokio::test]
async fn grok_subscription_stream_drops_events_the_client_cannot_deserialize() {
    let sse = "\
event: response.output_text.delta\n\
data: {\"type\":\"response.output_text.delta\",\"delta\":\"pong-sol\"}\n\
\n\
event: response.metadata\n\
data: {\"type\":\"response.metadata\",\"metadata\":{}}\n\
\n\
event: response.completed\n\
data: {\"type\":\"response.completed\",\"response\":{\"id\":\"r\",\"status\":\"completed\"}}\n\
\n";
    let completion = StreamCompletion::default();
    let stream = observe_subscription_responses_stream(
        futures::stream::iter(vec![Ok::<_, std::io::Error>(Bytes::from(sse))]),
        completion.clone(),
    );
    tokio::pin!(stream);
    let mut output = String::new();
    while let Some(chunk) = stream.next().await {
        output.push_str(&String::from_utf8(chunk.expect("stream chunk").to_vec()).unwrap());
    }
    assert!(!output.contains("response.metadata"), "{output}");
    assert!(output.contains("response.output_text.delta"), "{output}");
    assert!(output.contains("pong-sol"), "{output}");
    assert!(output.contains("response.completed"), "{output}");
    assert!(completion.outcome().unwrap().is_ok());
}

#[tokio::test]
async fn grok_subscription_stream_surfaces_a_direct_error_message() {
    let sse = "event: error\ndata: {\"type\":\"error\",\"message\":\"model not found\"}\n\n";
    let completion = StreamCompletion::default();
    let stream = observe_subscription_responses_stream(
        futures::stream::iter(vec![Ok::<_, std::io::Error>(Bytes::from(sse))]),
        completion.clone(),
    );
    tokio::pin!(stream);
    let mut failure = None;
    while let Some(chunk) = stream.next().await {
        if let Err(error) = chunk {
            failure = Some(error.to_string());
        }
    }
    assert_eq!(failure.as_deref(), Some("model not found"));
    assert!(!completion.outcome().unwrap().is_ok());
}

#[tokio::test]
async fn grok_subscription_stream_surfaces_a_cancelled_event_message() {
    let sse = "event: response.cancelled\ndata: {\"type\":\"response.cancelled\",\"response\":{\"status\":\"cancelled\",\"error\":{\"message\":\"cancelled by upstream\"}}}\n\n";
    let completion = StreamCompletion::default();
    let stream = observe_subscription_responses_stream(
        futures::stream::iter(vec![Ok::<_, std::io::Error>(Bytes::from(sse))]),
        completion.clone(),
    );
    tokio::pin!(stream);
    let mut failure = None;
    while let Some(chunk) = stream.next().await {
        if let Err(error) = chunk {
            failure = Some(error.to_string());
        }
    }
    assert_eq!(failure.as_deref(), Some("cancelled by upstream"));
    assert!(!completion.outcome().unwrap().is_ok());
}

#[tokio::test]
async fn grok_subscription_stream_falls_back_to_data_type_for_an_empty_event_field() {
    let sse = "event:\ndata: {\"type\":\"response.completed\",\"response\":{\"status\":\"completed\"}}\n\n";
    let completion = StreamCompletion::default();
    let stream = observe_subscription_responses_stream(
        futures::stream::iter(vec![Ok::<_, std::io::Error>(Bytes::from(sse))]),
        completion.clone(),
    );
    tokio::pin!(stream);
    let mut output = String::new();
    while let Some(chunk) = stream.next().await {
        output.push_str(&String::from_utf8(chunk.expect("stream chunk").to_vec()).unwrap());
    }
    assert!(output.contains("response.completed"), "{output}");
    assert!(completion.outcome().unwrap().is_ok());
}

#[test]
fn grok_response_event_allowlist_stays_sorted_for_binary_search() {
    // `grok_accepts_response_event` uses binary search; an out-of-order entry
    // would silently drop an event the client needs.
    assert!(GROK_RESPONSE_EVENTS
        .windows(2)
        .all(|pair| pair[0] < pair[1]));
}

#[test]
fn decode_buffered_response_body_decompresses_gzip_and_strips_entity_headers() {
    let payload = br#"{"ok":true}"#;
    let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    encoder.write_all(payload).expect("write gzip payload");
    let compressed = encoder.finish().expect("finish gzip payload");
    let mut headers = HeaderMap::new();
    headers.insert(
        reqwest::header::CONTENT_ENCODING,
        HeaderValue::from_static("gzip"),
    );
    headers.insert(
        reqwest::header::CONTENT_LENGTH,
        HeaderValue::from_static("999"),
    );
    headers.insert(
        reqwest::header::TRANSFER_ENCODING,
        HeaderValue::from_static("chunked"),
    );
    headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));

    let body = decode_buffered_response_body(&mut headers, Bytes::from(compressed))
        .expect("small gzip response stays under the cap");

    assert_eq!(body, Bytes::from_static(payload));
    assert!(!headers.contains_key(reqwest::header::CONTENT_ENCODING));
    assert!(!headers.contains_key(reqwest::header::CONTENT_LENGTH));
    assert!(!headers.contains_key(reqwest::header::TRANSFER_ENCODING));
    assert_eq!(
        headers
            .get(CONTENT_TYPE)
            .and_then(|value| value.to_str().ok()),
        Some("application/json")
    );
}

#[test]
fn buffered_response_stops_before_a_gzip_bomb_expands() {
    let payload = vec![0u8; 1024 * 1024];
    let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    encoder.write_all(&payload).expect("write gzip bomb");
    let compressed = encoder.finish().expect("finish gzip bomb");
    assert!(compressed.len() < 64 * 1024);
    let mut headers = HeaderMap::new();
    headers.insert(
        reqwest::header::CONTENT_ENCODING,
        HeaderValue::from_static("gzip"),
    );

    let error =
        decode_buffered_response_body_limited(&mut headers, Bytes::from(compressed), 64 * 1024)
            .expect_err("a gzip bomb must not be expanded");
    assert!(matches!(error, ProxyError::RequestFailed(_)));
}

#[tokio::test]
async fn collect_limited_body_stops_at_the_byte_cap() {
    let stream = futures::stream::unfold(0u8, |step| async move {
        match step {
            0 => Some((Ok(Bytes::from_static(b"abcd")), 1)),
            1 => Some((Ok(Bytes::from_static(b"e")), 2)),
            _ => panic!("the collector read past the chunk that crossed the cap"),
        }
    });
    tokio::pin!(stream);
    let error = collect_limited_body(stream, 4)
        .await
        .expect_err("the second chunk crosses the cap");
    assert!(matches!(error, LimitedBodyError::TooLarge(4)));

    let exact = futures::stream::iter(std::iter::once(Ok::<_, reqwest::Error>(
        Bytes::from_static(b"abcd"),
    )));
    let body = collect_limited_body(exact, 4)
        .await
        .expect("a body at the cap is kept");
    assert_eq!(body, Bytes::from_static(b"abcd"));
}

#[tokio::test]
async fn non_success_parse_failures_fall_back_to_upstream_response() {
    let mut headers = HeaderMap::new();
    headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));

    let prepared = build_buffered_json_response(
        reqwest::StatusCode::BAD_REQUEST,
        &headers,
        Bytes::from_static(br#"{not-json"#),
        |_| Ok(json!({"type": "error"})),
    )
    .expect("fallback to raw upstream response");

    assert_eq!(prepared.response.status(), StatusCode::BAD_REQUEST);
    assert_eq!(
        prepared
            .response
            .headers()
            .get(CONTENT_TYPE)
            .and_then(|value| value.to_str().ok()),
        Some("application/json")
    );
    assert_eq!(
        buffered_body(prepared.response).await,
        Bytes::from_static(br#"{not-json"#)
    );
}

#[tokio::test]
async fn non_success_transform_failures_fall_back_to_upstream_response() {
    let mut headers = HeaderMap::new();
    headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));

    let prepared = build_buffered_json_response(
        reqwest::StatusCode::BAD_REQUEST,
        &headers,
        Bytes::from_static(br#"{"message":"upstream rejected the request"}"#),
        |_| {
            Err(ProxyError::TransformError(
                "missing error envelope".to_string(),
            ))
        },
    )
    .expect("fallback to raw upstream response");

    assert_eq!(prepared.response.status(), StatusCode::BAD_REQUEST);
    assert_eq!(
        buffered_body(prepared.response).await,
        Bytes::from_static(br#"{"message":"upstream rejected the request"}"#)
    );
}

#[test]
fn non_success_non_transform_failures_preserve_original_proxy_error() {
    let headers = HeaderMap::new();
    let result = build_buffered_json_response(
        reqwest::StatusCode::BAD_REQUEST,
        &headers,
        Bytes::from_static(br#"{"message":"upstream rejected the request"}"#),
        |_| {
            Err(ProxyError::Timeout(
                "proxy transform pipeline broke".to_string(),
            ))
        },
    );

    match result {
        Ok(_) => panic!("non-transform errors must not fall back to upstream passthrough"),
        Err(ProxyError::Timeout(message)) => {
            assert_eq!(message, "proxy transform pipeline broke");
        }
        Err(other) => panic!("expected original proxy error, got {other:?}"),
    }
}

#[test]
fn success_parse_failures_use_proxy_request_failed_errors() {
    let headers = HeaderMap::new();
    let result = build_buffered_json_response(
        reqwest::StatusCode::OK,
        &headers,
        Bytes::from_static(br#"{not-json"#),
        |_| Ok(json!({"type": "message"})),
    );

    match result {
        Ok(_) => panic!("success responses should still fail on malformed upstream json"),
        Err(ProxyError::RequestFailed(message)) => {
            assert!(message.contains("parse upstream json failed"));
        }
        Err(other) => panic!("expected request failed error, got {other:?}"),
    }
}

#[test]
fn success_transform_failures_use_proxy_request_failed_errors() {
    let headers = HeaderMap::new();
    let result = build_buffered_json_response(
        reqwest::StatusCode::OK,
        &headers,
        Bytes::from_static(br#"{"message":"upstream accepted the request"}"#),
        |_| {
            Err(ProxyError::TransformError(
                "missing success envelope".to_string(),
            ))
        },
    );

    match result {
        Ok(_) => panic!("success responses must surface transform failures as proxy errors"),
        Err(ProxyError::RequestFailed(message)) => {
            assert!(message.contains("transform upstream json failed"));
            assert!(message.contains("missing success envelope"));
        }
        Err(other) => panic!("expected request failed error, got {other:?}"),
    }
}

#[tokio::test]
async fn non_success_standard_json_errors_can_still_transform() {
    let mut headers = HeaderMap::new();
    headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));

    let prepared = build_buffered_json_response(
        reqwest::StatusCode::BAD_REQUEST,
        &headers,
        Bytes::from_static(
            br#"{"error":{"message":"upstream rejected the request","type":"invalid_request_error"}}"#,
        ),
        |body| {
            assert_eq!(
                body,
                json!({
                    "error": {
                        "message": "upstream rejected the request",
                        "type": "invalid_request_error"
                    }
                })
            );
            Ok(json!({
                "type": "error",
                "error": {
                    "type": "invalid_request_error",
                    "message": "upstream rejected the request"
                }
            }))
        },
    )
    .expect("standard upstream json errors should still transform");

    assert_eq!(prepared.response.status(), StatusCode::BAD_REQUEST);
    let body: serde_json::Value =
        serde_json::from_slice(&buffered_body(prepared.response).await).expect("response json");
    assert_eq!(
        body,
        json!({
            "type": "error",
            "error": {
                "type": "invalid_request_error",
                "message": "upstream rejected the request"
            }
        })
    );
}

#[test]
fn buffered_passthrough_strips_hop_by_hop_headers() {
    let mut headers = HeaderMap::new();
    headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
    headers.insert(
        reqwest::header::CONNECTION,
        HeaderValue::from_static("x-trace-hop, upgrade"),
    );
    headers.insert(
        reqwest::header::HeaderName::from_static("x-trace-hop"),
        HeaderValue::from_static("trace"),
    );
    headers.insert(
        reqwest::header::HeaderName::from_static("proxy-connection"),
        HeaderValue::from_static("keep-alive"),
    );
    headers.insert(
        reqwest::header::UPGRADE,
        HeaderValue::from_static("websocket"),
    );
    headers.insert(
        reqwest::header::CONTENT_ENCODING,
        HeaderValue::from_static("gzip"),
    );
    headers.insert("x-stable-header", HeaderValue::from_static("kept"));

    let prepared = build_buffered_passthrough_response(
        reqwest::StatusCode::OK,
        &headers,
        Bytes::from_static(br#"{"ok":true}"#),
    )
    .expect("build passthrough response");

    let response_headers = prepared.response.headers();
    assert!(!response_headers.contains_key(reqwest::header::CONNECTION));
    assert!(!response_headers.contains_key("x-trace-hop"));
    assert!(!response_headers.contains_key("proxy-connection"));
    assert!(!response_headers.contains_key(reqwest::header::UPGRADE));
    assert_eq!(
        response_headers
            .get(reqwest::header::CONTENT_ENCODING)
            .and_then(|value| value.to_str().ok()),
        Some("gzip")
    );
    assert_eq!(
        response_headers
            .get("x-stable-header")
            .and_then(|value| value.to_str().ok()),
        Some("kept")
    );
}

#[tokio::test]
async fn grok_subscription_stream_preserves_bytes_and_requires_successful_terminal() {
    let delta = "data: {\"type\":\"response.output_text.delta\",\"delta\":\"hello\"}\n\n";
    for (ending, success) in [("",false), ("data: {\"type\":\"response.failed\",\"response\":{\"error\":{\"message\":\"failed\"}}}\n\n",false), ("data: {\"type\":\"response.completed\",\"response\":{\"status\":\"completed\"}}\n\n",true)] {
        let expected = format!("{delta}{ending}");
        let input = futures::stream::iter(vec![Ok::<_,std::io::Error>(Bytes::from(delta)),Ok(Bytes::from(ending))]);
        let completion = StreamCompletion::default();
        let stream = observe_subscription_responses_stream(input,completion.clone());
        tokio::pin!(stream);
        let mut bytes = Vec::new(); let mut failed = false;
        while let Some(chunk) = stream.next().await { match chunk {Ok(chunk)=>bytes.extend_from_slice(&chunk), Err(_)=>failed=true} }
        assert_eq!(bytes,expected.as_bytes());
        assert_eq!(failed,!success);
        assert_eq!(completion.outcome().unwrap().is_ok(),success);
    }
    // A final block that closes without its blank-line terminator is still a
    // completed generation; the stream appends the terminator it emits.
    let unterminated =
        "data: {\"type\":\"response.completed\",\"response\":{\"status\":\"completed\"}}";
    let input = futures::stream::iter(vec![Ok::<_, std::io::Error>(Bytes::from(format!(
        "{delta}{unterminated}"
    )))]);
    let completion = StreamCompletion::default();
    let stream = observe_subscription_responses_stream(input, completion.clone());
    tokio::pin!(stream);
    let mut bytes = Vec::new();
    let mut failed = false;
    while let Some(chunk) = stream.next().await {
        match chunk {
            Ok(chunk) => bytes.extend_from_slice(&chunk),
            Err(_) => failed = true,
        }
    }
    assert!(!failed);
    assert_eq!(bytes, format!("{delta}{unterminated}\n\n").as_bytes());
    assert!(completion.outcome().unwrap().is_ok());
}
