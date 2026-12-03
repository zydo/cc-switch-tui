#![allow(clippy::await_holding_lock)]
#[path = "support.rs"]
mod support;

use axum::{
    body::Body,
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::post,
    Json, Router,
};
use cc_switch_lib::{Database, Provider, ProxyService};
use serde_json::{json, Value};
use std::sync::Arc;
use support::{lock_test_mutex, reset_test_fs};

async fn upstream(headers: HeaderMap, Json(body): Json<Value>) -> Response {
    assert_eq!(headers["authorization"], "Bearer fixture-key");
    let streaming = body["stream"].as_bool().unwrap_or(false);
    let response = json!({
        "id":if streaming {"resp_grok_stream_usage"}else{"resp_grok_json_usage"},
        "object":"response","status":"completed","model":"grok-4.7",
        "output":[{"id":"msg_fixture","type":"message","role":"assistant","status":"completed","content":[{"type":"output_text","text":"fixture ok","annotations":[]}]}],
        "usage":{"input_tokens":100,"output_tokens":20,"total_tokens":120,
            "input_tokens_details":{"cached_tokens":30},"output_tokens_details":{"reasoning_tokens":4}}
    });
    if streaming {
        let events=format!("event: response.output_text.delta\ndata: {}\n\nevent: response.completed\ndata: {}\n\ndata: [DONE]\n\n",json!({"type":"response.output_text.delta","delta":"fixture ok","output_index":0,"content_index":0}),json!({"type":"response.completed","response":response}));
        Response::builder()
            .status(StatusCode::OK)
            .header("content-type", "text/event-stream")
            .body(Body::from(events))
            .unwrap()
    } else {
        Json(response).into_response()
    }
}

#[tokio::test]
async fn grok_responses_usage_is_recorded_for_json_and_sse() {
    let _guard = lock_test_mutex();
    reset_test_fs();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}/v1", listener.local_addr().unwrap());
    let server = tokio::spawn(async move {
        axum::serve(
            listener,
            Router::new().route("/v1/responses", post(upstream)),
        )
        .await
        .unwrap()
    });
    let db = Arc::new(Database::memory().unwrap());
    let provider = Provider::with_id(
        "grok-usage".into(),
        "Grok usage fixture".into(),
        json!({"config":format!("[models]\ndefault = \"fixture\"\n[model.fixture]\nmodel = \"grok-4.7\"\nname = \"Fixture\"\nbase_url = \"{base}\"\napi_key = \"fixture-key\"\napi_backend = \"responses\"\ncontext_window = 500000\n")}),
        None,
    );
    db.save_provider("grokbuild", &provider).unwrap();
    db.set_current_provider("grokbuild", &provider.id).unwrap();
    let service = ProxyService::new(db.clone());
    let mut config = service.get_config().await.unwrap();
    config.listen_address = "127.0.0.1".into();
    config.listen_port = 0;
    config.enable_logging = true;
    let info = service.start_with_runtime_config(config).await.unwrap();
    for streaming in [false, true] {
        let result = reqwest::Client::new()
            .post(format!(
                "http://127.0.0.1:{}/grokbuild/v1/responses",
                info.port
            ))
            .json(&json!({"model":"grok-4.7","input":"Hello","stream":streaming}))
            .send()
            .await
            .unwrap();
        assert!(result.status().is_success());
        assert!(result.text().await.unwrap().contains("fixture ok"));
    }
    let mut summary = db.get_usage_summary(None, None, Some("grokbuild")).unwrap();
    for _ in 0..100 {
        summary = db.get_usage_summary(None, None, Some("grokbuild")).unwrap();
        if summary.total_requests == 2 {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }
    service.stop().await.unwrap();
    server.abort();
    assert_eq!(summary.total_requests, 2);
    assert_eq!(
        summary.total_input_tokens, 140,
        "cached tokens must not be counted as fresh input"
    );
    assert_eq!(summary.total_output_tokens, 40);
    assert_eq!(summary.total_cache_read_tokens, 60);
    assert_eq!(
        summary.real_total_tokens, 240,
        "the same summary consumed by Usage must contain JSON and SSE traffic"
    );
}
