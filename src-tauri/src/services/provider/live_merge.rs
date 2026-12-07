//! Prefer-incoming live-config merge primitives.
//!
//! These merges always prefer the incoming (cc-switch-tui) value and never surface
//! conflicts. The base-aware variants additionally retain user edits that
//! cc-switch-tui did not touch (a field is only changed when the incoming value
//! differs from the base), which is what the proxy-takeover backup merge relies
//! on. Provider switch/add/update writes are clean overwrites and do not use
//! these merges directly; the additive apps (OpenCode/Hermes/OpenClaw) and the
//! proxy takeover backup do.

use std::collections::HashMap;

use serde_json::Value;

use crate::app_config::AppType;
use crate::error::AppError;

/// Deep-merge `incoming` into `local`, preferring the incoming value on every
/// scalar mismatch. Keys present only in `local` are retained; keys present in
/// `incoming` are added or overwritten.
pub fn merge_json_live(
    _app_type: &AppType,
    target: impl Into<String>,
    local: Value,
    incoming: &Value,
) -> Result<Value, AppError> {
    let _ = target.into();
    let mut merged = local;
    merge_json_value(&mut merged, incoming);
    Ok(merged)
}

/// Base-aware deep merge that prefers incoming. A field is only changed when the
/// incoming value differs from the base, so user edits cc-switch-tui did not touch
/// are retained; cc-switch-tui's removals (keys in base but absent in incoming) are
/// applied.
pub fn merge_json_with_base_live(
    _app_type: &AppType,
    target: impl Into<String>,
    local: Value,
    base: &Value,
    incoming: &Value,
) -> Result<Value, AppError> {
    let _ = target.into();
    let mut merged = local;
    merge_json_value_with_base(&mut merged, Some(base), incoming);
    Ok(merged)
}

fn merge_json_value(local: &mut Value, incoming: &Value) {
    match (local, incoming) {
        (Value::Object(local_map), Value::Object(incoming_map)) => {
            for (key, incoming_value) in incoming_map {
                match local_map.get_mut(key) {
                    Some(local_value) => merge_json_value(local_value, incoming_value),
                    None => {
                        local_map.insert(key.clone(), incoming_value.clone());
                    }
                }
            }
        }
        (local_value, incoming_value) => {
            // Prefer-incoming: cc-switch-tui's value wins on a scalar mismatch.
            if local_value != incoming_value {
                *local_value = incoming_value.clone();
            }
        }
    }
}

fn merge_json_value_with_base(local: &mut Value, base: Option<&Value>, incoming: &Value) {
    if base.is_some_and(|base| base == incoming) {
        return;
    }

    match (local, base, incoming) {
        (Value::Object(local_map), base, Value::Object(incoming_map)) => {
            let base_map = base.and_then(Value::as_object);
            for (key, incoming_value) in incoming_map {
                match local_map.get_mut(key) {
                    Some(local_value) => merge_json_value_with_base(
                        local_value,
                        base_map.and_then(|map| map.get(key)),
                        incoming_value,
                    ),
                    None => {
                        let base_value = base_map.and_then(|map| map.get(key));
                        if let Some(base_value) = base_value {
                            if incoming_value == base_value {
                                // The user removed a key cc-switch-tui did not change;
                                // keep the user's removal.
                                continue;
                            }
                            // cc-switch-tui changed this key (prefer-incoming wins),
                            // so re-introduce it.
                            local_map.insert(key.clone(), incoming_value.clone());
                        } else {
                            local_map.insert(key.clone(), incoming_value.clone());
                        }
                    }
                }
            }
            if let Some(base_map) = base_map {
                for (key, base_value) in base_map {
                    if incoming_map.contains_key(key) {
                        continue;
                    }
                    let Some(local_value) = local_map.get(key) else {
                        continue;
                    };
                    if local_value == base_value {
                        local_map.remove(key);
                        continue;
                    }
                    // cc-switch-tui removed this key (it existed in base but not in
                    // incoming); prefer-incoming applies the removal.
                    local_map.remove(key);
                }
            }
        }
        (local_value, _base, incoming_value) => {
            // Prefer-incoming: cc-switch-tui's value always wins on a scalar mismatch,
            // regardless of whether the user diverged from the base.
            if local_value != incoming_value {
                *local_value = incoming_value.clone();
            }
        }
    }
}

/// Merge environment variables, preferring the incoming value on a key mismatch.
/// Keys present only in `local` are retained.
///
/// Retained as a prefer-incoming primitive even though no production caller uses
/// it today (Gemini `.env` is a full overwrite); kept for parity with the other
/// merge primitives and exercised by the unit tests.
#[allow(dead_code)]
pub fn merge_env_live(
    _app_type: &AppType,
    target: impl Into<String>,
    mut local: HashMap<String, String>,
    incoming: &HashMap<String, String>,
) -> Result<HashMap<String, String>, AppError> {
    let _ = target.into();
    for (key, incoming_value) in incoming {
        match local.get_mut(key) {
            Some(local_value) if local_value != incoming_value => {
                // Prefer-incoming: cc-switch-tui's value wins on a key mismatch.
                *local_value = incoming_value.clone();
            }
            Some(_) => {}
            None => {
                local.insert(key.clone(), incoming_value.clone());
            }
        }
    }
    Ok(local)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn json_merge_preserves_local_and_adds_incoming_nested_keys() {
        let local = json!({
            "env": {
                "LOCAL": "keep",
                "SAME": "value"
            }
        });
        let incoming = json!({
            "env": {
                "REMOTE": "add",
                "SAME": "value"
            }
        });

        let merged = merge_json_live(&AppType::Claude, "settings.json", local, &incoming).unwrap();

        assert_eq!(
            merged,
            json!({
                "env": {
                    "LOCAL": "keep",
                    "REMOTE": "add",
                    "SAME": "value"
                }
            })
        );
    }

    #[test]
    fn json_merge_prefers_incoming_on_scalar_difference() {
        let local = json!({ "env": { "MODEL": "local" } });
        let incoming = json!({ "env": { "MODEL": "incoming" } });

        let merged = merge_json_live(&AppType::Claude, "settings.json", local, &incoming).unwrap();

        assert_eq!(merged, json!({ "env": { "MODEL": "incoming" } }));
    }

    #[test]
    fn json_merge_prefers_incoming_for_multiple_differences() {
        let local = json!({
            "env": {
                "MODEL": "local",
                "TOKEN": "local-token"
            }
        });
        let incoming = json!({
            "env": {
                "MODEL": "incoming",
                "TOKEN": "incoming-token"
            }
        });

        let merged = merge_json_live(&AppType::Claude, "settings.json", local, &incoming).unwrap();

        assert_eq!(
            merged,
            json!({
                "env": {
                    "MODEL": "incoming",
                    "TOKEN": "incoming-token"
                }
            })
        );
    }

    #[test]
    fn json_merge_can_prefer_incoming_conflict() {
        let local = json!({ "array": ["local"] });
        let incoming = json!({ "array": ["incoming"] });

        let merged = merge_json_live(&AppType::Claude, "settings.json", local, &incoming).unwrap();

        assert_eq!(merged, json!({ "array": ["incoming"] }));
    }

    #[test]
    fn json_merge_with_base_updates_when_local_matches_base() {
        let base = json!({
            "options": {
                "baseURL": "https://old.example.com/v1",
                "apiKey": "sk-old"
            },
            "models": {
                "main": { "name": "Main" }
            }
        });
        let local = base.clone();
        let incoming = json!({
            "options": {
                "baseURL": "https://new.example.com/v1",
                "apiKey": "sk-new"
            },
            "models": {
                "main": { "name": "Main Updated" }
            }
        });

        let merged = merge_json_with_base_live(
            &AppType::OpenCode,
            "opencode.json provider.local",
            local,
            &base,
            &incoming,
        )
        .unwrap();

        assert_eq!(merged, incoming);
    }

    #[test]
    fn json_merge_with_base_prefers_incoming_when_local_and_incoming_changed() {
        let base = json!({
            "options": {
                "baseURL": "https://old.example.com/v1",
                "apiKey": "sk-old"
            }
        });
        let local = json!({
            "options": {
                "baseURL": "https://local.example.com/v1",
                "apiKey": "sk-old"
            }
        });
        let incoming = json!({
            "options": {
                "baseURL": "https://incoming.example.com/v1",
                "apiKey": "sk-new"
            }
        });

        let merged = merge_json_with_base_live(
            &AppType::OpenCode,
            "opencode.json provider.local",
            local,
            &base,
            &incoming,
        )
        .unwrap();

        // Prefer-incoming: cc-switch-tui's values win even where the user diverged.
        assert_eq!(
            merged.pointer("/options/baseURL").and_then(Value::as_str),
            Some("https://incoming.example.com/v1")
        );
        assert_eq!(
            merged.pointer("/options/apiKey").and_then(Value::as_str),
            Some("sk-new")
        );
    }

    #[test]
    fn json_merge_with_base_removes_deleted_incoming_keys_when_local_matches_base() {
        let base = json!({
            "npm": "@ai-sdk/openai-compatible",
            "options": {
                "baseURL": "https://old.example.com/v1"
            },
            "modalities": { "input": ["text", "image"] },
            "localOnly": true
        });
        let local = base.clone();
        let incoming = json!({
            "npm": "@ai-sdk/openai-compatible",
            "options": {
                "baseURL": "https://new.example.com/v1"
            },
            "localOnly": true
        });

        let merged = merge_json_with_base_live(
            &AppType::OpenCode,
            "opencode.json provider.vision",
            local,
            &base,
            &incoming,
        )
        .unwrap();

        assert!(merged.get("modalities").is_none());
        assert_eq!(
            merged.pointer("/options/baseURL").and_then(Value::as_str),
            Some("https://new.example.com/v1")
        );
        assert_eq!(merged.get("localOnly"), Some(&json!(true)));
    }

    #[test]
    fn json_merge_with_base_prefers_incoming_removal_when_changed_locally() {
        let base = json!({
            "modalities": { "input": ["text", "image"] }
        });
        let local = json!({
            "modalities": { "input": ["text"] }
        });
        let incoming = json!({});

        let merged = merge_json_with_base_live(
            &AppType::OpenCode,
            "opencode.json provider.vision",
            local,
            &base,
            &incoming,
        )
        .unwrap();

        // Prefer-incoming: cc-switch-tui removed the key, so the removal wins even
        // though the user had locally edited it.
        assert!(merged.get("modalities").is_none());
    }

    #[test]
    fn json_merge_with_base_preserves_live_deleted_key_when_incoming_matches_base() {
        let base = json!({
            "options": {
                "baseURL": "https://old.example.com/v1",
                "apiKey": "sk-old"
            }
        });
        let local = json!({
            "options": {
                "baseURL": "https://old.example.com/v1"
            }
        });
        let incoming = json!({
            "options": {
                "baseURL": "https://new.example.com/v1",
                "apiKey": "sk-old"
            }
        });

        let merged = merge_json_with_base_live(
            &AppType::OpenCode,
            "opencode.json provider.vision",
            local,
            &base,
            &incoming,
        )
        .unwrap();

        assert_eq!(
            merged.pointer("/options/baseURL").and_then(Value::as_str),
            Some("https://new.example.com/v1")
        );
        assert!(merged.pointer("/options/apiKey").is_none());
    }

    #[test]
    fn json_merge_with_base_prefers_incoming_when_live_deleted_key_and_incoming_changed() {
        let base = json!({
            "options": {
                "baseURL": "https://old.example.com/v1",
                "apiKey": "sk-old"
            }
        });
        let local = json!({
            "options": {
                "baseURL": "https://old.example.com/v1"
            }
        });
        let incoming = json!({
            "options": {
                "baseURL": "https://new.example.com/v1",
                "apiKey": "sk-new"
            }
        });

        let merged = merge_json_with_base_live(
            &AppType::OpenCode,
            "opencode.json provider.vision",
            local,
            &base,
            &incoming,
        )
        .unwrap();

        // Prefer-incoming: cc-switch-tui re-introduces apiKey (it changed it from
        // base) and updates baseURL.
        assert_eq!(
            merged.pointer("/options/baseURL").and_then(Value::as_str),
            Some("https://new.example.com/v1")
        );
        assert_eq!(
            merged.pointer("/options/apiKey").and_then(Value::as_str),
            Some("sk-new")
        );
    }

    #[test]
    fn env_merge_prefers_incoming_for_multiple_differences() {
        let local = HashMap::from([
            ("API_KEY".to_string(), "local".to_string()),
            ("BASE_URL".to_string(), "https://local.example".to_string()),
        ]);
        let incoming = HashMap::from([
            ("API_KEY".to_string(), "incoming".to_string()),
            (
                "BASE_URL".to_string(),
                "https://incoming.example".to_string(),
            ),
        ]);

        let merged = merge_env_live(&AppType::Gemini, ".env", local, &incoming).unwrap();

        assert_eq!(merged.get("API_KEY").map(String::as_str), Some("incoming"));
        assert_eq!(
            merged.get("BASE_URL").map(String::as_str),
            Some("https://incoming.example")
        );
    }

    #[test]
    fn json_merge_with_base_retains_user_edit_cc_switch_did_not_change() {
        // This is the proxy-takeover retention guarantee: a base-aware merge
        // keeps a user's live edit on any field cc-switch-tui did NOT change
        // (incoming == base), while still applying the fields cc-switch-tui did
        // change. No conflict is surfaced.
        let base = json!({
            "options": {
                "baseURL": "https://base.example/v1",
                "apiKey": "sk-base"
            }
        });
        // The user edited apiKey in the live file during the takeover session.
        let local = json!({
            "options": {
                "baseURL": "https://base.example/v1",
                "apiKey": "sk-user-edited"
            }
        });
        // cc-switch-tui only changed baseURL; apiKey is unchanged from base.
        let incoming = json!({
            "options": {
                "baseURL": "https://incoming.example/v1",
                "apiKey": "sk-base"
            }
        });

        let merged = merge_json_with_base_live(
            &AppType::Claude,
            "proxy live backup",
            local,
            &base,
            &incoming,
        )
        .unwrap();

        assert_eq!(
            merged.pointer("/options/baseURL").and_then(Value::as_str),
            Some("https://incoming.example/v1"),
            "cc-switch-tui's change to baseURL is applied"
        );
        assert_eq!(
            merged.pointer("/options/apiKey").and_then(Value::as_str),
            Some("sk-user-edited"),
            "the user's edit is retained where cc-switch-tui did not change the field"
        );
    }
}
