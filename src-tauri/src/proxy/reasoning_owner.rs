//! Native reasoning tokens belong to the provider that produced them.
//!
//! On a same-format route the proxy forwards the client's history untouched,
//! so Anthropic thinking signatures and Responses `encrypted_content` reach
//! whichever provider serves the request. Another account or vendor rejects
//! them. This store remembers, per client session, which provider produced
//! the native reasoning in the history; a request to any other provider has
//! that reasoning removed first. Converted routes need none of this: their
//! reasoning travels in envelopes that `hub::scope` binds to the provider.
//! Gemini thought signatures are tied to the model, not the account, and
//! stay.

use std::{collections::HashMap, sync::Mutex};

use serde_json::Value;

use super::thinking_rectifier::rectify_anthropic_request;

/// Sessions remembered at once; the map is cleared when it grows past this.
const CAPACITY: usize = 4096;

#[derive(Debug, Default)]
pub struct ReasoningOwners {
    owners: Mutex<HashMap<String, String>>,
}

impl ReasoningOwners {
    fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<String, String>> {
        self.owners
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// The provider whose native reasoning `session` holds, if known.
    pub fn owner(&self, session: &str) -> Option<String> {
        self.lock().get(session).cloned()
    }

    /// Record that `provider_id` served `session` on a same-format route.
    pub fn record(&self, session: &str, provider_id: &str) {
        if session.is_empty() {
            return;
        }
        let mut owners = self.lock();
        if owners.len() >= CAPACITY && !owners.contains_key(session) {
            owners.clear();
        }
        owners.insert(session.to_string(), provider_id.to_string());
    }
}

/// Whether native reasoning in the history must go before it reaches
/// `provider_id`: it was produced by another provider, or, with no record,
/// this is a failover attempt and the history came from the provider tried
/// first.
pub fn foreign(owner: Option<&str>, provider_id: &str, failover: bool) -> bool {
    match owner {
        Some(owner) => owner != provider_id,
        None => failover,
    }
}

/// Remove native reasoning from a same-format request body. Returns whether
/// anything was removed.
pub fn strip_native(body: &mut Value) -> bool {
    let mut removed = false;
    if body.get("messages").is_some() {
        // Anthropic Messages: thinking blocks, and `thinking` itself when the
        // open tool turn has lost its leading thinking block.
        removed |= rectify_anthropic_request(body).applied;
    }
    if let Some(items) = body.get_mut("input").and_then(Value::as_array_mut) {
        let before = items.len();
        items.retain(|item| {
            item.get("type").and_then(Value::as_str) != Some("reasoning")
                || item.get("encrypted_content").is_none()
        });
        removed |= items.len() != before;
    }
    removed
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn foreign_follows_the_owner_then_the_attempt() {
        assert!(!foreign(Some("a"), "a", true));
        assert!(foreign(Some("a"), "b", false));
        assert!(!foreign(None, "a", false));
        assert!(foreign(None, "b", true));
    }

    #[test]
    fn store_records_and_bounds_sessions() {
        let owners = ReasoningOwners::default();
        owners.record("", "a");
        assert_eq!(owners.owner(""), None);
        owners.record("s", "a");
        owners.record("s", "b");
        assert_eq!(owners.owner("s").as_deref(), Some("b"));
        for index in 0..CAPACITY {
            owners.record(&format!("x{index}"), "a");
        }
        assert!(owners.lock().len() <= CAPACITY);
    }

    #[test]
    fn strips_anthropic_thinking_and_disables_thinking_for_an_open_tool_turn() {
        let mut body = json!({
            "thinking": {"type": "enabled", "budget_tokens": 1024},
            "messages": [
                {"role": "user", "content": "hi"},
                {"role": "assistant", "content": [
                    {"type": "thinking", "thinking": "t", "signature": "sig"},
                    {"type": "tool_use", "id": "c", "name": "f", "input": {}}
                ]},
                {"role": "user", "content": [{"type": "tool_result", "tool_use_id": "c", "content": "ok"}]}
            ]
        });
        assert!(strip_native(&mut body));
        assert_eq!(body["messages"][1]["content"].as_array().unwrap().len(), 1);
        assert!(body.get("thinking").is_none());
    }

    #[test]
    fn strips_responses_reasoning_items_with_ciphertext() {
        let mut body = json!({"input": [
            {"type": "reasoning", "encrypted_content": "x", "summary": []},
            {"type": "reasoning", "summary": []},
            {"type": "message", "role": "user", "content": "hi"}
        ]});
        assert!(strip_native(&mut body));
        assert_eq!(body["input"].as_array().unwrap().len(), 2);
        let mut plain = json!({"input": [{"type": "message", "role": "user", "content": "hi"}]});
        assert!(!strip_native(&mut plain));
    }
}
