//! Binds reasoning envelopes to the provider that produced them.
//!
//! An envelope (see [`super::envelope`]) carries one provider's reasoning
//! through a client that speaks another format, so the next request can hand
//! it back. Reasoning only continues at the provider that produced it: another
//! account or vendor rejects the signature or ciphertext, or reads it as
//! someone else's thoughts. After a failover or a provider switch the client
//! still replays the old envelopes, so each envelope a client receives is
//! bound to the provider that served it, and a request gives an upstream only
//! the envelopes bound to that upstream's provider.
//!
//! Binding rewrites the envelope prefix `…-v1:` to `…-v1@<tag>:`, where the
//! tag is derived from the provider id. The envelope decoders only accept the
//! unbound prefix, so a bound envelope that is not admitted is never decoded.

use bytes::Bytes;
use serde_json::Value;

use super::envelope::{
    ANTHROPIC_IN_RESPONSES as ANTHROPIC_THINKING_ENCRYPTED_PREFIX,
    RESPONSES_IN_ANTHROPIC as OPENAI_REASONING_ITEM_PREFIX,
};

const PREFIXES: [&str; 2] = [
    OPENAI_REASONING_ITEM_PREFIX,
    ANTHROPIC_THINKING_ENCRYPTED_PREFIX,
];
/// Every envelope prefix starts with this, bound or not.
const MARKER: &[u8] = b"ccswitch-";

/// A short, stable tag for `provider_id` (64-bit FNV-1a). Not a secret: it
/// only has to tell providers apart.
pub(crate) fn tag(provider_id: &str) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in provider_id.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{hash:016x}")
}

/// The prefix of an envelope bound to `tag`: `…-v1:` becomes `…-v1@<tag>:`.
fn bound_prefix(prefix: &str, tag: &str) -> String {
    format!("{}@{tag}:", prefix.trim_end_matches(':'))
}

/// Bind every envelope in `bytes` (one or more whole JSON or SSE documents) to
/// `tag`. Bytes without an envelope are returned unchanged.
pub(crate) fn bind(bytes: Bytes, tag: &str) -> Bytes {
    if !contains(&bytes, MARKER) {
        return bytes;
    }
    let mut output = bytes.to_vec();
    for prefix in PREFIXES {
        output = replace_all(
            &output,
            prefix.as_bytes(),
            bound_prefix(prefix, tag).as_bytes(),
        );
    }
    Bytes::from(output)
}

/// Prepare a client request for `provider_id`: envelopes bound to it are
/// unbound for the decoders, and any other envelope (bound to another
/// provider, or unbound and so of unknown origin) is removed with the block
/// or item that carries it.
pub(crate) fn admit(body: &mut Value, provider_id: &str) {
    filter(body, Some(&tag(provider_id)));
}

/// Remove every envelope from a request that goes to an upstream of the
/// client's own format: no converted reasoning can travel there.
pub(crate) fn strip(body: &mut Value) {
    filter(body, None);
}

/// Bind the envelopes in a JSON value the hub wrote for a client.
pub(crate) fn bind_value(value: Value, tag: &str) -> Value {
    let Ok(bytes) = serde_json::to_vec(&value) else {
        return value;
    };
    let bound = bind(Bytes::from(bytes), tag);
    serde_json::from_slice(&bound).unwrap_or(value)
}

/// Bound envelopes have their own provider check during hub admission.
pub(crate) fn is_bound(value: &Value) -> bool {
    ["signature", "data", "encrypted_content"]
        .iter()
        .any(|key| {
            value.get(key).and_then(Value::as_str).is_some_and(|text| {
                PREFIXES.iter().any(|prefix| {
                    text.strip_prefix(prefix.trim_end_matches(':'))
                        .is_some_and(|suffix| suffix.starts_with('@'))
                })
            })
        })
}

fn filter(body: &mut Value, tag: Option<&str>) {
    // Anthropic Messages: thinking signatures and redacted thinking data.
    if let Some(messages) = body.get_mut("messages").and_then(Value::as_array_mut) {
        for message in messages {
            if let Some(blocks) = message.get_mut("content").and_then(Value::as_array_mut) {
                blocks.retain_mut(|block| {
                    ["signature", "data"]
                        .into_iter()
                        .all(|field| admit_field(block, field, tag))
                });
            }
        }
    }
    // OpenAI Responses: reasoning items' encrypted content.
    if let Some(items) = body.get_mut("input").and_then(Value::as_array_mut) {
        items.retain_mut(|item| admit_field(item, "encrypted_content", tag));
    }
}

/// Whether the value carrying `field` may stay; an envelope bound to `tag` is
/// unbound in place. Without a tag every envelope goes.
fn admit_field(value: &mut Value, field: &str, tag: Option<&str>) -> bool {
    let Some(text) = value.get(field).and_then(Value::as_str) else {
        return true;
    };
    for prefix in PREFIXES {
        let base = prefix.trim_end_matches(':');
        if !text.starts_with(base) {
            continue;
        }
        let Some(payload) = tag.and_then(|tag| text.strip_prefix(&bound_prefix(prefix, tag)))
        else {
            return false;
        };
        value[field] = Value::String(format!("{prefix}{payload}"));
        return true;
    }
    true
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack
        .windows(needle.len())
        .any(|window| window == needle)
}

fn replace_all(haystack: &[u8], from: &[u8], to: &[u8]) -> Vec<u8> {
    let mut output = Vec::with_capacity(haystack.len());
    let mut rest = haystack;
    while let Some(index) = rest.windows(from.len()).position(|window| window == from) {
        output.extend_from_slice(&rest[..index]);
        output.extend_from_slice(to);
        rest = &rest[index + from.len()..];
    }
    output.extend_from_slice(rest);
    output
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn envelope(prefix: &str, tag: Option<&str>) -> String {
        match tag {
            Some(tag) => format!("{}payload", bound_prefix(prefix, tag)),
            None => format!("{prefix}payload"),
        }
    }

    #[test]
    fn binding_marks_every_envelope_with_the_provider() {
        let tag = tag("p1");
        let text = format!(
            r#"{{"signature":"{}","encrypted_content":"{}","other":"sig"}}"#,
            envelope(OPENAI_REASONING_ITEM_PREFIX, None),
            envelope(ANTHROPIC_THINKING_ENCRYPTED_PREFIX, None)
        );
        let bound = bind(Bytes::from(text), &tag);
        let value: Value = serde_json::from_slice(&bound).unwrap();
        assert_eq!(
            value["signature"],
            envelope(OPENAI_REASONING_ITEM_PREFIX, Some(&tag))
        );
        assert_eq!(
            value["encrypted_content"],
            envelope(ANTHROPIC_THINKING_ENCRYPTED_PREFIX, Some(&tag))
        );
        assert_eq!(value["other"], "sig");
    }

    #[test]
    fn bytes_without_envelopes_are_untouched() {
        let bytes = Bytes::from_static(b"data: {\"x\":1}\n\n");
        assert_eq!(bind(bytes.clone(), "t"), bytes);
    }

    #[test]
    fn admit_keeps_own_envelopes_and_drops_others() {
        let own = tag("p1");
        let other = tag("p2");
        let mut body = json!({"messages": [{"role": "assistant", "content": [
            {"type": "thinking", "thinking": "a", "signature": envelope(OPENAI_REASONING_ITEM_PREFIX, Some(&own))},
            {"type": "thinking", "thinking": "b", "signature": envelope(OPENAI_REASONING_ITEM_PREFIX, Some(&other))},
            {"type": "redacted_thinking", "data": envelope(OPENAI_REASONING_ITEM_PREFIX, None)},
            {"type": "thinking", "thinking": "c", "signature": "native-signature"},
            {"type": "tool_use", "id": "t", "name": "f", "input": {}}
        ]}]});
        admit(&mut body, "p1");
        let blocks = body["messages"][0]["content"].as_array().unwrap();
        assert_eq!(blocks.len(), 3, "{blocks:?}");
        assert_eq!(
            blocks[0]["signature"],
            envelope(OPENAI_REASONING_ITEM_PREFIX, None)
        );
        assert_eq!(blocks[1]["signature"], "native-signature");
        assert_eq!(blocks[2]["type"], "tool_use");
    }

    #[test]
    fn admit_filters_responses_reasoning_items() {
        let own = tag("p1");
        let mut body = json!({"input": [
            {"type": "reasoning", "encrypted_content": envelope(ANTHROPIC_THINKING_ENCRYPTED_PREFIX, Some(&own))},
            {"type": "reasoning", "encrypted_content": envelope(ANTHROPIC_THINKING_ENCRYPTED_PREFIX, Some(&tag("p2")))},
            {"type": "reasoning", "encrypted_content": "native-ciphertext"},
            {"type": "function_call_output", "call_id": "c", "output": "ok"}
        ]});
        admit(&mut body, "p1");
        let items = body["input"].as_array().unwrap();
        assert_eq!(items.len(), 3, "{items:?}");
        assert_eq!(
            items[0]["encrypted_content"],
            envelope(ANTHROPIC_THINKING_ENCRYPTED_PREFIX, None)
        );
        assert_eq!(items[1]["encrypted_content"], "native-ciphertext");
    }

    #[test]
    fn strip_removes_every_envelope_but_keeps_native_reasoning() {
        let mut body = json!({"messages": [{"role": "assistant", "content": [
            {"type": "thinking", "thinking": "a", "signature": envelope(OPENAI_REASONING_ITEM_PREFIX, Some(&tag("p1")))},
            {"type": "thinking", "thinking": "b", "signature": envelope(OPENAI_REASONING_ITEM_PREFIX, None)},
            {"type": "thinking", "thinking": "c", "signature": "native-signature"}
        ]}]});
        strip(&mut body);
        let blocks = body["messages"][0]["content"].as_array().unwrap();
        assert_eq!(blocks.len(), 1, "{blocks:?}");
        assert_eq!(blocks[0]["signature"], "native-signature");
    }

    #[test]
    fn bind_value_binds_envelopes_inside_json() {
        let value = json!({"signature": envelope(OPENAI_REASONING_ITEM_PREFIX, None)});
        let bound = bind_value(value, "t");
        assert_eq!(
            bound["signature"],
            envelope(OPENAI_REASONING_ITEM_PREFIX, Some("t"))
        );
    }
}
