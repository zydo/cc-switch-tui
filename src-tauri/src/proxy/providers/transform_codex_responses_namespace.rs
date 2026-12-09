//! Codex `namespace` tool flattening for native Responses upstreams.
//!
//! Codex 0.142+ declares its plugin/MCP tools with a private Responses
//! extension shape — `{"type":"namespace","name":"mcp__x__","tools":[…]}` plus
//! `tool_search` — that the OpenAI ChatGPT backend understands but strict
//! third-party gateways (e.g. xAI's `api.x.ai/v1/responses`) reject with
//! `422 unknown variant "namespace"`. cc-switch-tui's Chat/Anthropic transforms
//! already unwrap these, but the *native* Responses passthrough sends them
//! verbatim.
//!
//! This module implements the request-side flatten + response-side restore for
//! that native path, mirroring the proven design of sub2api
//! (`pkg/apicompat/responses_namespace.go`):
//!
//! - **Request**: lift every `namespace` child into a top-level `function` tool
//!   whose name is the deterministic flat name `<namespace>__<child>` (with the
//!   same sha256 truncation used by the Chat path, so both layers agree), then
//!   rewrite namespace-qualified `function_call` items in the replayed `input`
//!   history to the flat name and drop a `namespace`-typed `tool_choice`.
//! - **Response**: restore the flat `function_call` names back to
//!   `{name, namespace}` so the Codex client can match the call against its own
//!   namespaced tool registry (streaming and non-streaming).
//!
//! Flatten and restore both derive their name map from the *same* request tools
//! via [`flatten_namespace_tool_name`], so the forwarder (flatten) and the
//! response handler (restore) stay consistent without threading state between
//! them.

use std::collections::HashMap;

use bytes::Bytes;
use futures::stream::{Stream, StreamExt};
use serde_json::{json, Value};

use crate::proxy::error::ProxyError;
use crate::proxy::hub::tools::flat_name as flatten_namespace_tool_name;
use crate::proxy::sse::{append_utf8_safe, strip_sse_field, take_sse_block};

/// Reverse map entry: a flattened tool name resolves back to its original
/// namespace and bare child name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct NamespacedName {
    pub namespace: String,
    pub name: String,
}

/// Build the flat-name → `{namespace, name}` restore map from a Codex Responses
/// request body. Used by the response handler to invert the request-side
/// flatten; derives names exactly as [`flatten_request_namespaces`] does.
pub(crate) fn namespace_restore_map(request_body: &Value) -> HashMap<String, NamespacedName> {
    let mut map = HashMap::new();
    for tool in request_tools(request_body) {
        if tool.get("type").and_then(Value::as_str) != Some("namespace") {
            continue;
        }
        let Some(namespace) = tool.get("name").and_then(Value::as_str) else {
            continue;
        };
        let namespace = namespace.trim();
        if namespace.is_empty() {
            continue;
        }
        for child in namespace_children(&tool) {
            if child.get("type").and_then(Value::as_str) != Some("function") {
                continue;
            }
            let Some(name) = child.get("name").and_then(Value::as_str) else {
                continue;
            };
            let name = name.trim();
            if name.is_empty() {
                continue;
            }
            let flat = flatten_namespace_tool_name(namespace, name);
            map.entry(flat).or_insert_with(|| NamespacedName {
                namespace: namespace.to_string(),
                name: name.to_string(),
            });
        }
    }
    if let Some(input) = request_body.get("input") {
        let _ = collect_history_names(input, &mut map, &Default::default());
    }
    map
}

/// Flatten Codex `namespace` tool declarations in a native Responses request
/// body into top-level `function` tools, rewrite namespace-qualified calls in
/// the `input` history, and neutralize a `namespace` `tool_choice`.
///
/// Returns `Ok(true)` when the body was rewritten. Returns a `TransformError`
/// when two distinct namespace children (or a child and a top-level tool)
/// collapse to the same flat name — the upstream could not disambiguate them,
/// so failing loudly beats silently dropping a tool (matches sub2api).
pub(crate) fn flatten_request_namespaces(body: &mut Value) -> Result<bool, ProxyError> {
    let tools = request_tools(body);
    let has_namespaces = tools
        .iter()
        .any(|tool| tool.get("type").and_then(Value::as_str) == Some("namespace"));
    let has_history = body.get("input").is_some_and(has_namespaced_calls);
    if !has_namespaces && !has_history {
        return Ok(false);
    }

    // Names already occupied by top-level function/custom tools; a namespace
    // child flattening onto one of these is an unrecoverable collision.
    let mut top_level = std::collections::HashSet::new();
    for tool in &tools {
        let typ = tool.get("type").and_then(Value::as_str).unwrap_or("");
        if typ == "function" || typ == "custom" {
            if let Some(name) = tool.get("name").and_then(Value::as_str) {
                let name = name.trim();
                if !name.is_empty() {
                    top_level.insert(name.to_string());
                }
            }
        }
    }

    // Ordinary historical calls can outlive their declaration as well. Reserve
    // their names before flattening any namespaced history, regardless of order.
    if let Some(input) = body.get("input") {
        collect_plain_history_names(input, &mut top_level);
    }

    // Validate flat-name uniqueness before mutating anything.
    let mut owners: HashMap<String, NamespacedName> = HashMap::new();
    for tool in &tools {
        if tool.get("type").and_then(Value::as_str) != Some("namespace") {
            continue;
        }
        let namespace = tool
            .get("name")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .ok_or_else(|| {
                ProxyError::TransformError(
                    crate::t!("namespace tool is missing its name", "命名空间工具缺少名称").into(),
                )
            })?;
        if tool
            .get("tools")
            .or_else(|| tool.get("children"))
            .and_then(Value::as_array)
            .is_none()
        {
            return Err(ProxyError::TransformError(
                crate::t!(
                    "namespace tool is missing its children",
                    "命名空间工具缺少子工具列表"
                )
                .into(),
            ));
        }
        for child in namespace_children(tool) {
            if child.get("type").and_then(Value::as_str) != Some("function") {
                return Err(ProxyError::TransformError(
                    crate::t!(
                        "xAI namespace children must be function tools",
                        "xAI 命名空间的子工具必须是 function 工具"
                    )
                    .into(),
                ));
            }
            let name = child
                .get("name")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|name| !name.is_empty())
                .ok_or_else(|| {
                    ProxyError::TransformError(
                        crate::t!(
                            "namespace child is missing its name",
                            "命名空间子工具缺少名称"
                        )
                        .into(),
                    )
                })?;
            let flat = flatten_namespace_tool_name(namespace, name);
            if top_level.contains(&flat) {
                return Err(ProxyError::TransformError(crate::t!(
                    format!("namespace tool {namespace:?}/{name:?} flattens to {flat:?} which collides with a top-level tool of the same name; rename one of them"),
                    format!("命名空间工具 {namespace:?}/{name:?} 转换为 {flat:?} 后与顶层工具同名；请重命名其中一个工具")
                )));
            }
            let entry = NamespacedName {
                namespace: namespace.to_string(),
                name: name.to_string(),
            };
            if let Some(prev) = owners.get(&flat) {
                if *prev != entry {
                    return Err(ProxyError::TransformError(crate::t!(
                        format!("namespace tools {:?}/{:?} and {namespace:?}/{name:?} both flatten to {flat:?}; rename one of them", prev.namespace, prev.name),
                        format!("命名空间工具 {:?}/{:?} 与 {namespace:?}/{name:?} 都转换为 {flat:?}；请重命名其中一个工具", prev.namespace, prev.name)
                    )));
                }
            } else {
                owners.insert(flat, entry);
            }
        }
    }

    // Historical calls may reference tools no longer declared on this turn.
    // Include their identity in collision checks and flatten them consistently.
    if let Some(input) = body.get("input") {
        collect_history_names(input, &mut owners, &top_level)?;
    }

    // Rebuild declarations, including tools loaded through additional_tools.
    let mut flattened: Vec<Value> = Vec::with_capacity(tools.len());
    let mut seen_flat = std::collections::HashSet::new();
    for tool in tools {
        if tool.get("type").and_then(Value::as_str) != Some("namespace") {
            if !flattened.contains(&tool) {
                flattened.push(tool);
            }
            continue;
        }
        let Some(namespace) = tool.get("name").and_then(Value::as_str).map(str::trim) else {
            continue;
        };
        for child in namespace_children(&tool) {
            if child.get("type").and_then(Value::as_str) != Some("function") {
                continue;
            }
            let Some(name) = child.get("name").and_then(Value::as_str).map(str::trim) else {
                continue;
            };
            if name.is_empty() {
                continue;
            }
            let flat = flatten_namespace_tool_name(namespace, name);
            if !seen_flat.insert(flat.clone()) {
                continue;
            }
            let mut lifted = child.clone();
            if let Some(obj) = lifted.as_object_mut() {
                obj.insert("name".to_string(), json!(flat));
            }
            flattened.push(lifted);
        }
    }
    if has_namespaces {
        body["tools"] = json!(flattened);
        if let Some(input) = body.get_mut("input").and_then(Value::as_array_mut) {
            input.retain(|item| {
                item.get("type").and_then(Value::as_str) != Some("additional_tools")
            });
            for item in input {
                if item.get("type").and_then(Value::as_str) == Some("tool_search_output") {
                    flatten_request_namespaces(item)?;
                }
            }
        }
    }

    // Rewrite namespace-qualified function_call items in the replayed history.
    if let Some(input) = body.get_mut("input") {
        rewrite_namespace_qualified_calls(input, &owners);
    }

    // A namespace-typed tool_choice cannot survive flattening: degrade to auto.
    if let Some(choice) = body.get_mut("tool_choice") {
        if choice.get("type").and_then(Value::as_str) == Some("namespace") {
            *choice = json!("auto");
        } else {
            rewrite_namespace_qualified_call(choice, &owners);
        }
    }

    Ok(true)
}

/// Restore flattened `function_call` names in a full (non-streaming) Responses
/// payload back to their `{name, namespace}` identity. Returns whether anything
/// changed.
pub(crate) fn restore_response_namespaces(
    value: &mut Value,
    map: &HashMap<String, NamespacedName>,
) -> bool {
    if map.is_empty() {
        return false;
    }
    restore_value(value, map)
}

/// Restore a single parsed SSE event (e.g. `response.output_item.added` /
/// `.done` carrying a `function_call`). Returns whether anything changed.
pub(crate) fn restore_sse_event_namespaces(
    event: &mut Value,
    map: &HashMap<String, NamespacedName>,
) -> bool {
    if map.is_empty() {
        return false;
    }
    restore_value(event, map)
}

// Codex may declare dynamically loaded tools in an input carrier rather than
// at the top level. Flatten before sanitization removes those private carriers.
fn request_tools(body: &Value) -> Vec<Value> {
    let mut tools = body
        .get("tools")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    if let Some(input) = body.get("input").and_then(Value::as_array) {
        for item in input {
            if matches!(
                item.get("type").and_then(Value::as_str),
                Some("additional_tools" | "tool_search_output")
            ) {
                if let Some(loaded) = item.get("tools").and_then(Value::as_array) {
                    tools.extend(loaded.iter().cloned());
                }
            }
        }
    }
    tools
}

fn has_namespaced_calls(value: &Value) -> bool {
    match value {
        Value::Array(items) => items.iter().any(has_namespaced_calls),
        Value::Object(obj) => {
            (obj.get("type").and_then(Value::as_str) == Some("function_call")
                && obj
                    .get("namespace")
                    .and_then(Value::as_str)
                    .is_some_and(|s| !s.is_empty()))
                || obj.values().any(has_namespaced_calls)
        }
        _ => false,
    }
}

fn collect_plain_history_names(value: &Value, names: &mut std::collections::HashSet<String>) {
    match value {
        Value::Array(items) => {
            for item in items {
                collect_plain_history_names(item, names);
            }
        }
        Value::Object(obj) => {
            if obj.get("type").and_then(Value::as_str) == Some("function_call") {
                if obj
                    .get("namespace")
                    .and_then(Value::as_str)
                    .is_none_or(|v| v.trim().is_empty())
                {
                    if let Some(name) = obj.get("name").and_then(Value::as_str) {
                        names.insert(name.trim().to_owned());
                    }
                }
                return;
            }
            for child in obj.values() {
                collect_plain_history_names(child, names);
            }
        }
        _ => {}
    }
}

fn collect_history_names(
    value: &Value,
    owners: &mut HashMap<String, NamespacedName>,
    top_level: &std::collections::HashSet<String>,
) -> Result<(), ProxyError> {
    match value {
        Value::Array(items) => {
            for item in items {
                collect_history_names(item, owners, top_level)?;
            }
        }
        Value::Object(obj) => {
            if obj.get("type").and_then(Value::as_str) == Some("function_call") {
                if let (Some(namespace), Some(name)) = (
                    obj.get("namespace").and_then(Value::as_str),
                    obj.get("name").and_then(Value::as_str),
                ) {
                    if !namespace.trim().is_empty() && !name.trim().is_empty() {
                        let entry = NamespacedName {
                            namespace: namespace.trim().to_string(),
                            name: name.trim().to_string(),
                        };
                        let flat = flatten_namespace_tool_name(&entry.namespace, &entry.name);
                        if top_level.contains(&flat)
                            || owners.get(&flat).is_some_and(|existing| existing != &entry)
                        {
                            return Err(ProxyError::TransformError(
                                crate::t!(
                                    "namespace history tool name collides with another tool",
                                    "历史记录中的命名空间工具名称与另一工具冲突"
                                )
                                .into(),
                            ));
                        }
                        owners.insert(flat, entry);
                    }
                }
                return Ok(());
            }
            for child in obj.values() {
                collect_history_names(child, owners, top_level)?;
            }
        }
        _ => {}
    }
    Ok(())
}

fn namespace_children(tool: &Value) -> Vec<Value> {
    tool.get("tools")
        .or_else(|| tool.get("children"))
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
}

fn rewrite_namespace_qualified_calls(value: &mut Value, owners: &HashMap<String, NamespacedName>) {
    match value {
        Value::Array(items) => {
            for item in items {
                rewrite_namespace_qualified_calls(item, owners);
            }
        }
        Value::Object(obj) => {
            if obj.get("type").and_then(Value::as_str) == Some("function_call") {
                rewrite_namespace_qualified_call(value, owners);
                return;
            }
            for child in obj.values_mut() {
                rewrite_namespace_qualified_calls(child, owners);
            }
        }
        _ => {}
    }
}

fn rewrite_namespace_qualified_call(
    item: &mut Value,
    owners: &HashMap<String, NamespacedName>,
) -> bool {
    let Some(obj) = item.as_object_mut() else {
        return false;
    };
    let namespace = obj
        .get("namespace")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("")
        .to_string();
    let name = obj
        .get("name")
        .and_then(Value::as_str)
        .map(str::trim)
        .unwrap_or("")
        .to_string();
    if namespace.is_empty() || name.is_empty() {
        return false;
    }
    let flat = flatten_namespace_tool_name(&namespace, &name);
    match owners.get(&flat) {
        Some(entry) if entry.namespace == namespace && entry.name == name => {
            obj.insert("name".to_string(), json!(flat));
            obj.remove("namespace");
            true
        }
        _ => false,
    }
}

fn restore_value(value: &mut Value, map: &HashMap<String, NamespacedName>) -> bool {
    let mut changed = false;
    match value {
        Value::Array(items) => {
            for item in items {
                changed |= restore_value(item, map);
            }
        }
        Value::Object(obj) => {
            if obj.get("type").and_then(Value::as_str) == Some("function_call") {
                if let Some(flat) = obj.get("name").and_then(Value::as_str) {
                    if let Some(entry) = map.get(flat) {
                        obj.insert("name".to_string(), json!(entry.name));
                        obj.insert("namespace".to_string(), json!(entry.namespace));
                        changed = true;
                    }
                }
            }
            for child in obj.values_mut() {
                changed |= restore_value(child, map);
            }
        }
        _ => {}
    }
    changed
}

/// Wrap a native Responses SSE byte stream, restoring flattened `function_call`
/// names in each event back to their namespace identity. Events that carry no
/// affected function call pass through with their inner content preserved
/// verbatim (only the block delimiter is normalized to `\n\n`).
pub(crate) fn create_namespace_restore_sse_stream<E>(
    stream: impl Stream<Item = Result<Bytes, E>> + Send + 'static,
    map: HashMap<String, NamespacedName>,
) -> impl Stream<Item = Result<Bytes, std::io::Error>> + Send
where
    E: std::error::Error + Send + 'static,
{
    async_stream::stream! {
        let mut buffer = String::new();
        let mut utf8_remainder: Vec<u8> = Vec::new();

        tokio::pin!(stream);

        while let Some(chunk) = stream.next().await {
            match chunk {
                Ok(bytes) => {
                    append_utf8_safe(&mut buffer, &mut utf8_remainder, &bytes);
                    while let Some(block) = take_sse_block(&mut buffer) {
                        if block.trim().is_empty() {
                            continue;
                        }
                        yield Ok(restore_sse_block(&block, &map));
                    }
                }
                Err(e) => {
                    yield Err(std::io::Error::other(e.to_string()));
                    return;
                }
            }
        }

        // Flush any trailing partial block (streams normally end on a delimiter,
        // but be defensive so no bytes are dropped).
        if !utf8_remainder.is_empty() {
            buffer.push_str(&String::from_utf8_lossy(&utf8_remainder));
        }
        let tail = std::mem::take(&mut buffer);
        if !tail.trim().is_empty() {
            yield Ok(restore_sse_block(&tail, &map));
        }
    }
}

/// Restore one SSE block. When the block's `data:` JSON carries an affected
/// function call, re-serialize just that line; otherwise the original block text
/// is preserved and only the `\n\n` delimiter re-appended.
///
/// Known limitation: a rewritten block keeps only its `event:`/`data:` fields
/// (`id:`/`retry:`/comments in that block are dropped). No current consumer of
/// this stream reads those fields; blocks without an affected call pass through
/// verbatim.
fn restore_sse_block(block: &str, map: &HashMap<String, NamespacedName>) -> Bytes {
    let mut event_name: Option<&str> = None;
    let mut data_parts: Vec<&str> = Vec::new();
    for line in block.lines() {
        if let Some(event) = strip_sse_field(line, "event") {
            event_name = Some(event.trim());
        }
        if let Some(data) = strip_sse_field(line, "data") {
            data_parts.push(data);
        }
    }

    if data_parts.is_empty() {
        return Bytes::from(format!("{block}\n\n"));
    }

    let data = data_parts.join("\n");
    if data.trim() == "[DONE]" {
        return Bytes::from(format!("{block}\n\n"));
    }

    let mut event: Value = match serde_json::from_str(&data) {
        Ok(value) => value,
        // Non-JSON data (shouldn't happen on the Responses wire): pass through.
        Err(_) => return Bytes::from(format!("{block}\n\n")),
    };

    if !restore_sse_event_namespaces(&mut event, map) {
        return Bytes::from(format!("{block}\n\n"));
    }

    let restored = serde_json::to_string(&event).unwrap_or(data);
    let mut out = String::new();
    if let Some(name) = event_name {
        out.push_str("event: ");
        out.push_str(name);
        out.push('\n');
    }
    out.push_str("data: ");
    out.push_str(&restored);
    out.push_str("\n\n");
    Bytes::from(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use futures::stream;
    use serde_json::json;

    fn namespace_request() -> Value {
        json!({
            "model": "grok-4.5",
            "tools": [
                { "type": "function", "name": "plain_tool", "parameters": {} },
                {
                    "type": "namespace",
                    "name": "mcp__files__",
                    "tools": [
                        { "type": "function", "name": "read", "description": "read a file", "parameters": {} },
                        { "type": "function", "name": "write", "parameters": {} }
                    ]
                }
            ],
            "input": [
                {
                    "type": "function_call",
                    "name": "read",
                    "namespace": "mcp__files__",
                    "call_id": "c1",
                    "arguments": "{}"
                }
            ],
            "tool_choice": { "type": "namespace", "name": "mcp__files__" }
        })
    }

    #[test]
    fn namespace_validation_errors_follow_selected_language() {
        let cases = [
            (
                json!({"tools":[{"type":"namespace", "tools":[]}]}),
                "missing its name",
                "缺少名称",
            ),
            (
                json!({"tools":[{"type":"namespace", "name":"n"}]}),
                "missing its children",
                "缺少子工具列表",
            ),
            (
                json!({"tools":[{"type":"namespace", "name":"n", "tools":[{"type":"custom", "name":"f"}]}]}),
                "must be function tools",
                "必须是 function 工具",
            ),
            (
                json!({"tools":[{"type":"namespace", "name":"n", "tools":[{"type":"function"}]}]}),
                "missing its name",
                "缺少名称",
            ),
            (
                json!({"tools":[{"type":"function", "name":"n__f"},{"type":"namespace", "name":"n", "tools":[{"type":"function", "name":"f"}]}]}),
                "collides with a top-level",
                "与顶层工具同名",
            ),
            (
                json!({"tools":[{"type":"namespace", "name":"n", "tools":[{"type":"function", "name":"f__g"}]},{"type":"namespace", "name":"n__f", "tools":[{"type":"function", "name":"g"}]}]}),
                "both flatten to",
                "都转换为",
            ),
            (
                json!({"tools":[{"type":"function", "name":"n__f"}], "input":[{"type":"function_call", "namespace":"n", "name":"f"}]}),
                "history tool name collides",
                "历史记录中的命名空间工具名称",
            ),
        ];
        for language in [
            crate::i18n::Language::English,
            crate::i18n::Language::Chinese,
        ] {
            let _lang = crate::i18n::use_test_language(language);
            for (body, english, chinese) in &cases {
                let mut request = body.clone();
                let ProxyError::TransformError(message) =
                    flatten_request_namespaces(&mut request).unwrap_err()
                else {
                    panic!("expected transform error")
                };
                let (expected, absent) = if language == crate::i18n::Language::English {
                    (english, chinese)
                } else {
                    (chinese, english)
                };
                assert!(message.contains(expected), "{message}");
                assert!(!message.contains(absent), "{message}");
                assert_eq!(&request, body);
            }
        }
    }

    #[test]
    fn loaded_namespace_tools_survive_sanitizing_and_restore_their_identity() {
        let mut body = namespace_request();
        let tools = body.as_object_mut().unwrap().remove("tools").unwrap();
        body["input"]
            .as_array_mut()
            .unwrap()
            .push(json!({"type":"additional_tools", "tools": tools}));
        let map = namespace_restore_map(&body);
        assert!(flatten_request_namespaces(&mut body).unwrap());
        super::super::transform_codex_responses_xai_sanitize::sanitize_xai_responses_request(
            &mut body,
        );
        assert_eq!(body["tools"].as_array().unwrap().len(), 3);
        assert_eq!(body["input"].as_array().unwrap().len(), 1);
        assert_eq!(body["input"][0]["name"], "mcp__files____read");
        assert_eq!(map["mcp__files____read"].name, "read");
        assert!(!flatten_request_namespaces(&mut body).unwrap());
    }

    #[test]
    fn tool_search_output_declarations_flatten_without_losing_search_result() {
        let mut body = json!({"tools":[{"type":"tool_search"}], "input":[{"type":"tool_search_output", "call_id":"search_call", "status":"completed", "tools":[{"type":"namespace", "name":"plugin", "tools":[{"type":"function", "name":"lookup", "parameters":{"type":"object"}}]}]}]});
        let map = namespace_restore_map(&body);
        assert!(flatten_request_namespaces(&mut body).unwrap());
        assert_eq!(body["tools"][1]["name"], "plugin__lookup");
        assert_eq!(body["input"][0]["type"], "tool_search_output");
        assert_eq!(body["input"][0]["call_id"], "search_call");
        assert_eq!(body["input"][0]["status"], "completed");
        assert_eq!(body["input"][0]["tools"][0]["name"], "plugin__lookup");
        assert_eq!(body["input"][0]["tools"][0]["type"], "function");
        assert_eq!(map["plugin__lookup"].name, "lookup");
    }

    #[test]
    fn historical_plain_names_cannot_alias_namespaced_calls_in_either_order() {
        let plain = json!({"type":"function_call", "call_id":"plain", "name":"old__read", "arguments":"{}"});
        let namespaced = json!({"type":"function_call", "call_id":"namespaced", "namespace":"old", "name":"read", "arguments":"{}"});
        for input in [json!([plain, namespaced]), json!([namespaced, plain])] {
            let mut request = json!({"input":input});
            let before = request.clone();
            assert!(flatten_request_namespaces(&mut request).is_err());
            assert_eq!(request, before);
        }
    }

    #[test]
    fn history_without_current_declaration_is_flattened_and_collision_checked() {
        let mut body = json!({"input": [{"type":"function_call", "namespace":"old", "name":"read", "call_id":"old_call", "arguments":"{}"}, {"type":"function_call_output", "call_id":"old_call", "output":"unchanged"}]});
        let map = namespace_restore_map(&body);
        assert!(flatten_request_namespaces(&mut body).unwrap());
        assert_eq!(body["input"][0]["name"], "old__read");
        assert!(body["input"][0].get("namespace").is_none());
        assert_eq!(body["input"][1]["output"], "unchanged");
        assert!(body.get("tools").is_none());
        assert_eq!(map["old__read"].namespace, "old");
        body["input"][0]["name"] = json!("read");
        body["input"][0]["namespace"] = json!("old");
        body["tools"] = json!([{"type":"function", "name":"old__read"}]);
        let original = body.clone();
        assert!(flatten_request_namespaces(&mut body).is_err());
        assert_eq!(body, original);
    }

    #[test]
    fn unsupported_namespace_child_fails_instead_of_disappearing() {
        let mut body = json!({"tools":[{"type":"namespace", "name":"plugin", "tools":[{"type":"custom", "name":"run"}]}]});
        let original = body.clone();
        assert!(flatten_request_namespaces(&mut body).is_err());
        assert_eq!(body, original);
    }

    #[tokio::test]
    async fn strict_xai_mock_rejects_namespace_then_round_trips_json_and_sse() {
        use axum::{
            http::StatusCode,
            response::{IntoResponse, Response},
            routing::post,
            Json, Router,
        };
        async fn strict_upstream(Json(body): Json<Value>) -> Response {
            if body["tools"]
                .as_array()
                .unwrap()
                .iter()
                .any(|tool| tool["type"] == "namespace")
            {
                return (
                    StatusCode::UNPROCESSABLE_ENTITY,
                    Json(json!({"error":"unknown variant namespace"})),
                )
                    .into_response();
            }
            assert_eq!(body["tools"].as_array().unwrap().len(), 4);
            assert!(body["tools"]
                .as_array()
                .unwrap()
                .iter()
                .any(|tool| tool["type"] == "tool_search"));
            assert_eq!(body["input"][0]["name"], "mcp__files____read");
            assert!(body["input"][0].get("namespace").is_none());
            assert_eq!(body["input"][0]["call_id"], "c1");
            let call = json!({"type":"function_call", "name":"mcp__files____write", "call_id":"c2", "arguments":"{\"text\":\"你好\"}"});
            if body["stream"] == true {
                let added = json!({"type":"response.output_item.added", "item":call.clone()});
                let completed = json!({"type":"response.completed", "response":{"output":[call]}});
                return (
                    [("content-type", "text/event-stream")],
                    format!("data: {added}\n\ndata: {completed}\n\ndata: [DONE]\n\n"),
                )
                    .into_response();
            }
            Json(json!({"output":[call]})).into_response()
        }
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/v1/responses", listener.local_addr().unwrap());
        let server = tokio::spawn(async move {
            axum::serve(
                listener,
                Router::new().route("/v1/responses", post(strict_upstream)),
            )
            .await
            .unwrap()
        });
        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        let mut request = namespace_request();
        request["tools"]
            .as_array_mut()
            .unwrap()
            .push(json!({"type":"tool_search"}));
        assert_eq!(
            client
                .post(&url)
                .json(&request)
                .send()
                .await
                .unwrap()
                .status(),
            StatusCode::UNPROCESSABLE_ENTITY
        );
        // Emulate a dynamically loaded declaration in addition to the rejected
        // top-level shape: both use exactly the request/response map below.
        let tools = request.as_object_mut().unwrap().remove("tools").unwrap();
        request["input"]
            .as_array_mut()
            .unwrap()
            .push(json!({"type":"additional_tools", "tools":tools}));
        let map = namespace_restore_map(&request);
        flatten_request_namespaces(&mut request).unwrap();
        super::super::transform_codex_responses_xai_sanitize::sanitize_xai_responses_request(
            &mut request,
        );
        let response = client.post(&url).json(&request).send().await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let mut response: Value = response.json().await.unwrap();
        assert!(restore_response_namespaces(&mut response, &map));
        assert_eq!(response["output"][0]["namespace"], "mcp__files__");
        assert_eq!(response["output"][0]["name"], "write");
        assert_eq!(response["output"][0]["call_id"], "c2");
        assert_eq!(response["output"][0]["arguments"], "{\"text\":\"你好\"}");
        request["stream"] = json!(true);
        let response = client.post(&url).json(&request).send().await.unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let bytes = response.bytes().await.unwrap();
        // Exercise arbitrary network and UTF-8 boundaries, including final event.
        let chunks: Vec<_> = bytes
            .chunks(1)
            .map(|chunk| Ok::<_, std::io::Error>(Bytes::copy_from_slice(chunk)))
            .collect();
        let restored = create_namespace_restore_sse_stream(stream::iter(chunks), map);
        futures::pin_mut!(restored);
        let mut collected = Vec::new();
        while let Some(chunk) = restored.next().await {
            collected.extend_from_slice(&chunk.unwrap());
        }
        let collected = String::from_utf8(collected).unwrap();
        assert_eq!(
            collected.matches("\"namespace\":\"mcp__files__\"").count(),
            2
        );
        assert_eq!(collected.matches("\"name\":\"write\"").count(), 2);
        assert!(!collected.contains("mcp__files____write"));
        assert!(collected.contains("你好"));
        assert!(collected.ends_with("data: [DONE]\n\n"));
        server.abort();
    }

    #[test]
    fn flatten_lifts_namespace_children_to_top_level_functions() {
        let mut body = namespace_request();
        assert!(flatten_request_namespaces(&mut body).unwrap());

        let tools = body["tools"].as_array().unwrap();
        // plain + read + write, all top-level function tools; no namespace left.
        assert_eq!(tools.len(), 3);
        assert!(tools.iter().all(|t| t["type"] == "function"));
        let names: Vec<&str> = tools.iter().filter_map(|t| t["name"].as_str()).collect();
        assert!(names.contains(&"plain_tool"));
        assert!(names.contains(&"mcp__files____read"));
        assert!(names.contains(&"mcp__files____write"));
        // Child metadata is preserved on the lifted tool.
        let read = tools
            .iter()
            .find(|t| t["name"] == "mcp__files____read")
            .unwrap();
        assert_eq!(read["description"], "read a file");
    }

    #[test]
    fn flatten_rewrites_input_history_calls_and_tool_choice() {
        let mut body = namespace_request();
        flatten_request_namespaces(&mut body).unwrap();

        let call = &body["input"][0];
        assert_eq!(call["name"], "mcp__files____read");
        assert!(call.get("namespace").is_none());
        assert_eq!(call["call_id"], "c1");
        // A namespace-typed tool_choice degrades to "auto".
        assert_eq!(body["tool_choice"], json!("auto"));
    }

    #[test]
    fn flatten_is_noop_without_namespace_tools() {
        let mut body = json!({
            "tools": [ { "type": "function", "name": "plain", "parameters": {} } ]
        });
        assert!(!flatten_request_namespaces(&mut body).unwrap());
    }

    #[test]
    fn flatten_errors_on_flat_name_collision_with_top_level() {
        let mut body = json!({
            "tools": [
                { "type": "function", "name": "mcp__files____read", "parameters": {} },
                {
                    "type": "namespace",
                    "name": "mcp__files__",
                    "tools": [ { "type": "function", "name": "read", "parameters": {} } ]
                }
            ]
        });
        assert!(flatten_request_namespaces(&mut body).is_err());
    }

    #[test]
    fn restore_map_inverts_flatten_naming() {
        let body = namespace_request();
        let map = namespace_restore_map(&body);
        let entry = map.get("mcp__files____read").unwrap();
        assert_eq!(entry.namespace, "mcp__files__");
        assert_eq!(entry.name, "read");
        // Plain top-level tools are not in the restore map.
        assert!(!map.contains_key("plain_tool"));
    }

    #[test]
    fn round_trip_flatten_then_restore_recovers_namespace() {
        let request = namespace_request();
        let map = namespace_restore_map(&request);

        // Upstream returns a function_call using the flattened name.
        let mut response = json!({
            "type": "response",
            "output": [
                {
                    "type": "function_call",
                    "name": "mcp__files____read",
                    "call_id": "c1",
                    "arguments": "{}"
                }
            ]
        });
        assert!(restore_response_namespaces(&mut response, &map));
        let call = &response["output"][0];
        assert_eq!(call["name"], "read");
        assert_eq!(call["namespace"], "mcp__files__");
    }

    #[test]
    fn restore_leaves_unmapped_calls_untouched() {
        let map = namespace_restore_map(&namespace_request());
        let mut response = json!({
            "output": [
                { "type": "function_call", "name": "plain_tool", "call_id": "x" }
            ]
        });
        assert!(!restore_response_namespaces(&mut response, &map));
        assert_eq!(response["output"][0]["name"], "plain_tool");
        assert!(response["output"][0].get("namespace").is_none());
    }

    #[test]
    fn long_flat_names_stay_consistent_between_flatten_and_restore() {
        let long_child = "a".repeat(80);
        let body = json!({
            "tools": [{
                "type": "namespace",
                "name": "mcp__srv__",
                "tools": [ { "type": "function", "name": long_child, "parameters": {} } ]
            }]
        });
        let mut flattened = body.clone();
        flatten_request_namespaces(&mut flattened).unwrap();
        let flat_name = flattened["tools"][0]["name"].as_str().unwrap().to_string();
        // Truncation kicks in past the 64-char chat tool-name limit.
        assert!(flat_name.len() <= 64);

        let map = namespace_restore_map(&body);
        // The truncated name from flatten must be a restore-map key.
        let entry = map.get(&flat_name).unwrap();
        assert_eq!(entry.namespace, "mcp__srv__");
        assert_eq!(entry.name, long_child);
    }

    #[tokio::test]
    async fn sse_stream_restores_function_call_events_and_passes_others_through() {
        let map = namespace_restore_map(&namespace_request());

        let added = "event: response.output_item.added\n\
                     data: {\"type\":\"response.output_item.added\",\"item\":{\"type\":\"function_call\",\"name\":\"mcp__files____read\",\"call_id\":\"c1\"}}\n\n";
        let delta = "event: response.output_text.delta\n\
                     data: {\"type\":\"response.output_text.delta\",\"delta\":\"hi\"}\n\n";
        let done = "data: [DONE]\n\n";

        let chunks = vec![
            Ok::<Bytes, std::io::Error>(Bytes::from(added)),
            Ok(Bytes::from(delta)),
            Ok(Bytes::from(done)),
        ];
        let input = stream::iter(chunks);
        let out = create_namespace_restore_sse_stream(input, map);
        futures::pin_mut!(out);

        let mut collected = String::new();
        while let Some(chunk) = out.next().await {
            collected.push_str(std::str::from_utf8(&chunk.unwrap()).unwrap());
        }

        // function_call name restored to namespace form.
        assert!(collected.contains("\"name\":\"read\""));
        assert!(collected.contains("\"namespace\":\"mcp__files__\""));
        assert!(!collected.contains("mcp__files____read"));
        // Unrelated events preserved verbatim.
        assert!(collected.contains("\"delta\":\"hi\""));
        assert!(collected.contains("[DONE]"));
    }
}
