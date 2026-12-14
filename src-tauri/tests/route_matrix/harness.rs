//! Mock upstream and proxy runner for the route matrix.
//!
//! Everything here talks to the proxy over HTTP through the public library API,
//! so these tests keep their meaning when the routing internals are rearranged.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard};

use axum::{
    body::{Body, Bytes},
    extract::State,
    http::{HeaderMap, Method, StatusCode, Uri},
    response::{IntoResponse, Response},
    Router,
};
use cc_switch_lib::{AppType, Database, Provider, ProxyService};
use futures::StreamExt;
use serde_json::Value;

use crate::support;

/// One scripted upstream reply.
#[derive(Clone)]
pub enum Reply {
    Json(u16, Value),
    /// Raw `text/event-stream` body.
    Sse(String),
    Text(u16, String),
    /// JSON or SSE, whichever the proxy asked for: a streaming request has
    /// `"stream": true` or targets Gemini `:streamGenerateContent`.
    ByStream(Value, String),
    /// Built from the request the upstream received.
    From(Arc<dyn Fn(&Seen) -> Reply + Send + Sync>),
    /// A body sent in separate chunks (to split events, lines or UTF-8
    /// characters across reads), with its content type.
    Chunks(String, Vec<Vec<u8>>),
}

/// A request the mock upstream received.
#[derive(Clone, Debug)]
pub struct Seen {
    pub method: Method,
    pub path: String,
    pub headers: HeaderMap,
    pub body: Value,
}

impl Seen {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(name).and_then(|value| value.to_str().ok())
    }
}

#[derive(Clone, Default)]
struct UpstreamState {
    seen: Arc<Mutex<Vec<Seen>>>,
    replies: Arc<Mutex<VecDeque<Reply>>>,
}

/// A local server standing in for every upstream of a test. Each provider gets
/// its own path prefix (`/<provider-id>`), so one server serves failover too.
pub struct Upstream {
    pub origin: String,
    state: UpstreamState,
    task: tokio::task::JoinHandle<()>,
}

async fn record_and_reply(
    State(state): State<UpstreamState>,
    method: Method,
    uri: Uri,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let body = if body.is_empty() {
        Value::Null
    } else {
        serde_json::from_slice(&body)
            .unwrap_or_else(|_| Value::String(String::from_utf8_lossy(&body).into_owned()))
    };
    let wants_stream = body["stream"] == true || uri.path().contains("streamGenerateContent");
    let seen = Seen {
        method,
        path: uri.path().to_string(),
        headers,
        body,
    };
    state.seen.lock().unwrap().push(seen.clone());
    let reply = state.replies.lock().unwrap().pop_front();
    let reply = match reply {
        Some(Reply::From(build)) => Some(build(&seen)),
        other => other,
    };
    let reply = match reply {
        Some(Reply::ByStream(json, sse)) => Some(if wants_stream {
            Reply::Sse(sse)
        } else {
            Reply::Json(200, json)
        }),
        other => other,
    };
    match reply {
        Some(Reply::Json(status, value)) => (
            StatusCode::from_u16(status).unwrap(),
            [("content-type", "application/json")],
            value.to_string(),
        )
            .into_response(),
        Some(Reply::Sse(text)) => (
            StatusCode::OK,
            [("content-type", "text/event-stream")],
            Body::from(text),
        )
            .into_response(),
        Some(Reply::Text(status, text)) => (
            StatusCode::from_u16(status).unwrap(),
            [("content-type", "text/plain")],
            text,
        )
            .into_response(),
        Some(Reply::Chunks(content_type, chunks)) => {
            let stream = futures::stream::iter(chunks).then(|chunk| async move {
                tokio::time::sleep(std::time::Duration::from_millis(5)).await;
                Ok::<_, std::io::Error>(Bytes::from(chunk))
            });
            (
                StatusCode::OK,
                [("content-type", content_type)],
                Body::from_stream(stream),
            )
                .into_response()
        }
        Some(Reply::ByStream(..) | Reply::From(_)) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            "route matrix: nested scripted reply",
        )
            .into_response(),
        None => (
            StatusCode::IM_A_TEAPOT,
            "route matrix: no scripted reply left",
        )
            .into_response(),
    }
}

impl Upstream {
    pub async fn start() -> Self {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind mock upstream");
        let origin = format!("http://{}", listener.local_addr().unwrap());
        let state = UpstreamState::default();
        let router = Router::new()
            .fallback(record_and_reply)
            .with_state(state.clone());
        let task = tokio::spawn(async move {
            let _ = axum::serve(listener, router).await;
        });
        Self {
            origin,
            state,
            task,
        }
    }

    /// Base URL for one provider: the origin plus its own path prefix.
    pub fn base(&self, prefix: &str) -> String {
        format!("{}/{prefix}", self.origin)
    }

    pub fn reply(&self, reply: Reply) -> &Self {
        self.state.replies.lock().unwrap().push_back(reply);
        self
    }

    pub fn seen(&self) -> Vec<Seen> {
        self.state.seen.lock().unwrap().clone()
    }
}

impl Drop for Upstream {
    fn drop(&mut self) {
        self.task.abort();
    }
}

/// A running proxy with its providers loaded for one app.
pub struct Proxy {
    pub service: ProxyService,
    pub db: Arc<Database>,
    pub origin: String,
    _guard: MutexGuard<'static, ()>,
}

pub struct ProxyOptions {
    /// Put every provider into the failover queue (in order) and enable it.
    pub failover: bool,
    /// Listen on every interface (0.0.0.0) instead of loopback only.
    pub listen_all: bool,
}

impl Proxy {
    /// Start a proxy for `app` with `providers`; the first one is current.
    pub async fn start(app: AppType, providers: Vec<Provider>) -> Self {
        Self::start_with(
            app,
            providers,
            ProxyOptions {
                failover: false,
                listen_all: false,
            },
        )
        .await
    }

    pub async fn start_with(app: AppType, providers: Vec<Provider>, options: ProxyOptions) -> Self {
        let guard = support::lock_test_mutex();
        support::reset_test_fs();
        let _home = support::ensure_test_home();
        cc_switch_lib::test_hooks::reset();

        let db = Arc::new(Database::memory().expect("memory database"));
        let app_key = app.as_str();
        for (index, provider) in providers.iter().enumerate() {
            let mut provider = provider.clone();
            provider.sort_index = Some(index);
            db.save_provider(app_key, &provider).expect("save provider");
        }
        let first = providers.first().expect("at least one provider");
        db.set_current_provider(app_key, &first.id)
            .expect("set current provider");
        if options.failover {
            for provider in &providers {
                db.add_to_failover_queue(app_key, &provider.id)
                    .expect("queue provider");
            }
            let mut app_proxy = db
                .get_proxy_config_for_app(app_key)
                .await
                .expect("app proxy config");
            app_proxy.enabled = true;
            app_proxy.auto_failover_enabled = true;
            db.update_proxy_config_for_app(app_proxy)
                .await
                .expect("enable failover");
        }
        db.set_app_proxy_preferred_port(app_key, 0)
            .expect("ephemeral app port");

        let service = ProxyService::new(db.clone());
        let mut config = service.get_config().await.expect("proxy config");
        config.listen_address = if options.listen_all {
            "0.0.0.0"
        } else {
            "127.0.0.1"
        }
        .into();
        config.listen_port = 0;
        let info = service
            .start_with_runtime_config(config)
            .await
            .expect("start proxy");
        Self {
            service,
            db,
            origin: format!("http://127.0.0.1:{}", info.port),
            _guard: guard,
        }
    }

    pub async fn post(&self, path: &str, headers: &[(&str, &str)], body: &Value) -> ClientReply {
        let mut request = reqwest::Client::new()
            .post(format!("{}{path}", self.origin))
            .json(body);
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        let response = request.send().await.expect("send request to proxy");
        let status = response.status().as_u16();
        let headers = response.headers().clone();
        let body = response.text().await.expect("read proxy response");
        ClientReply {
            status,
            headers,
            body,
        }
    }

    /// Rows of `proxy_request_logs` (export order), waiting briefly for
    /// `expected` rows because streamed requests are logged after the body ends.
    pub async fn request_logs(&self, expected: usize) -> Vec<Vec<String>> {
        let read = || -> Vec<Vec<String>> {
            self.db
                .export_sql_string()
                .expect("export database")
                .lines()
                .filter(|line| line.contains("INSERT INTO \"proxy_request_logs\""))
                .map(parse_insert_values)
                .collect()
        };
        for _ in 0..20 {
            let rows = read();
            if rows.len() >= expected {
                return rows;
            }
            tokio::time::sleep(std::time::Duration::from_millis(25)).await;
        }
        read()
    }

    pub async fn stop(self) {
        let _ = self.service.stop().await;
        cc_switch_lib::test_hooks::reset();
    }
}

/// What the client received from the proxy.
#[derive(Debug)]
pub struct ClientReply {
    pub status: u16,
    pub headers: reqwest::header::HeaderMap,
    pub body: String,
}

impl ClientReply {
    pub fn ok(&self) -> &Self {
        assert!(
            (200..300).contains(&self.status),
            "proxy returned {}: {}",
            self.status,
            self.body
        );
        self
    }

    pub fn json(&self) -> Value {
        serde_json::from_str(&self.body)
            .unwrap_or_else(|error| panic!("proxy body is not JSON ({error}): {}", self.body))
    }

    pub fn content_type(&self) -> &str {
        self.headers
            .get("content-type")
            .and_then(|value| value.to_str().ok())
            .unwrap_or_default()
    }
}

pub fn parse_sse(text: &str) -> Vec<(Option<String>, Value)> {
    let mut events = Vec::new();
    for block in text.replace("\r\n", "\n").split("\n\n") {
        let mut name = None;
        let mut data = String::new();
        for line in block.lines() {
            if let Some(rest) = line.strip_prefix("event:") {
                name = Some(rest.trim().to_string());
            } else if let Some(rest) = line.strip_prefix("data:") {
                if !data.is_empty() {
                    data.push('\n');
                }
                data.push_str(rest.trim_start());
            }
        }
        if data.is_empty() {
            continue;
        }
        let value = if data == "[DONE]" {
            Value::Null
        } else {
            serde_json::from_str(&data)
                .unwrap_or_else(|error| panic!("SSE data is not JSON ({error}): {data}"))
        };
        events.push((name, value));
    }
    events
}

/// `data:`-only SSE (OpenAI Chat, Gemini), optionally ending with `[DONE]`.
pub fn sse_data(events: &[Value], done: bool) -> String {
    let mut text: String = events
        .iter()
        .map(|event| format!("data: {event}\n\n"))
        .collect();
    if done {
        text.push_str("data: [DONE]\n\n");
    }
    text
}

/// Named SSE (Anthropic, OpenAI Responses): `event:` comes from each `type`.
pub fn sse_named(events: &[Value]) -> String {
    events
        .iter()
        .map(|event| {
            let name = event["type"].as_str().expect("event type");
            format!("event: {name}\ndata: {event}\n\n")
        })
        .collect()
}

pub fn assert_no_secret(reply: &ClientReply, secret: &str) {
    assert!(
        !reply.body.contains(secret),
        "proxy leaked an upstream credential to the client: {}",
        reply.body
    );
}

/// Values of one exported `INSERT ... VALUES (...)` line.
fn parse_insert_values(line: &str) -> Vec<String> {
    let values = &line[line.find("VALUES").expect("VALUES")..];
    let values = &values[values.find('(').expect("(") + 1..values.rfind(')').expect(")")];
    let mut parsed = Vec::new();
    let mut current = String::new();
    let mut in_quotes = false;
    let mut chars = values.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '\'' if in_quotes && chars.peek() == Some(&'\'') => {
                current.push('\'');
                chars.next();
            }
            '\'' => in_quotes = !in_quotes,
            ',' if !in_quotes => parsed.push(std::mem::take(&mut current).trim().to_string()),
            _ => current.push(ch),
        }
    }
    parsed.push(current.trim().to_string());
    parsed
}

/// Column positions in `proxy_request_logs` exports.
pub mod log_column {
    pub const PROVIDER_ID: usize = 1;
    pub const APP_TYPE: usize = 2;
    pub const INPUT_TOKENS: usize = 6;
    pub const OUTPUT_TOKENS: usize = 7;
    pub const STATUS_CODE: usize = 19;
}
