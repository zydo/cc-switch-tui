use axum::{body::to_bytes, http::StatusCode};
use bytes::Bytes;
use futures::StreamExt;
use reqwest::header::{HeaderMap, HeaderValue, CONTENT_TYPE};
use serde_json::json;
use std::{io::Write, sync::Arc};

use super::*;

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

    let body = decode_buffered_response_body(&mut headers, Bytes::from(compressed));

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

#[tokio::test]
async fn codex_chat_buffered_success_converts_to_responses_shape() {
    let mut headers = HeaderMap::new();
    headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));

    let prepared = build_buffered_codex_chat_response(
        reqwest::StatusCode::OK,
        &headers,
        Bytes::from_static(
            br#"{"id":"chatcmpl_123","object":"chat.completion","created":1710000000,"model":"deepseek-chat","choices":[{"index":0,"message":{"role":"assistant","content":"hello"},"finish_reason":"stop"}],"usage":{"prompt_tokens":3,"completion_tokens":2,"total_tokens":5}}"#,
        ),
        Arc::new(Default::default()),
    )
    .await
    .expect("convert Chat success response");

    assert_eq!(prepared.response.status(), StatusCode::OK);
    let body: serde_json::Value =
        serde_json::from_slice(&buffered_body(prepared.response).await).expect("response json");
    assert_eq!(body["object"], "response");
    assert_eq!(body["model"], "deepseek-chat");
    assert_eq!(body["output"][0]["type"], "message");
    assert_eq!(body["output"][0]["content"][0]["text"], "hello");
    assert_eq!(body["usage"]["input_tokens"], 3);
    assert_eq!(body["usage"]["output_tokens"], 2);
}

#[tokio::test]
async fn codex_chat_buffered_response_restores_tool_context_identity() {
    let mut headers = HeaderMap::new();
    headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
    let request = json!({
        "model": "gpt-5.4",
        "tools": [{"type": "tool_search"}],
        "input": "Find Gmail tools"
    });
    let tool_context = transform_codex_chat::build_codex_tool_context_from_request(&request);

    let prepared = build_buffered_codex_chat_response_with_context(
        reqwest::StatusCode::OK,
        &headers,
        Bytes::from_static(
            br#"{"id":"chatcmpl_tool_search","object":"chat.completion","created":1710000000,"model":"gpt-5.4","choices":[{"index":0,"message":{"role":"assistant","tool_calls":[{"id":"call_tool_search_1","type":"function","function":{"name":"tool_search","arguments":"{\"query\":\"Gmail search emails\"}"}}]},"finish_reason":"tool_calls"}]}"#,
        ),
        Arc::new(Default::default()),
        tool_context,
    )
    .await
    .expect("convert Chat tool_search response");

    let body: serde_json::Value =
        serde_json::from_slice(&buffered_body(prepared.response).await).expect("response json");
    assert_eq!(body["output"][0]["type"], "tool_search_call");
    assert_eq!(body["output"][0]["call_id"], "call_tool_search_1");
    assert_eq!(
        body["output"][0]["arguments"]["query"],
        "Gmail search emails"
    );
}

#[tokio::test]
async fn codex_anthropic_buffered_success_converts_to_responses_shape() {
    let mut headers = HeaderMap::new();
    headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));

    let prepared = build_buffered_codex_anthropic_response_with_context(
        reqwest::StatusCode::OK,
        &headers,
        Bytes::from_static(
            br#"{"id":"msg_123","type":"message","role":"assistant","model":"claude-sonnet-4-6","content":[{"type":"text","text":"hello"}],"stop_reason":"end_turn","usage":{"input_tokens":3,"output_tokens":2}}"#,
        ),
        false,
        Default::default(),
    )
    .expect("convert Anthropic success response");

    assert_eq!(prepared.response.status(), StatusCode::OK);
    let body: serde_json::Value =
        serde_json::from_slice(&buffered_body(prepared.response).await).expect("response json");
    assert_eq!(body["object"], "response");
    assert_eq!(body["model"], "claude-sonnet-4-6");
    assert_eq!(body["output"][0]["type"], "message");
    assert_eq!(body["output"][0]["content"][0]["text"], "hello");
    assert_eq!(body["usage"]["input_tokens"], 3);
    assert_eq!(body["usage"]["output_tokens"], 2);
}

#[tokio::test]
async fn codex_anthropic_json_success_can_be_synthesized_as_responses_sse() {
    let mut headers = HeaderMap::new();
    headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));

    let prepared = build_buffered_codex_anthropic_response_with_context(
        reqwest::StatusCode::OK,
        &headers,
        Bytes::from_static(
            br#"{"id":"msg_stream","type":"message","role":"assistant","model":"claude-sonnet-4-6","content":[{"type":"text","text":"hello"}],"stop_reason":"end_turn","usage":{"input_tokens":3,"output_tokens":2}}"#,
        ),
        true,
        Default::default(),
    )
    .expect("synthesize Responses SSE");

    assert_eq!(
        prepared
            .response
            .headers()
            .get(CONTENT_TYPE)
            .and_then(|value| value.to_str().ok()),
        Some("text/event-stream")
    );
    let body = buffered_body(prepared.response).await;
    let body = String::from_utf8(body.to_vec()).expect("SSE text");
    assert!(body.contains("event: response.created"), "{body}");
    assert!(body.contains("event: response.output_text.delta"), "{body}");
    assert!(body.contains("event: response.completed"), "{body}");
}

#[tokio::test]
async fn codex_anthropic_buffered_error_converts_to_responses_error() {
    let mut headers = HeaderMap::new();
    headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));

    let prepared = build_buffered_codex_anthropic_response_with_context(
        reqwest::StatusCode::BAD_GATEWAY,
        &headers,
        Bytes::from_static(
            br#"{"type":"error","error":{"type":"overloaded_error","message":"upstream overloaded"}}"#,
        ),
        false,
        Default::default(),
    )
    .expect("convert Anthropic error response");

    assert_eq!(prepared.response.status(), StatusCode::BAD_GATEWAY);
    let body: serde_json::Value =
        serde_json::from_slice(&buffered_body(prepared.response).await).expect("response json");
    assert_eq!(body["error"]["type"], "overloaded_error");
    assert_eq!(body["error"]["message"], "upstream overloaded");
}

#[tokio::test]
async fn codex_chat_buffered_transform_strips_hop_by_hop_headers() {
    let mut headers = HeaderMap::new();
    headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json"));
    headers.insert(
        reqwest::header::CONNECTION,
        HeaderValue::from_static("x-trace-hop, keep-alive"),
    );
    headers.insert(
        reqwest::header::HeaderName::from_static("x-trace-hop"),
        HeaderValue::from_static("trace"),
    );
    headers.insert(
        reqwest::header::HeaderName::from_static("keep-alive"),
        HeaderValue::from_static("timeout=5"),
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

    let prepared = build_buffered_codex_chat_response(
        reqwest::StatusCode::OK,
        &headers,
        Bytes::from_static(
            br#"{"id":"chatcmpl_123","object":"chat.completion","created":1710000000,"model":"deepseek-chat","choices":[{"index":0,"message":{"role":"assistant","content":"hello"},"finish_reason":"stop"}]}"#,
        ),
        Arc::new(Default::default()),
    )
    .await
    .expect("convert Chat success response");

    let response_headers = prepared.response.headers();
    assert!(!response_headers.contains_key(reqwest::header::CONNECTION));
    assert!(!response_headers.contains_key("x-trace-hop"));
    assert!(!response_headers.contains_key("keep-alive"));
    assert!(!response_headers.contains_key("proxy-connection"));
    assert!(!response_headers.contains_key(reqwest::header::UPGRADE));
    assert!(!response_headers.contains_key(reqwest::header::CONTENT_ENCODING));
    assert_eq!(
        response_headers
            .get("x-stable-header")
            .and_then(|value| value.to_str().ok()),
        Some("kept")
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
async fn codex_chat_buffered_error_converts_non_json_body_to_responses_error() {
    let mut headers = HeaderMap::new();
    headers.insert(CONTENT_TYPE, HeaderValue::from_static("text/plain"));

    let prepared = build_buffered_codex_chat_response(
        reqwest::StatusCode::BAD_GATEWAY,
        &headers,
        Bytes::from_static(b"upstream unavailable"),
        Arc::new(Default::default()),
    )
    .await
    .expect("convert Chat error response");

    assert_eq!(prepared.response.status(), StatusCode::BAD_GATEWAY);
    assert_eq!(
        prepared
            .response
            .headers()
            .get(CONTENT_TYPE)
            .and_then(|value| value.to_str().ok()),
        Some("application/json")
    );
    let body: serde_json::Value =
        serde_json::from_slice(&buffered_body(prepared.response).await).expect("response json");
    assert_eq!(body["error"]["message"], "upstream unavailable");
    assert_eq!(body["error"]["type"], "upstream_error");
}

#[test]
fn agy_buffered_stream_fallback_keeps_json_usage_separate_from_sse_body() {
    let upstream = serde_json::json!({"id":"m","model":"actual-failover-model","content":[{"type":"text","text":"OK"}],"stop_reason":"end_turn","usage":{"input_tokens":11,"cache_read_input_tokens":7,"cache_creation_input_tokens":3,"output_tokens":5}});
    let result = super::build_buffered_agy_anthropic_response(
        reqwest::StatusCode::OK,
        &reqwest::header::HeaderMap::new(),
        bytes::Bytes::from(upstream.to_string()),
        true,
    )
    .unwrap();
    let logged: serde_json::Value =
        serde_json::from_slice(result.body_bytes.as_ref().unwrap()).unwrap();
    assert_eq!(logged["model"], "actual-failover-model");
    assert_eq!(logged["usage"]["prompt_tokens"], 21);
    assert_eq!(logged["usage"]["completion_tokens"], 5);
    assert_eq!(logged["usage"]["prompt_tokens_details"]["cached_tokens"], 7);
    assert_eq!(logged["usage"]["cache_creation_input_tokens"], 3);
    assert_eq!(
        result.response.headers()["content-type"],
        "text/event-stream"
    );
}

#[test]
fn subscription_buffered_sse_returns_json_with_tool_calls_and_usage() {
    let value = serde_json::json!({"id":"r1","model":"gpt-6.2-sol","status":"completed","output":[{"type":"function_call","id":"f1","call_id":"c1","name":"read","arguments":"{}"}],"usage":{"input_tokens":12,"output_tokens":3}});
    let wire = Bytes::from(format!(
        "event: response.completed\ndata: {}\n\n",
        serde_json::json!({"type":"response.completed","response":value})
    ));
    let headers = reqwest::header::HeaderMap::new();
    let grok = super::build_buffered_codex_subscription_response(
        reqwest::StatusCode::OK,
        &headers,
        wire.clone(),
    )
    .unwrap();
    let decoded: Value = serde_json::from_slice(grok.body_bytes.as_ref().unwrap()).unwrap();
    assert_eq!(decoded["output"][0]["call_id"], "c1");
    let agy = super::build_buffered_agy_subscription_response(
        reqwest::StatusCode::OK,
        &headers,
        wire,
        false,
    )
    .unwrap();
    let decoded: Value = serde_json::from_slice(agy.body_bytes.as_ref().unwrap()).unwrap();
    assert_eq!(
        decoded["choices"][0]["message"]["tool_calls"][0]["id"],
        "c1"
    );
    assert_eq!(decoded["usage"]["prompt_tokens"], 12);
}

#[tokio::test]
async fn subscription_chat_stream_preserves_fragmented_text_and_rejects_truncation() {
    let wire = concat!(
        "event: response.created\ndata: {\"type\":\"response.created\",\"response\":{\"id\":\"r\",\"model\":\"gpt-6.2-sol\"}}\n\n",
        "event: response.output_text.delta\ndata: {\"type\":\"response.output_text.delta\",\"delta\":\"你好\"}\n\n",
        "event: response.completed\ndata: {\"type\":\"response.completed\",\"response\":{\"id\":\"r\",\"status\":\"completed\",\"output\":[],\"usage\":{\"input_tokens\":9,\"output_tokens\":2}}}\n\n"
    );
    let input = futures::stream::iter(
        wire.as_bytes()
            .iter()
            .map(|b| Ok::<_, std::io::Error>(Bytes::copy_from_slice(&[*b])))
            .collect::<Vec<_>>(),
    );
    let intermediate =
        create_anthropic_sse_stream_from_responses(input, StreamCompletion::default());
    let stream = super::super::providers::agy_anthropic::stream(intermediate);
    tokio::pin!(stream);
    let mut output = String::new();
    while let Some(chunk) = stream.next().await {
        output.push_str(std::str::from_utf8(&chunk.unwrap()).unwrap());
    }
    assert!(output.contains("你好"));
    assert!(output.contains("[DONE]"));
    assert!(output.contains("prompt_tokens"));
    let input = futures::stream::iter(vec![Ok::<_,std::io::Error>(Bytes::from_static(b"event: response.created\ndata: {\"type\":\"response.created\",\"response\":{\"id\":\"r\"}}\n\n"))]);
    let completion = StreamCompletion::default();
    let stream = super::super::providers::agy_anthropic::stream(
        create_anthropic_sse_stream_from_responses(input, completion.clone()),
    );
    tokio::pin!(stream);
    let mut output = String::new();
    while let Some(chunk) = stream.next().await {
        output.push_str(std::str::from_utf8(&chunk.expect("stream chunk")).unwrap());
    }
    assert!(output.contains("stream_truncated"), "{output}");
    assert!(output.contains("[DONE]"), "{output}");
    assert!(
        completion.outcome().is_some_and(|outcome| outcome.is_err()),
        "truncated subscription stream must complete as an error"
    );
}

#[tokio::test]
async fn subscription_chat_stream_surfaces_upstream_error_text() {
    let wire = concat!(
        "event: response.created\ndata: {\"type\":\"response.created\",\"response\":{\"id\":\"r\",\"model\":\"gpt-6.2-sol\"}}\n\n",
        "event: response.failed\ndata: {\"type\":\"response.failed\",\"response\":{\"status\":\"failed\",\"error\":{\"type\":\"server_error\",\"message\":\"quota exhausted\"}}}\n\n"
    );
    let input = futures::stream::iter(vec![Ok::<_, std::io::Error>(Bytes::from(wire))]);
    let completion = StreamCompletion::default();
    let intermediate = create_anthropic_sse_stream_from_responses(input, completion.clone());
    let stream = super::super::providers::agy_anthropic::stream(intermediate);
    tokio::pin!(stream);
    let mut output = String::new();
    while let Some(chunk) = stream.next().await {
        output.push_str(std::str::from_utf8(&chunk.expect("stream chunk")).unwrap());
    }
    assert!(output.contains("\"error\""), "{output}");
    assert!(output.contains("quota exhausted"), "{output}");
    assert!(output.contains("[DONE]"), "{output}");
    assert_eq!(
        completion.outcome(),
        Some(Err("quota exhausted".to_string()))
    );
}

#[tokio::test]
async fn agy_anthropic_stream_error_event_records_failure() {
    let sse = "event: error\ndata: {\"type\":\"error\",\"error\":{\"type\":\"overloaded_error\",\"message\":\"overloaded\"}}\n\n";
    let completion = StreamCompletion::default();
    let stream = super::super::providers::agy_anthropic::stream_with_completion(
        futures::stream::iter(vec![Ok::<_, std::io::Error>(Bytes::from(sse))]),
        Some(completion.clone()),
    );
    tokio::pin!(stream);
    let mut output = String::new();
    while let Some(chunk) = stream.next().await {
        output.push_str(std::str::from_utf8(&chunk.expect("stream chunk")).unwrap());
    }
    assert!(output.contains("overloaded"), "{output}");
    assert_eq!(completion.outcome(), Some(Err("overloaded".to_string())));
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
