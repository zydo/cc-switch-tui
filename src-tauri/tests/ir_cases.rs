//! Acceptance corpus for the proxy's format conversion.
//!
//! Each file under `tests/ir_cases/<rule>/` is one case of a rule in
//! `docs/maintenance/ir-hub-acceptance.md`. A case runs through the real proxy
//! over HTTP against a mock upstream, so the corpus does not depend on how the
//! conversion is implemented: it was checked against the pairwise converters
//! and must hold for the IR hub that replaces them.
//!
//! Case file (JSON):
//!
//! ```text
//! {
//!   "doc": "what the case shows",
//!   "app": "claude" | "codex" | "grokbuild" | "gemini" | "agy",
//!   "client": "anthropic" | "chat" | "responses" | "gemini",   // optional, from app
//!   "upstream": "anthropic" | "openai_chat" | "openai_responses" | "gemini"
//!             | "codex_oauth" | "xai_oauth" | "copilot",
//!   "model": "upstream-model",                                  // optional
//!   "dialect": "deepseek",   // optional: the provider's dialect. Until dialects are
//!                            // declared, the runner maps it to what the old code
//!                            // sniffs (DeepSeek: the model name).
//!   "pending": "why the current proxy does not do this yet",    // optional
//!   "turns": [ turn, ... ]          // or the turn's fields at the top level
//! }
//! turn = {
//!   "stream": false,
//!   "request": { ...client body... },
//!   "upstream_reply": { "json": {...}, "status": 200 }
//!                   | { "sse": "raw event-stream text" }
//!                   | { "chunks": ["part", ...], "content_type": "text/event-stream" }
//!                   | { "text": "...", "status": 503 },
//!   "sent": { "/body/messages/0/role": "user", ... },           // first upstream request
//!   "upstream_calls": 1,                                        // optional
//!   "reply": { "/status": 200, "/body/content/0/text": "..." }  // what the client got
//! }
//! ```
//!
//! Expectations map a JSON Pointer to a matcher. A plain value matches by
//! subset: objects need the listed keys, arrays need the same length and
//! matching elements, scalars must be equal. `{"$absent": true}`,
//! `{"$exact": v}`, `{"$len": n}`, `{"$contains": v}` (substring, or an array
//! element matching `v`) and `{"$not": v}` are also understood; a missing
//! value satisfies `$absent` and `$not`.
//!
//! The upstream view is `{"path", "headers", "body"}`; the reply view is
//! `{"status", "content_type", "body"}` for JSON or `{"status", "content_type",
//! "events": [{"event", "data"}], "types": [...]}` for a stream, where `types`
//! lists each event's name (or its data `type`).
//!
//! `IR_CASES=<substring>` runs only matching cases.
#![allow(clippy::await_holding_lock)]

#[path = "support.rs"]
mod support;

#[path = "route_matrix/harness.rs"]
#[allow(dead_code)]
mod harness;
#[path = "route_matrix/spec.rs"]
mod spec;

use std::panic::AssertUnwindSafe;
use std::path::{Path, PathBuf};

use futures::FutureExt;

use cc_switch_lib::test_hooks::{self, OAuthKind};
use cc_switch_lib::AppType;
use serde_json::{json, Map, Value};

use harness::{parse_sse, ClientReply, Proxy, Reply, Seen, Upstream};
use spec::{Spec, Upstream as Up};

const CLIENT_KEY: &str = "client-placeholder-key";
const SUBSCRIPTION_TOKEN: &str = "ir-cases-subscription-token";

struct Case {
    path: PathBuf,
    value: Value,
}

fn load_cases() -> Vec<Case> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/ir_cases");
    let filter = std::env::var("IR_CASES").unwrap_or_default();
    let mut paths = Vec::new();
    collect(&root, &mut paths);
    paths.sort();
    paths
        .into_iter()
        .filter(|path| path.to_string_lossy().contains(&filter))
        .map(|path| {
            let text = std::fs::read_to_string(&path).expect("read case");
            let value = serde_json::from_str(&text)
                .unwrap_or_else(|error| panic!("{}: invalid JSON: {error}", path.display()));
            Case { path, value }
        })
        .collect()
}

fn collect(dir: &Path, paths: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect(&path, paths);
        } else if path.extension().is_some_and(|ext| ext == "json") {
            paths.push(path);
        }
    }
}

fn app_of(key: &str) -> AppType {
    match key {
        "claude" => AppType::Claude,
        "codex" => AppType::Codex,
        "grokbuild" => AppType::GrokBuild,
        "gemini" => AppType::Gemini,
        "agy" => AppType::Agy,
        other => panic!("unknown app {other}"),
    }
}

fn upstream_of(key: &str) -> Up {
    match key {
        "anthropic" => Up::Anthropic,
        "openai_chat" => Up::OpenAiChat,
        "openai_responses" => Up::OpenAiResponses,
        "gemini" => Up::Gemini,
        "codex_oauth" => Up::CodexOAuth,
        "xai_oauth" => Up::XaiOAuth,
        "copilot" => Up::Copilot,
        other => panic!("unknown upstream {other}"),
    }
}

fn default_client(app: &str) -> &'static str {
    match app {
        "claude" => "anthropic",
        "codex" | "grokbuild" => "responses",
        "gemini" => "gemini",
        "agy" => "chat",
        other => panic!("unknown app {other}"),
    }
}

fn client_path(app: &str, client: &str, model: &str, stream: bool) -> String {
    let gemini = |prefix: &str| {
        if stream {
            format!("{prefix}/v1beta/models/{model}:streamGenerateContent?alt=sse")
        } else {
            format!("{prefix}/v1beta/models/{model}:generateContent")
        }
    };
    match (app, client) {
        ("claude", _) => "/v1/messages".into(),
        ("codex", _) => "/v1/responses".into(),
        ("grokbuild", _) => "/grokbuild/v1/responses".into(),
        ("gemini", _) => gemini(""),
        ("agy", "gemini") => gemini("/agy"),
        ("agy", _) => "/agy/v1/chat/completions".into(),
        (app, _) => panic!("no client path for {app}"),
    }
}

fn client_headers(app: &str, client: &str) -> Vec<(&'static str, &'static str)> {
    let mut headers = match client {
        "anthropic" => vec![
            ("anthropic-version", "2023-06-01"),
            ("x-api-key", CLIENT_KEY),
        ],
        "gemini" => vec![("x-goog-api-key", CLIENT_KEY)],
        _ => vec![("authorization", "Bearer client-placeholder-key")],
    };
    match app {
        "claude" => headers.push(("x-claude-code-session-id", "ir-cases-claude-session")),
        "codex" => headers.push(("session_id", "ir-cases-codex-session-000001")),
        _ => {}
    }
    headers
}

fn wire_subscription(upstream: Up, base: &str) {
    let (origin, kind) = match upstream {
        Up::CodexOAuth => (spec::CODEX_OAUTH_ORIGIN, OAuthKind::Codex),
        Up::XaiOAuth => (spec::XAI_ORIGIN, OAuthKind::Xai),
        Up::Copilot => (spec::COPILOT_ORIGIN, OAuthKind::Copilot),
        _ => return,
    };
    test_hooks::set_upstream_rewrite(origin, base);
    let workspace = (kind == OAuthKind::Codex).then_some("ir-cases-workspace");
    test_hooks::set_oauth_token(kind, SUBSCRIPTION_TOKEN, workspace);
}

fn scripted(reply: &Value) -> Reply {
    let status = reply["status"].as_u64().unwrap_or(200) as u16;
    if let Some(json) = reply.get("json") {
        return Reply::Json(status, json.clone());
    }
    if let Some(sse) = reply["sse"].as_str() {
        return Reply::Sse(sse.to_string());
    }
    if let Some(chunks) = reply["chunks"].as_array() {
        let content_type = reply["content_type"]
            .as_str()
            .unwrap_or("text/event-stream")
            .to_string();
        let chunks = chunks
            .iter()
            .map(|chunk| match chunk {
                Value::String(text) => text.as_bytes().to_vec(),
                // Raw bytes, for splitting inside a UTF-8 character.
                Value::Array(bytes) => bytes
                    .iter()
                    .map(|byte| byte.as_u64().expect("byte") as u8)
                    .collect(),
                other => panic!("chunk must be a string or a byte array: {other}"),
            })
            .collect();
        return Reply::Chunks(content_type, chunks);
    }
    if let Some(text) = reply["text"].as_str() {
        return Reply::Text(status, text.to_string());
    }
    panic!("upstream_reply needs json, sse, chunks or text: {reply}");
}

fn upstream_view(seen: &Seen) -> Value {
    let headers: Map<String, Value> = seen
        .headers
        .iter()
        .map(|(name, value)| {
            (
                name.as_str().to_string(),
                json!(value.to_str().unwrap_or_default()),
            )
        })
        .collect();
    json!({"path": seen.path, "headers": headers, "body": seen.body})
}

fn reply_view(reply: &ClientReply) -> Value {
    let content_type = reply.content_type().to_string();
    if content_type.contains("text/event-stream") {
        let events: Vec<Value> = parse_sse(&reply.body)
            .into_iter()
            .map(|(event, data)| json!({"event": event, "data": data}))
            .collect();
        let types: Vec<Value> = events
            .iter()
            .map(|event| {
                event["event"]
                    .as_str()
                    .or_else(|| event["data"]["type"].as_str())
                    .map(|name| json!(name))
                    .unwrap_or(if event["data"].is_null() {
                        json!("[DONE]")
                    } else {
                        Value::Null
                    })
            })
            .collect();
        return json!({"status": reply.status, "content_type": content_type,
                      "events": events, "types": types});
    }
    let body = serde_json::from_str(&reply.body).unwrap_or_else(|_| json!(reply.body));
    json!({"status": reply.status, "content_type": content_type, "body": body})
}

/// Subset match: `expected` objects list required keys, arrays match
/// element-wise with the same length, scalars are equal.
fn matches(actual: &Value, expected: &Value, at: &str, errors: &mut Vec<String>) {
    if let Some(object) = expected.as_object() {
        if let Some((op, operand)) = object.iter().next().filter(|(key, _)| key.starts_with('$')) {
            match op.as_str() {
                "$exact" => {
                    if actual != operand {
                        errors.push(format!("{at}: expected exactly {operand}, got {actual}"));
                    }
                }
                "$len" => {
                    let len = actual
                        .as_array()
                        .map(Vec::len)
                        .or_else(|| actual.as_str().map(str::len))
                        .or_else(|| actual.as_object().map(Map::len));
                    if len != operand.as_u64().map(|n| n as usize) {
                        errors.push(format!("{at}: expected length {operand}, got {actual}"));
                    }
                }
                "$contains" => {
                    let found = match (actual, operand) {
                        (Value::String(text), Value::String(part)) => text.contains(part.as_str()),
                        (Value::Array(items), _) => items.iter().any(|item| {
                            let mut sink = Vec::new();
                            matches(item, operand, at, &mut sink);
                            sink.is_empty()
                        }),
                        _ => false,
                    };
                    if !found {
                        errors.push(format!("{at}: expected to contain {operand}, got {actual}"));
                    }
                }
                "$not" => {
                    let mut sink = Vec::new();
                    matches(actual, operand, at, &mut sink);
                    if sink.is_empty() {
                        errors.push(format!("{at}: expected not {operand}, got {actual}"));
                    }
                }
                "$absent" => errors.push(format!("{at}: expected absent, got {actual}")),
                other => errors.push(format!("{at}: unknown matcher {other}")),
            }
            return;
        }
        let Some(actual_object) = actual.as_object() else {
            errors.push(format!("{at}: expected an object, got {actual}"));
            return;
        };
        for (key, value) in object {
            let path = format!("{at}/{key}");
            match actual_object.get(key) {
                Some(found) => matches(found, value, &path, errors),
                None if value.get("$absent").is_some() || value.get("$not").is_some() => {}
                None => errors.push(format!("{path}: missing")),
            }
        }
        return;
    }
    if let Some(items) = expected.as_array() {
        let Some(actual_items) = actual.as_array() else {
            errors.push(format!("{at}: expected an array, got {actual}"));
            return;
        };
        if items.len() != actual_items.len() {
            errors.push(format!(
                "{at}: expected {} elements, got {}: {actual}",
                items.len(),
                actual_items.len()
            ));
            return;
        }
        for (index, (found, value)) in actual_items.iter().zip(items).enumerate() {
            matches(found, value, &format!("{at}/{index}"), errors);
        }
        return;
    }
    if actual != expected {
        errors.push(format!("{at}: expected {expected}, got {actual}"));
    }
}

fn check(view: &Value, expectations: &Value, label: &str, errors: &mut Vec<String>) {
    let Some(expectations) = expectations.as_object() else {
        return;
    };
    for (pointer, expected) in expectations {
        match view.pointer(pointer) {
            Some(actual) => matches(actual, expected, &format!("{label}{pointer}"), errors),
            // "Absent" and "not X" are both satisfied by a missing value.
            None if expected.get("$absent").is_some() || expected.get("$not").is_some() => {}
            None => errors.push(format!("{label}{pointer}: missing")),
        }
    }
}

async fn run(case: Value) -> Vec<String> {
    let app_key = case["app"].as_str().expect("app");
    let client = case["client"]
        .as_str()
        .unwrap_or_else(|| default_client(app_key));
    let upstream_kind = upstream_of(case["upstream"].as_str().expect("upstream"));
    let model = case["model"]
        .as_str()
        .unwrap_or(match case["dialect"].as_str() {
            Some("deepseek") => "deepseek-v4-flash",
            Some(other) => panic!("unknown dialect {other}"),
            None => "upstream-model",
        });
    let turns: Vec<Value> = match case.get("turns") {
        Some(Value::Array(turns)) => turns.clone(),
        _ => vec![case.clone()],
    };

    let upstream = Upstream::start().await;
    let spec = Spec::new("primary", upstream_kind, &upstream.base("primary")).model(model);
    let app = app_of(app_key);
    let proxy = Proxy::start(app.clone(), vec![spec::provider(app, &spec)]).await;
    wire_subscription(upstream_kind, &upstream.base("primary"));

    let mut errors = Vec::new();
    for (index, turn) in turns.iter().enumerate() {
        let label = if turns.len() > 1 {
            format!("turn {index} ")
        } else {
            String::new()
        };
        let stream = turn["stream"].as_bool().unwrap_or(false);
        if let Some(reply) = turn.get("upstream_reply") {
            upstream.reply(scripted(reply));
        }
        let before = upstream.seen().len();
        let reply = proxy
            .post(
                &client_path(app_key, client, model, stream),
                &client_headers(app_key, client),
                &turn["request"],
            )
            .await;
        let seen = upstream.seen();
        let calls = seen.len() - before;
        if let Some(expected) = turn["upstream_calls"].as_u64() {
            if calls as u64 != expected {
                errors.push(format!(
                    "{label}upstream_calls: expected {expected}, got {calls}"
                ));
            }
        }
        if turn.get("sent").is_some() {
            match seen.get(before) {
                Some(first) => check(
                    &upstream_view(first),
                    &turn["sent"],
                    &format!("{label}sent"),
                    &mut errors,
                ),
                None => errors.push(format!("{label}sent: no request reached the upstream")),
            }
        }
        let view = reply_view(&reply);
        check(&view, &turn["reply"], &format!("{label}reply"), &mut errors);
        if !errors.is_empty() {
            errors.push(format!(
                "{label}client got {}: {}",
                reply.status, reply.body
            ));
            if let Some(first) = seen.get(before) {
                errors.push(format!("{label}upstream got {}", first.body));
            }
            break;
        }
    }
    proxy.stop().await;
    errors
}

#[tokio::test]
async fn ir_cases() {
    let cases = load_cases();
    assert!(!cases.is_empty(), "no IR cases found");
    let mut failed = Vec::new();
    let mut pending_failed = 0;
    let mut pending_passed = Vec::new();
    for case in &cases {
        let name = case
            .path
            .strip_prefix(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/ir_cases"))
            .unwrap_or(&case.path)
            .display()
            .to_string();
        // A panicking case (bad fixture, unsupported route) fails alone.
        let errors = match AssertUnwindSafe(run(case.value.clone()))
            .catch_unwind()
            .await
        {
            Ok(errors) => errors,
            Err(panic) => vec![format!(
                "panicked: {}",
                panic
                    .downcast_ref::<String>()
                    .map(String::as_str)
                    .or_else(|| panic.downcast_ref::<&str>().copied())
                    .unwrap_or("?")
            )],
        };
        let pending = case.value.get("pending").is_some();
        match (errors.is_empty(), pending) {
            (true, false) => {}
            (true, true) => pending_passed.push(name),
            (false, true) => pending_failed += 1,
            (false, false) => failed.push(format!("{name}\n  {}", errors.join("\n  "))),
        }
    }
    println!(
        "ir cases: {} run, {} failed, {} pending (still failing), {} pending but passing",
        cases.len(),
        failed.len(),
        pending_failed,
        pending_passed.len()
    );
    for name in &pending_passed {
        println!("pending case now passes, drop its `pending`: {name}");
    }
    assert!(failed.is_empty(), "failed cases:\n{}", failed.join("\n"));
}
