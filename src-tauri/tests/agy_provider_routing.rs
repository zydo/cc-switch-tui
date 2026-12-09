#![allow(clippy::await_holding_lock)]
#[path = "support.rs"]
mod support;
use axum::{
    extract::State,
    http::{HeaderMap, Uri},
    response::{IntoResponse, Response},
    Json, Router,
};
use cc_switch_lib::{Database, Provider, ProxyService};
use serde_json::{json, Value};
use std::sync::{Arc, Mutex};

#[tokio::test]
async fn agy_translates_anthropic_messages_and_streams_with_provider_credentials() {
    let _guard = support::lock_test_mutex();
    support::reset_test_fs();
    type Seen = Arc<Mutex<Vec<Value>>>;
    async fn upstream(
        State(seen): State<Seen>,
        uri: Uri,
        headers: HeaderMap,
        Json(body): Json<Value>,
    ) -> Response {
        assert_eq!(uri.path(), "/anthropic/v1/messages");
        assert_eq!(headers["x-api-key"], "upstream-secret");
        assert_eq!(headers["anthropic-version"], "2023-06-01");
        assert!(!headers.contains_key("authorization"));
        assert_eq!(body["system"][0]["text"], "rules");
        assert_eq!(body["tools"][0]["name"], "read");
        seen.lock().unwrap().push(body.clone());
        if body["stream"] == true && body["max_tokens"] != 101 {
            let events = [
                json!({"type":"message_start","message":{"id":"m","model":"fixture","usage":{"input_tokens":9}}}),
                json!({"type":"content_block_start","index":0,"content_block":{"type":"tool_use","id":"call","name":"read","input":{}}}),
                json!({"type":"content_block_delta","index":0,"delta":{"type":"input_json_delta","partial_json":"{\"path\":\"x\"}"}}),
                json!({"type":"message_delta","delta":{"stop_reason":"tool_use"},"usage":{"output_tokens":3}}),
                json!({"type":"message_stop"}),
            ];
            (
                [("content-type", "text/event-stream")],
                events
                    .iter()
                    .map(|e| format!("data: {e}\n\n"))
                    .collect::<String>(),
            )
                .into_response()
        } else {
            Json(json!({"id":"m","model":"fixture","type":"message","stop_reason":"tool_use","content":[{"type":"tool_use","id":"call","name":"read","input":{"path":"x"}}],"usage":{"input_tokens":9,"output_tokens":3}})).into_response()
        }
    }
    let seen: Seen = Arc::new(Mutex::new(vec![]));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}/anthropic", listener.local_addr().unwrap());
    let router = Router::new().fallback(upstream).with_state(seen.clone());
    let server = tokio::spawn(async move {
        axum::serve(listener, router).await.unwrap();
    });
    let db = Arc::new(Database::memory().unwrap());
    let provider = Provider::with_id(
        "anthropic".into(),
        "Anthropic".into(),
        json!({"env":{"GEMINI_API_KEY":"upstream-secret","GOOGLE_GEMINI_BASE_URL":base},"gateway":{"wireProtocol":"anthropic","models":["fixture"],"defaultModel":"fixture"}}),
        None,
    );
    db.save_provider("agy", &provider).unwrap();
    db.set_current_provider("agy", "anthropic").unwrap();
    let service = ProxyService::new(db);
    let mut config = service.get_config().await.unwrap();
    config.listen_address = "127.0.0.1".into();
    config.listen_port = 0;
    let info = service.start_with_runtime_config(config).await.unwrap();
    for (stream, buffered) in [(false, false), (true, false), (true, true)] {
        let r=reqwest::Client::new().post(format!("http://127.0.0.1:{}/agy/v1/chat/completions",info.port)).header("authorization","Bearer client-placeholder").json(&json!({"model":"fixture","stream":stream,"max_tokens":if buffered {101}else{42},"messages":[{"role":"system","content":"rules"},{"role":"user","content":"read x"}],"tools":[{"type":"function","function":{"name":"read","parameters":{"type":"object"}}}]})).send().await.unwrap();
        assert!(r.status().is_success(), "{}", r.text().await.unwrap());
        let text = r.text().await.unwrap();
        assert!(text.contains("tool_calls"), "{text}");
        assert!(text.contains("call"));
        assert!(!text.contains("upstream-secret"));
        if stream {
            assert!(text.contains("[DONE]"));
            if buffered {
                let event: Value = text
                    .lines()
                    .filter_map(|line| line.strip_prefix("data: "))
                    .filter_map(|data| serde_json::from_str::<Value>(data).ok())
                    .find(|event| event.pointer("/choices/0/delta/tool_calls").is_some())
                    .unwrap();
                assert_eq!(event["choices"][0]["delta"]["tool_calls"][0]["index"], 0);
            }
        } else {
            let body: Value = serde_json::from_str(&text).unwrap();
            assert_eq!(
                body["choices"][0]["message"]["tool_calls"][0]["function"]["arguments"],
                "{\"path\":\"x\"}"
            );
        }
    }
    assert_eq!(seen.lock().unwrap().len(), 3);
    service.stop().await.unwrap();
    server.abort();
}

#[tokio::test]
async fn agy_failover_adapts_each_chat_candidate_model_protocol_and_key() {
    use axum::http::StatusCode;
    let _guard = support::lock_test_mutex();
    support::reset_test_fs();
    type Seen = Arc<Mutex<Vec<(String, String)>>>;
    async fn upstream(
        State(seen): State<Seen>,
        uri: Uri,
        headers: HeaderMap,
        Json(body): Json<Value>,
    ) -> Response {
        seen.lock().unwrap().push((
            uri.path().into(),
            body["model"].as_str().unwrap_or_default().into(),
        ));
        if uri.path() == "/first/chat/completions" {
            assert_eq!(headers["authorization"], "Bearer first-key");
            assert!(!headers.contains_key("x-api-key"));
            assert_eq!(body["model"], "deepseek-model");
            return (StatusCode::SERVICE_UNAVAILABLE, "unavailable").into_response();
        }
        assert_eq!(uri.path(), "/second/v1/messages");
        assert_eq!(headers["x-api-key"], "second-key");
        assert!(!headers.contains_key("authorization"));
        assert_eq!(body["model"], "glm-model");
        Json(json!({"id":"m","model":"glm-model","content":[{"type":"text","text":"fallback-ok"}],"stop_reason":"end_turn","usage":{"input_tokens":8,"output_tokens":2}})).into_response()
    }
    let seen: Seen = Arc::new(Mutex::new(vec![]));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let router = Router::new().fallback(upstream).with_state(seen.clone());
    let task = tokio::spawn(async move {
        axum::serve(listener, router).await.unwrap();
    });
    let db = Arc::new(Database::memory().unwrap());
    for (id, protocol, path, model) in [
        ("first", "openai", "first", "deepseek-model"),
        ("second", "anthropic", "second", "glm-model"),
        ("third", "genai", "never", "gemini-model"),
    ] {
        let p = Provider::with_id(
            id.into(),
            id.into(),
            json!({"env":{"GEMINI_API_KEY":format!("{id}-key"),"GOOGLE_GEMINI_BASE_URL":format!("{base}/{path}")},"gateway":{"wireProtocol":protocol,"models":[model],"defaultModel":model}}),
            None,
        );
        assert!(
            cc_switch_lib::agy_config::can_route(&p),
            "{id}: {:?}",
            cc_switch_lib::agy_config::projection(&p)
        );
        db.save_provider("agy", &p).unwrap();
        db.add_to_failover_queue("agy", id).unwrap();
    }
    db.set_current_provider("agy", "first").unwrap();
    let mut config = db.get_proxy_config_for_app("agy").await.unwrap();
    config.enabled = true;
    config.auto_failover_enabled = true;
    db.update_proxy_config_for_app(config).await.unwrap();
    let app_config = db.get_proxy_config_for_app("agy").await.unwrap();
    assert!(
        app_config.auto_failover_enabled && app_config.max_retries > 0,
        "{app_config:?}"
    );
    let service = ProxyService::new(db);
    let mut config = service.get_config().await.unwrap();
    config.listen_address = "127.0.0.1".into();
    config.listen_port = 0;
    let info = service.start_with_runtime_config(config).await.unwrap();
    let response = reqwest::Client::new()
        .post(format!(
            "http://127.0.0.1:{}/agy/v1/chat/completions",
            info.port
        ))
        .json(&json!({"model":"deepseek-model","messages":[{"role":"user","content":"hello"}]}))
        .send()
        .await
        .unwrap();
    let status = response.status();
    let text = response.text().await.unwrap();
    assert!(
        status.is_success(),
        "status={status}, body={text}, attempts={:?}",
        seen.lock().unwrap()
    );
    let body: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(body["choices"][0]["message"]["content"], "fallback-ok");
    let attempts = seen.lock().unwrap().clone();
    assert!(attempts
        .iter()
        .any(|(path, _)| path == "/first/chat/completions"));
    assert!(attempts
        .iter()
        .any(|(path, model)| path == "/second/v1/messages" && model == "glm-model"));
    assert!(!attempts.iter().any(|(path, _)| path.contains("never")));
    service.stop().await.unwrap();
    task.abort();
}
