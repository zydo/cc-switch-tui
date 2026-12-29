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

use std::sync::Mutex;

use serde_json::Value;

use super::{hub::scope::is_bound, thinking_rectifier::rectify_except};

/// Keep a bounded session history, scoped to the client app.
const CAPACITY: usize = 4096;

#[derive(Debug)]
enum History {
    Single(String),
    Mixed,
}

#[derive(Debug, Default)]
pub struct ReasoningOwners {
    owners: Mutex<indexmap::IndexMap<String, History>>,
}

impl ReasoningOwners {
    fn lock(&self) -> std::sync::MutexGuard<'_, indexmap::IndexMap<String, History>> {
        self.owners
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    pub fn foreign(&self, session: &str, provider_id: &str, untrusted_if_unknown: bool) -> bool {
        match self.lock().get(session) {
            Some(History::Single(id)) => id != provider_id,
            Some(History::Mixed) => true,
            None => untrusted_if_unknown,
        }
    }

    /// A successful switch cannot transfer ownership of older turns. Once
    /// mixed, native history stays ambiguous for the rest of the session.
    pub fn record(&self, session: &str, provider_id: &str, failover: bool) {
        let mut owners = self.lock();
        let history = match owners.shift_remove(session) {
            Some(History::Single(id)) if id == provider_id => History::Single(id),
            None if !failover => History::Single(provider_id.to_owned()),
            _ => History::Mixed,
        };
        if owners.len() >= CAPACITY {
            owners.shift_remove_index(0);
        }
        owners.insert(session.to_owned(), history);
    }
}

/// A resumed session may begin with history that predates this process.
pub fn has_native(body: &Value) -> bool {
    body.get("input")
        .and_then(Value::as_array)
        .is_some_and(|items| {
            items.iter().any(|item| {
                item["type"] == "reasoning"
                    && item.get("encrypted_content").is_some()
                    && !is_bound(item)
            })
        })
        || body
            .get("messages")
            .and_then(Value::as_array)
            .is_some_and(|messages| {
                messages.iter().any(|msg| {
                    msg.get("content")
                        .and_then(Value::as_array)
                        .is_some_and(|blocks| {
                            blocks.iter().any(|block| {
                                matches!(
                                    block.get("type").and_then(Value::as_str),
                                    Some("thinking" | "redacted_thinking")
                                ) && !is_bound(block)
                            })
                        })
                })
            })
}

/// Remove native reasoning from a same-format request body. Returns whether
/// anything was removed.
pub fn strip_native(body: &mut Value) -> bool {
    let mut removed = false;
    if body.get("messages").is_some() {
        // Anthropic Messages: thinking blocks, and `thinking` itself when the
        // open tool turn has lost its leading thinking block.
        removed |= rectify_except(body, is_bound).applied;
    }
    if let Some(items) = body.get_mut("input").and_then(Value::as_array_mut) {
        let before = items.len();
        items.retain(|item| {
            item.get("type").and_then(Value::as_str) != Some("reasoning")
                || item.get("encrypted_content").is_none()
                || is_bound(item)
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
    fn mixed_sessions_stay_ambiguous_and_capacity_is_bounded() {
        let owners = ReasoningOwners::default();
        assert!(owners.foreign("s", "b", true));
        owners.record("s", "a", false);
        assert!(!owners.foreign("s", "a", true));
        assert!(owners.foreign("s", "b", false));
        owners.record("s", "b", false);
        owners.record("s", "b", false);
        assert!(owners.foreign("s", "b", false));
        assert!(owners.foreign("s", "a", false));
        owners.record("new", "b", true);
        assert!(owners.foreign("new", "b", false));
        for index in 0..CAPACITY {
            owners.record(&format!("x{index}"), "a", false);
        }
        assert_eq!(owners.lock().len(), CAPACITY);
        assert!(
            owners.foreign("s", "b", true),
            "evicted history is untrusted"
        );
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
