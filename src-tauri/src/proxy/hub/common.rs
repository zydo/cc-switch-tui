//! Format-neutral rules applied on the IR (history shape, arguments, client
//! quirks every encoder shares).

use std::collections::HashSet;

use serde_json::{json, Value};

use super::ir::{CallKind, Ext, Item, MediaSource, Part, Role};
use crate::proxy::error::ProxyError;
use crate::proxy::json_canonical::canonical_json_string;
use crate::proxy::tool_media;

pub const TOOL_RESULT_ERROR_MARKER: &str = "[cc-switch-tui:tool-result-error]";

pub fn invalid(message: impl Into<String>) -> ProxyError {
    ProxyError::InvalidRequest(message.into())
}

/// Canonical JSON text for tool arguments (H11).
pub fn canonical_args(value: &Value) -> String {
    canonical_json_string(value)
}

/// Normalizes an arguments string: empty means `{}`, JSON is canonicalized,
/// anything else is kept for [`parse_args`] to reject.
pub fn normalize_args(text: &str) -> String {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return "{}".into();
    }
    match serde_json::from_str::<Value>(trimmed) {
        Ok(value) => canonical_args(&value),
        Err(_) => text.to_string(),
    }
}

/// Parses call arguments as a JSON object. Anything else is an error naming
/// the call (D-5): history is never rewritten silently.
pub fn parse_args(arguments: &str, call_id: &str, name: &str) -> Result<Value, ProxyError> {
    let trimmed = arguments.trim();
    if trimmed.is_empty() {
        return Ok(json!({}));
    }
    match serde_json::from_str::<Value>(trimmed) {
        Ok(Value::Object(map)) => Ok(Value::Object(map)),
        Ok(_) => Err(invalid(crate::t!(
            format!("tool call {call_id} ({name}) in the history has arguments that are not a JSON object"),
            format!("历史中的工具调用 {call_id}（{name}）的参数不是 JSON 对象")
        ))),
        Err(error) => Err(invalid(crate::t!(
            format!("tool call {call_id} ({name}) in the history has invalid JSON arguments: {error}"),
            format!("历史中的工具调用 {call_id}（{name}）的参数不是合法 JSON：{error}")
        ))),
    }
}

/// Arguments for formats that carry an object: custom tools wrap their raw
/// input as `{"input": …}`.
pub fn call_input(item: &Item) -> Result<Value, ProxyError> {
    match item {
        Item::Call {
            arguments,
            kind: CallKind::Custom,
            ..
        } => Ok(json!({ super::tools::CUSTOM_INPUT_FIELD: arguments })),
        Item::Call {
            arguments,
            call_id,
            name,
            ..
        } => parse_args(arguments, call_id, name),
        _ => Ok(json!({})),
    }
}

/// Validates every call's arguments up front (D-5).
pub fn validate_calls(items: &[Item]) -> Result<(), ProxyError> {
    for item in items {
        if matches!(item, Item::Call { kind, .. } if *kind != CallKind::Custom) {
            call_input(item)?;
        }
    }
    Ok(())
}

/// Removes tool history a strict upstream would reject (H1): calls without a
/// result (a parallel turn is kept or dropped as a unit) and results whose
/// call is gone. Returns an error when nothing is left to send.
pub fn prune_tool_history(items: &mut Vec<Item>) -> Result<(), ProxyError> {
    restore_tool_search_calls(items);
    // Find each assistant turn's call ids and the results that answer it
    // before the next assistant turn starts.
    let mut keep = vec![true; items.len()];
    let mut index = 0;
    while index < items.len() {
        if !matches!(items[index], Item::Call { .. }) {
            if let Item::Output { .. } = items[index] {
                // A result not claimed by the preceding turn is an orphan.
                keep[index] = false;
            }
            index += 1;
            continue;
        }
        // Calls of this turn: contiguous assistant-side items.
        let start = index;
        let mut calls = Vec::new();
        while index < items.len() && items[index].role() == Role::Assistant {
            if let Item::Call { call_id, .. } = &items[index] {
                calls.push((index, call_id.clone()));
            }
            index += 1;
        }
        // Results up to the next assistant-side item.
        let mut answered = HashSet::new();
        let mut outputs = Vec::new();
        let mut scan = index;
        while scan < items.len() && items[scan].role() != Role::Assistant {
            if let Item::Output { call_id, .. } = &items[scan] {
                outputs.push((scan, call_id.clone()));
                answered.insert(call_id.clone());
            }
            scan += 1;
        }
        let ids: HashSet<String> = calls.iter().map(|(_, id)| id.clone()).collect();
        let complete = ids.iter().all(|id| answered.contains(id));
        for (position, _) in &calls {
            keep[*position] = complete;
        }
        for (position, call_id) in &outputs {
            keep[*position] = complete && ids.contains(call_id);
        }
        // Skip the results we just judged.
        let _ = start;
        while index < scan {
            if !matches!(items[index], Item::Output { .. }) {
                keep[index] = true;
            }
            index += 1;
        }
    }
    let mut position = 0;
    items.retain(|_| {
        let kept = keep[position];
        position += 1;
        kept
    });
    if !items.iter().any(|item| !item.role().is_system()) {
        return Err(invalid(crate::t!(
            "the request has no message left to send after removing tool results without a matching call",
            "移除没有对应调用的工具结果后，请求中已没有可发送的消息"
        )));
    }
    Ok(())
}

/// A client-executed `tool_search_output` may arrive without its call (the
/// client ran the search itself): give it the call it answers so the loaded
/// tools are not pruned away as an orphan result.
fn restore_tool_search_calls(items: &mut Vec<Item>) {
    let mut index = 0;
    while index < items.len() {
        if let Item::Output {
            call_id,
            kind: CallKind::ToolSearch,
            ..
        } = &items[index]
        {
            let answered = items[..index]
                .iter()
                .any(|item| matches!(item, Item::Call { call_id: id, .. } if id == call_id));
            if !answered {
                let call = Item::Call {
                    call_id: call_id.clone(),
                    id: None,
                    name: super::tools::TOOL_SEARCH_NAME.to_string(),
                    namespace: None,
                    arguments: "{}".to_string(),
                    kind: CallKind::ToolSearch,
                    signature: None,
                    ext: Ext::new(),
                };
                items.insert(index, call);
                index += 1;
            }
        }
        index += 1;
    }
}

/// Drops empty text parts and messages left empty (H4).
pub fn drop_empty_text(items: &mut Vec<Item>) {
    for item in items.iter_mut() {
        if let Item::Message { parts, .. } = item {
            parts.retain(|part| !matches!(part, Part::Text { text, .. } if text.is_empty()));
        }
    }
    items.retain(|item| !matches!(item, Item::Message { parts, .. } if parts.is_empty()));
}

/// Claude Code's `Read` tool rejects `pages: ""`, which non-Anthropic models
/// tend to send (T12). Only that exact value is removed.
pub fn clean_read_arguments(name: &str, arguments: &str) -> String {
    if name != "Read" {
        return arguments.to_string();
    }
    let Ok(Value::Object(mut map)) = serde_json::from_str::<Value>(arguments) else {
        return arguments.to_string();
    };
    if map.get("pages").and_then(Value::as_str) == Some("") {
        map.remove("pages");
        return canonical_args(&Value::Object(map));
    }
    arguments.to_string()
}

/// A Chat-shaped media part (as `tool_media` extracts them) in IR form.
pub fn part_from_chat_media(part: &Value) -> Option<Part> {
    match part.get("type").and_then(Value::as_str)? {
        "image_url" => {
            let image = part.get("image_url")?;
            let url = image
                .get("url")
                .and_then(Value::as_str)
                .or_else(|| image.as_str())?;
            Some(Part::Image {
                source: MediaSource::from_url(url),
                detail: image
                    .get("detail")
                    .and_then(Value::as_str)
                    .map(str::to_string),
                cache: None,
            })
        }
        "file" => {
            let file = part.get("file")?;
            let source = if let Some(data) = file.get("file_data").and_then(Value::as_str) {
                MediaSource::from_url(data)
            } else {
                MediaSource::FileId(file.get("file_id").and_then(Value::as_str)?.to_string())
            };
            Some(Part::File {
                source,
                filename: file
                    .get("filename")
                    .and_then(Value::as_str)
                    .map(str::to_string),
                cache: None,
            })
        }
        _ => None,
    }
}

/// A tool output value with its media recognized (M3, M5): text keeps its
/// bytes, media becomes parts.
pub fn tool_output_parts(value: &Value) -> (Vec<Part>, bool) {
    if let Some(plan) = tool_media::plan_chat_tool_output_media(value.clone()) {
        let mut parts = vec![Part::text(plan.tool_content)];
        parts.extend(plan.media_parts.iter().filter_map(part_from_chat_media));
        return (parts, false);
    }
    match value {
        Value::String(text) => (vec![Part::text(text.clone())], true),
        Value::Null => (vec![Part::text("")], true),
        other => (vec![Part::text(canonical_json_string(other))], false),
    }
}

/// All text of some parts, joined.
pub fn joined_text(parts: &[Part]) -> String {
    parts
        .iter()
        .filter_map(Part::as_text)
        .collect::<Vec<_>>()
        .join("")
}
