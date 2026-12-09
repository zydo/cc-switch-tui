//! The ChatGPT (Codex) subscription backend's request contract, applied to a
//! Responses body whatever produced it.

use serde_json::{json, Value};

fn response_item_text(item: &Value) -> String {
    match item.get("content") {
        Some(Value::String(text)) => text.clone(),
        Some(Value::Array(parts)) => parts
            .iter()
            .filter_map(|part| part.get("text").and_then(Value::as_str))
            .collect::<Vec<_>>()
            .join("\n"),
        _ => String::new(),
    }
}

/// Codex subscription rejects `system` and `developer` items inside `input`.
/// Their text belongs in `instructions`.
fn fold_codex_system_input(body: &mut Value) {
    let Some(input) = body.get_mut("input").and_then(Value::as_array_mut) else {
        return;
    };
    let mut system_text = Vec::new();
    input.retain(|item| match item.get("role").and_then(Value::as_str) {
        Some("system" | "developer") => {
            let text = response_item_text(item);
            if !text.trim().is_empty() {
                system_text.push(text);
            }
            false
        }
        _ => true,
    });
    if system_text.is_empty() {
        return;
    }
    let extra = system_text.join("\n\n");
    let existing = body
        .get("instructions")
        .and_then(Value::as_str)
        .unwrap_or("")
        .trim();
    let merged = if existing.is_empty() {
        extra
    } else {
        format!("{existing}\n\n{extra}")
    };
    body["instructions"] = json!(merged);
}

/// Apply the Codex subscription backend contract to an existing Responses body.
pub(crate) fn normalize_codex_oauth_request(body: &mut Value, fast_mode: bool) {
    apply_codex_oauth_subscription_contract(body, fast_mode, true);
}

/// `/responses/compact` uses the same subscription contract, except Codex
/// rejects `stream: true` on that endpoint.
pub(crate) fn normalize_codex_oauth_compact_request(body: &mut Value, fast_mode: bool) {
    apply_codex_oauth_subscription_contract(body, fast_mode, false);
}

fn apply_codex_oauth_subscription_contract(body: &mut Value, fast_mode: bool, stream: bool) {
    // Handlers accept any JSON value; only an object carries the contract.
    if !body.is_object() {
        return;
    }
    fold_codex_system_input(body);
    body["store"] = json!(false);
    if fast_mode {
        body["service_tier"] = json!("priority");
    }
    let mut includes = body
        .get("include")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    if !includes
        .iter()
        .any(|v| v.as_str() == Some("reasoning.encrypted_content"))
    {
        includes.push(json!("reasoning.encrypted_content"));
    }
    body["include"] = json!(includes);
    if let Some(obj) = body.as_object_mut() {
        obj.remove("max_output_tokens");
        obj.remove("temperature");
        obj.remove("top_p");
        obj.entry("instructions".to_string()).or_insert(json!(""));
        obj.entry("tools".to_string()).or_insert(json!([]));
        obj.entry("parallel_tool_calls".to_string())
            .or_insert(json!(false));
        if stream {
            obj.insert("stream".to_string(), json!(true));
        } else {
            obj.remove("stream");
        }
    }
}
