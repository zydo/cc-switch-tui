#![allow(clippy::await_holding_lock)]
#[path = "support.rs"]
mod support;
use axum::{
    http::Uri,
    response::{IntoResponse, Response},
    Json, Router,
};
use cc_switch_lib::{Database, Provider, ProxyService};
use serde_json::json;
use std::{sync::Arc, time::Duration};

async fn upstream(uri: Uri) -> Response {
    let response = json!({"modelVersion":"fixture-model","candidates":[{"content":{"parts":[{"text":"fixture ok"}]}}],"usageMetadata":{"promptTokenCount":100,"candidatesTokenCount":20,"totalTokenCount":120,"cachedContentTokenCount":30}});
    if uri.path().contains("streamGenerateContent") {
        (
            [("content-type", "text/event-stream")],
            format!("data: {response}\n\n"),
        )
            .into_response()
    } else if uri.path().contains("chat/completions") {
        Json(json!({"model":"fixture-model","choices":[{"message":{"role":"assistant","content":"fixture ok"},"finish_reason":"stop"}],"usage":{"prompt_tokens":100,"completion_tokens":20}})).into_response()
    } else {
        Json(response).into_response()
    }
}

#[tokio::test]
async fn agy_proxy_uses_native_step_ids_and_does_not_double_count_unidentified_chat() {
    let _guard = support::lock_test_mutex();
    support::reset_test_fs();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let server = tokio::spawn(async move {
        axum::serve(listener, Router::new().fallback(upstream))
            .await
            .unwrap();
    });
    let db = Arc::new(Database::memory().unwrap());
    for protocol in ["genai", "openai"] {
        let provider = Provider::with_id(
            protocol.into(),
            protocol.into(),
            json!({"env":{"GEMINI_API_KEY":"fixture","GOOGLE_GEMINI_BASE_URL":base},"gateway":{"wireProtocol":protocol,"models":["fixture-model"],"defaultModel":"fixture-model"}}),
            None,
        );
        db.save_provider("agy", &provider).unwrap();
    }
    db.set_current_provider("agy", "genai").unwrap();
    let service = ProxyService::new(db.clone());
    let mut config = service.get_config().await.unwrap();
    config.listen_address = "127.0.0.1".into();
    config.listen_port = 0;
    config.enable_logging = true;
    let info = service.start_with_runtime_config(config).await.unwrap();
    for (method, last) in [
        ("generateContent", 0),
        ("streamGenerateContent?alt=sse", 1),
        ("generateContent", 0),
    ] {
        let response=reqwest::Client::new().post(format!("http://127.0.0.1:{}/agy/v1beta/models/fixture-model%40high:{method}",info.port)).json(&json!({"contents":[{"role":"user","parts":[{"text":"Hello"}]}],"labels":{"cascade_id":"test-session","last_step_index":last}})).send().await.unwrap();
        assert!(response.status().is_success());
        assert!(response.text().await.unwrap().contains("fixture ok"));
    }
    for _ in 0..100 {
        if db
            .get_request_detail("agy:test-session:2")
            .unwrap()
            .is_some()
        {
            break;
        }
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let detail = db
        .get_request_detail("agy:test-session:1")
        .unwrap()
        .unwrap();
    assert_eq!(detail.request_model.as_deref(), Some("fixture-model@high"));
    assert_eq!(detail.input_tokens, 100);
    db.set_current_provider("agy", "openai").unwrap();
    let response = reqwest::Client::new()
        .post(format!(
            "http://127.0.0.1:{}/agy/v1/chat/completions",
            info.port
        ))
        .json(&json!({"model":"fixture-model","messages":[{"role":"user","content":"Hello"}]}))
        .send()
        .await
        .unwrap();
    assert!(response.status().is_success());
    let _ = response.text().await.unwrap();
    service.stop().await.unwrap();
    server.abort();
    let summary = db.get_usage_summary(None, None, Some("agy")).unwrap();
    assert_eq!(summary.total_requests, 2);
    assert_eq!(summary.total_input_tokens, 140);
    assert_eq!(summary.total_cache_read_tokens, 60);
    assert_eq!(summary.real_total_tokens, 240);
}

#[tokio::test]
async fn agy_failover_reaches_compatible_gateway_with_its_own_credentials() {
    use axum::{
        extract::State,
        http::{HeaderMap, StatusCode},
    };
    use std::sync::Mutex;
    async fn response(
        State(seen): State<Arc<Mutex<Vec<(String, String)>>>>,
        uri: Uri,
        headers: HeaderMap,
    ) -> Response {
        seen.lock().unwrap().push((
            uri.path().into(),
            headers
                .get("authorization")
                .unwrap()
                .to_str()
                .unwrap()
                .into(),
        ));
        if uri.path().contains("/fail/") {
            return (
                StatusCode::SERVICE_UNAVAILABLE,
                Json(json!({"error":{"message":"fixture unavailable"}})),
            )
                .into_response();
        }
        Json(json!({"modelVersion":"fixture-model","candidates":[{"content":{"parts":[{"text":"fallback ok"}]}}],"usageMetadata":{"promptTokenCount":10,"candidatesTokenCount":2,"totalTokenCount":12}})).into_response()
    }
    let _guard = support::lock_test_mutex();
    support::reset_test_fs();
    let seen = Arc::new(Mutex::new(Vec::new()));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let router = Router::new().fallback(response).with_state(seen.clone());
    let server = tokio::spawn(async move {
        axum::serve(listener, router).await.unwrap();
    });
    let db = Arc::new(Database::memory().unwrap());
    for (index, id, protocol, path) in [
        (0, "a", "genai", "fail"),
        (1, "wrong", "openai", "wrong"),
        (2, "b", "genai", "ok"),
    ] {
        let mut provider = Provider::with_id(
            id.into(),
            id.into(),
            json!({"env":{"GEMINI_API_KEY":format!("key-{id}"),"GOOGLE_GEMINI_BASE_URL":format!("{base}/{path}")},"gateway":{"wireProtocol":protocol}}),
            None,
        );
        provider.sort_index = Some(index);
        db.save_provider("agy", &provider).unwrap();
        db.add_to_failover_queue("agy", id).unwrap();
    }
    db.set_current_provider("agy", "a").unwrap();
    let mut app_config = db.get_proxy_config_for_app("agy").await.unwrap();
    app_config.enabled = true;
    app_config.auto_failover_enabled = true;
    db.update_proxy_config_for_app(app_config).await.unwrap();
    let service = ProxyService::new(db.clone());
    let mut config = service.get_config().await.unwrap();
    config.listen_address = "127.0.0.1".into();
    config.listen_port = 0;
    config.enable_logging = true;
    let info = service.start_with_runtime_config(config).await.unwrap();
    let result = reqwest::Client::new()
        .post(format!(
            "http://127.0.0.1:{}/agy/v1beta/models/fixture-model:generateContent",
            info.port
        ))
        .json(&json!({"contents":[],"labels":{"cascade_id":"failover","last_step_index":0}}))
        .send()
        .await
        .unwrap();
    assert!(result.status().is_success());
    assert!(result.text().await.unwrap().contains("fallback ok"));
    let attempts = seen.lock().unwrap().clone();
    assert!(attempts
        .iter()
        .any(|(path, key)| path.contains("/fail/") && key == "Bearer key-a"));
    assert!(attempts
        .iter()
        .any(|(path, key)| path.contains("/ok/") && key == "Bearer key-b"));
    assert!(!attempts.iter().any(|(path, _)| path.contains("/wrong/")));
    assert_eq!(
        db.get_request_detail("agy:failover:1")
            .unwrap()
            .unwrap()
            .provider_id,
        "b"
    );
    service.stop().await.unwrap();
    server.abort();
}
