//! Opaque reasoning carried across formats.
//!
//! A client can only replay reasoning through its own opaque field: an
//! Anthropic thinking `signature` (or `redacted_thinking.data`), or a
//! Responses `encrypted_content`. Reasoning from another format travels in a
//! versioned envelope in that field and is unwrapped when the client sends it
//! back. `proxy/reasoning_scope.rs` binds envelopes to the provider that
//! produced them; the codecs here only see unbound envelopes.
//!
//! The prefixes and payloads are a wire contract with client histories that
//! already exist: never change them, only add new versions.

use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use serde_json::{json, Value};

use super::ir::Opaque;

/// A Responses `reasoning` item inside an Anthropic signature.
pub const RESPONSES_IN_ANTHROPIC: &str = "ccswitch-openai-reasoning-v1:";
/// An Anthropic thinking block inside a Responses `encrypted_content`.
pub const ANTHROPIC_IN_RESPONSES: &str = "ccswitch-anthropic-thinking-v1:";

/// Fields a Responses `reasoning` input item accepts; everything else the
/// backend emits is output-only and rejected on replay (also for envelopes
/// written before this rule).
const REPLAYABLE_REASONING_FIELDS: &[&str] = &["type", "id", "summary", "encrypted_content"];

pub fn sanitize_responses_item(item: &Value) -> Value {
    let mut sanitized = serde_json::Map::new();
    for field in REPLAYABLE_REASONING_FIELDS {
        if let Some(value) = item.get(*field) {
            sanitized.insert((*field).to_string(), value.clone());
        }
    }
    sanitized.insert("type".into(), json!("reasoning"));
    Value::Object(sanitized)
}

fn wrap(prefix: &str, value: &Value) -> String {
    let bytes = serde_json::to_vec(value).unwrap_or_default();
    format!("{prefix}{}", URL_SAFE_NO_PAD.encode(bytes))
}

fn unwrap(prefix: &str, text: &str) -> Option<Value> {
    let payload = text.strip_prefix(prefix)?;
    let bytes = URL_SAFE_NO_PAD.decode(payload.trim()).ok()?;
    serde_json::from_slice(&bytes).ok()
}

pub fn is_envelope(text: &str) -> bool {
    text.starts_with(RESPONSES_IN_ANTHROPIC) || text.starts_with(ANTHROPIC_IN_RESPONSES)
}

/// Reads an Anthropic signature (or redacted data) back into IR.
pub fn from_anthropic(signature: &str, redacted: bool) -> Option<Opaque> {
    if signature.is_empty() {
        return None;
    }
    if signature.starts_with(RESPONSES_IN_ANTHROPIC) {
        let item = unwrap(RESPONSES_IN_ANTHROPIC, signature)?;
        return (item.get("type").and_then(Value::as_str) == Some("reasoning"))
            .then(|| Opaque::ResponsesItem(sanitize_responses_item(&item)));
    }
    if is_envelope(signature) {
        return None;
    }
    Some(if redacted {
        Opaque::AnthropicRedacted(signature.to_string())
    } else {
        Opaque::AnthropicSignature(signature.to_string())
    })
}

/// Reads a Responses reasoning item back into IR; returns the opaque state and
/// the thinking text an Anthropic envelope carried.
pub fn from_responses(item: &Value) -> Option<(Opaque, Option<String>)> {
    let encrypted = item.get("encrypted_content").and_then(Value::as_str)?;
    if encrypted.is_empty() {
        return None;
    }
    if encrypted.starts_with(ANTHROPIC_IN_RESPONSES) {
        let block = unwrap(ANTHROPIC_IN_RESPONSES, encrypted)?;
        return match block.get("type").and_then(Value::as_str) {
            Some("thinking") => {
                let signature = block.get("signature").and_then(Value::as_str)?;
                let text = block
                    .get("thinking")
                    .and_then(Value::as_str)
                    .map(str::to_string);
                Some((Opaque::AnthropicSignature(signature.to_string()), text))
            }
            Some("redacted_thinking") => {
                let data = block.get("data").and_then(Value::as_str)?;
                Some((Opaque::AnthropicRedacted(data.to_string()), None))
            }
            _ => None,
        };
    }
    if is_envelope(encrypted) {
        return None;
    }
    Some((Opaque::ResponsesItem(sanitize_responses_item(item)), None))
}

/// The Anthropic block for reasoning: native when it came from Anthropic,
/// an envelope when it came from Responses, `None` when it cannot travel.
pub fn to_anthropic_block(text: &str, opaque: Option<&Opaque>) -> Option<Value> {
    match opaque {
        Some(Opaque::AnthropicSignature(signature)) => Some(json!({
            "type": "thinking", "thinking": text, "signature": signature
        })),
        Some(Opaque::AnthropicRedacted(data)) => {
            Some(json!({"type": "redacted_thinking", "data": data}))
        }
        Some(Opaque::ResponsesItem(item)) => Some(json!({
            "type": "thinking",
            "thinking": text,
            "signature": wrap(RESPONSES_IN_ANTHROPIC, &sanitize_responses_item(item)),
        })),
        None => None,
    }
}

/// The Responses reasoning item for reasoning: native when it came from
/// Responses, an envelope when it came from Anthropic.
pub fn to_responses_item(id: &str, text: &str, opaque: Option<&Opaque>) -> Option<Value> {
    let summary = if text.is_empty() {
        json!([])
    } else {
        json!([{"type": "summary_text", "text": text}])
    };
    match opaque {
        Some(Opaque::ResponsesItem(item)) => {
            let mut item = sanitize_responses_item(item);
            if item.get("id").is_none() && !id.is_empty() {
                item["id"] = json!(id);
            }
            if item.get("summary").is_none() {
                item["summary"] = summary;
            }
            Some(item)
        }
        Some(Opaque::AnthropicSignature(signature)) => Some(json!({
            "id": id,
            "type": "reasoning",
            "summary": summary,
            "encrypted_content": wrap(ANTHROPIC_IN_RESPONSES, &json!({
                "type": "thinking", "thinking": text, "signature": signature
            })),
        })),
        Some(Opaque::AnthropicRedacted(data)) => Some(json!({
            "id": id,
            "type": "reasoning",
            "summary": summary,
            "encrypted_content": wrap(ANTHROPIC_IN_RESPONSES, &json!({
                "type": "redacted_thinking", "data": data
            })),
        })),
        None => None,
    }
}

pub fn summary_text(item: &Value) -> String {
    let collect = |field: &str| {
        item.get(field)
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter(|part| {
                matches!(
                    part.get("type").and_then(Value::as_str),
                    Some("summary_text" | "reasoning_text")
                )
            })
            .filter_map(|part| part.get("text").and_then(Value::as_str))
            .collect::<String>()
    };
    let summary = collect("summary");
    if summary.is_empty() {
        collect("content")
    } else {
        summary
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn responses_item_round_trips_through_anthropic_signature() {
        let item = json!({"id": "rs_1", "type": "reasoning",
            "summary": [{"type": "summary_text", "text": "plan"}],
            "encrypted_content": "opaque", "status": "completed"});
        let (opaque, _) = from_responses(&item).unwrap();
        let block = to_anthropic_block("plan", Some(&opaque)).unwrap();
        let back = from_anthropic(block["signature"].as_str().unwrap(), false).unwrap();
        assert_eq!(
            back,
            Opaque::ResponsesItem(json!({"id": "rs_1", "type": "reasoning",
            "summary": [{"type": "summary_text", "text": "plan"}], "encrypted_content": "opaque"}))
        );
    }

    #[test]
    fn anthropic_thinking_round_trips_through_encrypted_content() {
        let opaque = Opaque::AnthropicSignature("sig".into());
        let item = to_responses_item("rs_x", "plan", Some(&opaque)).unwrap();
        assert!(item["encrypted_content"]
            .as_str()
            .unwrap()
            .starts_with(ANTHROPIC_IN_RESPONSES));
        let (back, text) = from_responses(&item).unwrap();
        assert_eq!(back, opaque);
        assert_eq!(text.as_deref(), Some("plan"));
    }

    #[test]
    fn legacy_envelope_fields_are_dropped() {
        let legacy = json!({"type": "reasoning", "id": "rs", "summary": [], "encrypted_content": "e",
            "status": "completed", "content": [{"type": "reasoning_text", "text": "x"}]});
        let signature = wrap(RESPONSES_IN_ANTHROPIC, &legacy);
        assert_eq!(
            from_anthropic(&signature, false),
            Some(Opaque::ResponsesItem(json!({
            "type": "reasoning", "id": "rs", "summary": [], "encrypted_content": "e"})))
        );
    }
}
