//! OpenAI Responses codec.

use std::collections::BTreeMap;

use serde_json::{json, Value};

use super::common::{self, TOOL_RESULT_ERROR_MARKER};
use super::envelope;
use super::events::{sse_named, Event, Head, Sse};
use super::ir::*;
use super::reasoning;
use super::stream::{Decoder, Encoder};
use super::tools::{restore_call, ToolRegistry};
use super::{Exchange, Route};
use crate::domain::{Dialect, EffortParam, WireFormat};
use crate::proxy::error::ProxyError;
use crate::proxy::json_canonical::{canonical_json_string, canonicalize_json_string_if_parseable};
use crate::proxy::tool_media::{self, ToolMediaScope, TOOL_RESULT_MEDIA_ATTACHED_MARKER};

const DECLARED_TOOLS: &str = "responses:declared_tools";
const SOURCE_ITEM: &str = "responses:item";
const ANTHROPIC_RESULT: &str = "anthropic:tool_result";

// ---------------------------------------------------------------- request

fn decode_parts(content: &Value) -> Vec<Part> {
    match content {
        Value::String(text) => vec![Part::text(text.clone())],
        Value::Array(parts) => parts.iter().filter_map(decode_part).collect(),
        Value::Object(_) => decode_part(content).into_iter().collect(),
        _ => Vec::new(),
    }
}

fn decode_part(part: &Value) -> Option<Part> {
    match part.get("type").and_then(Value::as_str)? {
        "input_text" | "output_text" | "text" => Some(Part::text(
            part.get("text").and_then(Value::as_str).unwrap_or_default(),
        )),
        "refusal" => Some(Part::Refusal(
            part.get("refusal")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string(),
        )),
        "input_image" => {
            let url = match part.get("image_url") {
                Some(Value::String(url)) => url.clone(),
                Some(object) => object.get("url").and_then(Value::as_str)?.to_string(),
                None => {
                    return part
                        .get("file_id")
                        .and_then(Value::as_str)
                        .map(|id| Part::Image {
                            source: MediaSource::FileId(id.to_string()),
                            detail: part
                                .get("detail")
                                .and_then(Value::as_str)
                                .map(str::to_string),
                            cache: None,
                        })
                }
            };
            Some(Part::Image {
                source: MediaSource::from_url(&url),
                detail: part
                    .get("detail")
                    .and_then(Value::as_str)
                    .map(str::to_string),
                cache: None,
            })
        }
        // An MCP content block in a tool output (M3).
        "image" => {
            let data = part.get("data").and_then(Value::as_str)?;
            let mime = part
                .get("mimeType")
                .or_else(|| part.get("mime_type"))
                .and_then(Value::as_str)
                .unwrap_or("image/png");
            Some(Part::Image {
                source: MediaSource::Data {
                    mime: mime.to_string(),
                    data: data.to_string(),
                },
                detail: None,
                cache: None,
            })
        }
        "input_file" => {
            let source = if let Some(data) = part.get("file_data").and_then(Value::as_str) {
                MediaSource::from_url(data)
            } else if let Some(url) = part.get("file_url").and_then(Value::as_str) {
                MediaSource::Url(url.to_string())
            } else {
                MediaSource::FileId(part.get("file_id").and_then(Value::as_str)?.to_string())
            };
            Some(Part::File {
                source,
                filename: part
                    .get("filename")
                    .and_then(Value::as_str)
                    .map(str::to_string),
                cache: None,
            })
        }
        _ => Some(Part::Native {
            format: WireFormat::OpenAiResponses,
            value: part.clone(),
        }),
    }
}

fn role_of(role: &str) -> Role {
    match role {
        "system" => Role::System,
        "developer" => Role::Developer,
        "assistant" => Role::Assistant,
        _ => Role::User,
    }
}

/// Reasoning text Codex history attaches to replayed items.
fn attached_reasoning(item: &Value) -> Option<String> {
    let text = super::chat::reasoning_text(item);
    (!text.trim().is_empty()).then_some(text)
}

fn decode_tool(tool: &Value) -> Option<Tool> {
    let kind = tool.get("type").and_then(Value::as_str);
    let name = tool
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let description = tool
        .get("description")
        .and_then(Value::as_str)
        .map(str::to_string);
    match (tool, kind) {
        (Value::String(name), _) => Some(Tool {
            name: name.clone(),
            description: None,
            parameters: None,
            strict: None,
            kind: ToolKind::Custom { format: None },
            ext: Ext::new(),
        }),
        (_, Some("function")) => Some(Tool {
            name,
            description,
            parameters: tool.get("parameters").cloned(),
            strict: tool.get("strict").and_then(Value::as_bool),
            kind: ToolKind::Function,
            ext: Ext::new(),
        }),
        (_, Some("custom")) => Some(Tool {
            name,
            description,
            parameters: None,
            strict: None,
            kind: ToolKind::Custom {
                format: tool.get("format").cloned(),
            },
            ext: Ext::new(),
        }),
        (_, Some("namespace")) => Some(Tool {
            name,
            description,
            parameters: None,
            strict: None,
            kind: ToolKind::Namespace {
                tools: tool
                    .get("tools")
                    .or_else(|| tool.get("children"))
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter_map(decode_tool)
                    .collect(),
            },
            ext: Ext::new(),
        }),
        _ => Some(Tool {
            name: kind.unwrap_or_default().to_string(),
            description: None,
            parameters: None,
            strict: None,
            kind: ToolKind::Native {
                format: WireFormat::OpenAiResponses,
                value: tool.clone(),
            },
            ext: Ext::new(),
        }),
    }
}

/// Tools declared inside the input (`tool_search_output`, `additional_tools`).
pub fn declared_tools(request: &Request) -> Vec<Tool> {
    request
        .ext
        .get(DECLARED_TOOLS)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(decode_tool)
        .collect()
}

fn collect_declared(value: &Value, out: &mut Vec<Value>) {
    match value {
        Value::Array(items) => items.iter().for_each(|item| collect_declared(item, out)),
        Value::Object(object) => {
            if matches!(
                object.get("type").and_then(Value::as_str),
                Some("tool_search_output" | "additional_tools")
            ) {
                if let Some(tools) = object.get("tools").and_then(Value::as_array) {
                    out.extend(tools.iter().cloned());
                }
            }
            object
                .values()
                .for_each(|value| collect_declared(value, out));
        }
        _ => {}
    }
}

fn decode_item(item: &Value, items: &mut Vec<Item>) {
    let kind = item.get("type").and_then(Value::as_str);
    let call_id = || {
        item.get("call_id")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string()
    };
    let push_attached = |items: &mut Vec<Item>| {
        if let Some(text) = attached_reasoning(item) {
            items.push(Item::Reasoning {
                id: None,
                text,
                opaque: None,
            });
        }
    };
    match kind {
        Some("function_call") => {
            push_attached(items);
            items.push(Item::Call {
                call_id: call_id(),
                id: item.get("id").and_then(Value::as_str).map(str::to_string),
                name: item
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
                namespace: item
                    .get("namespace")
                    .and_then(Value::as_str)
                    .map(str::to_string),
                arguments: common::normalize_args(
                    item.get("arguments")
                        .and_then(Value::as_str)
                        .unwrap_or_default(),
                ),
                kind: CallKind::Function,
                signature: None,
                ext: Ext::new(),
            });
        }
        Some("custom_tool_call") => {
            push_attached(items);
            items.push(Item::Call {
                call_id: call_id(),
                id: item.get("id").and_then(Value::as_str).map(str::to_string),
                name: item
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
                namespace: None,
                arguments: item
                    .get("input")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
                kind: CallKind::Custom,
                signature: None,
                ext: Ext::new(),
            });
        }
        Some("tool_search_call") => {
            push_attached(items);
            let arguments = match item.get("arguments") {
                Some(Value::String(text)) => common::normalize_args(text),
                Some(value) => canonical_json_string(value),
                None => "{}".into(),
            };
            items.push(Item::Call {
                call_id: call_id(),
                id: item.get("id").and_then(Value::as_str).map(str::to_string),
                name: super::tools::TOOL_SEARCH_NAME.into(),
                namespace: None,
                arguments,
                kind: CallKind::ToolSearch,
                signature: None,
                ext: Ext::new(),
            });
        }
        Some("function_call_output") => {
            let output = item.get("output").cloned().unwrap_or(Value::Null);
            let raw = match &output {
                Value::String(text) => Value::String(canonicalize_json_string_if_parseable(text)),
                other => other.clone(),
            };
            let (parts, plain) = match &output {
                Value::Array(_) => (decode_parts(&output), false),
                other => common::tool_output_parts(other),
            };
            let mut ext = Ext::new();
            ext.insert("raw_output".into(), raw);
            items.push(Item::Output {
                call_id: call_id(),
                parts,
                plain,
                is_error: false,
                kind: CallKind::Function,
                name: None,
                ext,
            });
        }
        Some(kind @ ("custom_tool_call_output" | "tool_search_output")) => {
            let output = item.get("output").cloned().unwrap_or(Value::Null);
            let (parts, plain) = match &output {
                Value::Array(_) => (decode_parts(&output), false),
                other => common::tool_output_parts(other),
            };
            let mut ext = Ext::new();
            ext.insert(SOURCE_ITEM.into(), item.clone());
            items.push(Item::Output {
                call_id: call_id(),
                parts,
                plain,
                is_error: false,
                kind: if kind == "tool_search_output" {
                    CallKind::ToolSearch
                } else {
                    CallKind::Custom
                },
                name: None,
                ext,
            });
        }
        Some("reasoning") => {
            let (opaque, text) = match envelope::from_responses(item) {
                Some((opaque, text)) => (Some(opaque), text.unwrap_or_default()),
                None => (None, envelope::summary_text(item)),
            };
            items.push(Item::Reasoning {
                id: item.get("id").and_then(Value::as_str).map(str::to_string),
                text,
                opaque,
            });
        }
        Some("additional_tools") => {}
        Some("input_text" | "input_image" | "input_file" | "input_audio") => {
            let role = role_of(item.get("role").and_then(Value::as_str).unwrap_or("user"));
            items.push(Item::Message {
                role,
                parts: decode_parts(item),
                ext: Ext::new(),
            });
        }
        Some("message") | None if item.get("role").is_some() || item.get("content").is_some() => {
            let role = role_of(item.get("role").and_then(Value::as_str).unwrap_or("user"));
            if role == Role::Assistant {
                push_attached(items);
            }
            let parts = item.get("content").map(decode_parts).unwrap_or_default();
            let mut ext = Ext::new();
            if let Some(id) = item.get("id").and_then(Value::as_str) {
                ext.insert("id".into(), json!(id));
            }
            items.push(Item::Message { role, parts, ext });
        }
        _ => {
            // Hosted-tool history (`web_search_call`, …) only a Responses
            // upstream understands.
            items.push(Item::Message {
                role: Role::Assistant,
                parts: vec![Part::Native {
                    format: WireFormat::OpenAiResponses,
                    value: item.clone(),
                }],
                ext: Ext::new(),
            });
        }
    }
}

pub fn decode_request(body: Value, _route: &Route) -> Result<Request, ProxyError> {
    let mut request = Request {
        model: body
            .get("model")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string(),
        stream: body.get("stream").and_then(Value::as_bool).unwrap_or(false),
        max_output_tokens: body
            .get("max_output_tokens")
            .or_else(|| body.get("max_tokens"))
            .or_else(|| body.get("max_completion_tokens"))
            .and_then(Value::as_u64)
            .filter(|value| *value > 0),
        temperature: body.get("temperature").and_then(Value::as_f64),
        top_p: body.get("top_p").and_then(Value::as_f64),
        parallel_tool_calls: body.get("parallel_tool_calls").and_then(Value::as_bool),
        prompt_cache_key: body
            .get("prompt_cache_key")
            .and_then(Value::as_str)
            .map(str::to_string),
        user: body.get("user").and_then(Value::as_str).map(str::to_string),
        metadata: body.get("metadata").cloned(),
        response_format: body.pointer("/text/format").cloned(),
        ..Request::default()
    };
    if let Some(reasoning_value) = body.get("reasoning") {
        let mut parsed = reasoning::from_effort(
            reasoning_value.get("effort").and_then(Value::as_str),
            !reasoning_value.is_null(),
        );
        if let Some(parsed) = parsed.as_mut() {
            parsed.summary = reasoning_value
                .get("summary")
                .and_then(Value::as_str)
                .map(str::to_string);
        }
        request.reasoning = parsed;
    }
    for field in super::chat::PASSTHROUGH_FIELDS
        .iter()
        .chain(["response_format", "stop"].iter())
    {
        if let Some(value) = body.get(*field) {
            request.ext.insert((*field).to_string(), value.clone());
        }
    }
    if let Some(stop) = body.get("stop") {
        match stop {
            Value::String(text) => request.stop = vec![text.clone()],
            Value::Array(values) => {
                request.stop = values
                    .iter()
                    .filter_map(Value::as_str)
                    .map(str::to_string)
                    .collect()
            }
            _ => {}
        }
    }
    if let Some(instructions) = body.get("instructions") {
        let text = match instructions {
            Value::String(text) => text.clone(),
            Value::Array(parts) => parts
                .iter()
                .filter_map(|part| {
                    part.get("text")
                        .and_then(Value::as_str)
                        .or_else(|| part.as_str())
                })
                .filter(|text| !text.is_empty())
                .collect::<Vec<_>>()
                .join("\n\n"),
            _ => String::new(),
        };
        if !text.trim().is_empty() {
            let mut ext = Ext::new();
            ext.insert("instructions".into(), json!(true));
            request.items.push(Item::Message {
                role: Role::System,
                parts: vec![Part::text(text)],
                ext,
            });
        }
    }
    match body.get("input") {
        Some(Value::String(text)) => request.items.push(Item::user_text(text.clone())),
        Some(Value::Array(items)) => items
            .iter()
            .for_each(|item| decode_item(item, &mut request.items)),
        Some(item @ Value::Object(_)) => decode_item(item, &mut request.items),
        _ => {}
    }
    let mut declared = Vec::new();
    if let Some(input) = body.get("input") {
        collect_declared(input, &mut declared);
    }
    if !declared.is_empty() {
        request
            .ext
            .insert(DECLARED_TOOLS.into(), Value::Array(declared));
    }
    request.tools = body
        .get("tools")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(decode_tool)
        .collect();
    request.tool_choice = match body.get("tool_choice") {
        Some(Value::String(choice)) => match choice.as_str() {
            "none" => Some(ToolChoice::None),
            "required" => Some(ToolChoice::Required),
            _ => Some(ToolChoice::Auto),
        },
        Some(choice @ Value::Object(_)) => match choice.get("type").and_then(Value::as_str) {
            Some("function") => {
                choice
                    .get("name")
                    .and_then(Value::as_str)
                    .map(|name| ToolChoice::Named {
                        name: name.to_string(),
                        namespace: choice
                            .get("namespace")
                            .and_then(Value::as_str)
                            .map(str::to_string),
                        kind: CallKind::Function,
                    })
            }
            Some("custom") => {
                choice
                    .get("name")
                    .and_then(Value::as_str)
                    .map(|name| ToolChoice::Named {
                        name: name.to_string(),
                        namespace: None,
                        kind: CallKind::Custom,
                    })
            }
            Some("tool_search") => Some(ToolChoice::Named {
                name: super::tools::TOOL_SEARCH_NAME.into(),
                namespace: None,
                kind: CallKind::ToolSearch,
            }),
            _ => Some(ToolChoice::Auto),
        },
        _ => None,
    };
    Ok(request)
}

fn encode_part(part: &Part, assistant: bool) -> Option<Value> {
    match part {
        Part::Text { text, .. } => Some(json!({
            "type": if assistant { "output_text" } else { "input_text" },
            "text": text
        })),
        Part::Refusal(text) => Some(if assistant {
            json!({"type": "refusal", "refusal": text})
        } else {
            json!({"type": "input_text", "text": text})
        }),
        Part::Image { source, detail, .. } => {
            let mut image = match source {
                MediaSource::FileId(id) => json!({"type": "input_image", "file_id": id}),
                MediaSource::Url(url)
                    if !(url.starts_with("http://") || url.starts_with("https://")) =>
                {
                    return None
                }
                other => json!({"type": "input_image", "image_url": other.as_url()}),
            };
            if let Some(detail) = detail {
                image["detail"] = json!(detail);
            }
            Some(image)
        }
        Part::File {
            source, filename, ..
        } => {
            let mut file = match source {
                MediaSource::FileId(id) => json!({"type": "input_file", "file_id": id}),
                MediaSource::Url(url) => json!({"type": "input_file", "file_url": url}),
                data => json!({"type": "input_file", "file_data": data.as_url()}),
            };
            file["filename"] = json!(filename.clone().unwrap_or_else(|| "document.pdf".into()));
            Some(file)
        }
        Part::Native {
            format: WireFormat::OpenAiResponses,
            value,
        } => Some(value.clone()),
        Part::Native { .. } => None,
    }
}

/// An Anthropic `tool_result` as Responses output, byte-compatible with the
/// previous converter.
fn anthropic_result_output(block: &Value) -> Value {
    let is_error = block.get("is_error").and_then(Value::as_bool) == Some(true);
    let content = block.get("content");
    if !is_error {
        if let Some(text @ Value::String(_)) = content {
            if let Some(output) = alternate_images(text) {
                return Value::Array(output);
            }
            return text.clone();
        }
    }
    let mut output = Vec::new();
    if is_error {
        output.push(json!({"type": "input_text", "text": TOOL_RESULT_ERROR_MARKER}));
    }
    let as_text =
        |value: &Value| json!({"type": "input_text", "text": canonical_json_string(value)});
    match content {
        Some(text @ Value::String(inner)) => match alternate_images(text) {
            Some(mut alternate) => output.append(&mut alternate),
            None => output.push(json!({"type": "input_text", "text": inner})),
        },
        Some(Value::Array(blocks)) => {
            for part in blocks {
                match part.get("type").and_then(Value::as_str) {
                    Some("text") => {
                        if let Some(text) = part.get("text").and_then(Value::as_str) {
                            output.push(json!({"type": "input_text", "text": text}));
                        }
                    }
                    Some("image" | "document") => {
                        let converted = super::anthropic::decode_part_public(part)
                            .and_then(|part| encode_part(&part, false));
                        match converted {
                            Some(value) => output.push(value),
                            None => match alternate_images(part) {
                                Some(mut alternate) => output.append(&mut alternate),
                                None => output.push(as_text(part)),
                            },
                        }
                    }
                    _ => match alternate_images(part) {
                        Some(mut alternate) => output.append(&mut alternate),
                        None => output.push(as_text(part)),
                    },
                }
            }
        }
        Some(value) => match alternate_images(value) {
            Some(mut alternate) => output.append(&mut alternate),
            None => output.push(as_text(value)),
        },
        None => {}
    }
    Value::Array(output)
}

fn alternate_images(value: &Value) -> Option<Vec<Value>> {
    let mut cleaned = value.clone();
    let replacement = json!({"type": "input_text", "text": TOOL_RESULT_MEDIA_ATTACHED_MARKER});
    let mut media = Vec::new();
    let replaced = tool_media::strip_and_clamp_media_from_tool_value(
        &mut cleaned,
        &mut media,
        ToolMediaScope::ImagesOnly,
        &replacement,
        TOOL_RESULT_MEDIA_ATTACHED_MARKER,
    );
    if replaced == 0 {
        return None;
    }
    let mut output = Vec::new();
    match &cleaned {
        Value::String(text) if !text.is_empty() => {
            output.push(json!({"type": "input_text", "text": text}))
        }
        Value::Array(parts) => {
            for part in parts {
                match part.get("type").and_then(Value::as_str) {
                    Some("input_text" | "output_text" | "text") => {
                        if let Some(text) = part.get("text").and_then(Value::as_str) {
                            output.push(json!({"type": "input_text", "text": text}));
                        }
                    }
                    _ => output
                        .push(json!({"type": "input_text", "text": canonical_json_string(part)})),
                }
            }
        }
        Value::Object(object)
            if matches!(
                object.get("type").and_then(Value::as_str),
                Some("input_text" | "output_text" | "text")
            ) =>
        {
            if let Some(text) = object.get("text").and_then(Value::as_str) {
                output.push(json!({"type": "input_text", "text": text}));
            }
        }
        Value::Null | Value::String(_) => {}
        other => output.push(json!({"type": "input_text", "text": canonical_json_string(other)})),
    }
    for part in &media {
        if let Some(url) = part
            .pointer("/image_url/url")
            .and_then(Value::as_str)
            .filter(|url| !url.trim().is_empty())
        {
            let mut image = json!({"type": "input_image", "image_url": url});
            if let Some(detail) = part.pointer("/image_url/detail") {
                image["detail"] = detail.clone();
            }
            output.push(image);
        }
    }
    Some(output)
}

fn encode_output(item: &Item) -> Value {
    let Item::Output {
        call_id,
        parts,
        plain,
        is_error,
        kind,
        ext,
        ..
    } = item
    else {
        return Value::Null;
    };
    if let Some(source) = ext.get(SOURCE_ITEM) {
        return source.clone();
    }
    let output = if let Some(block) = ext.get(ANTHROPIC_RESULT) {
        anthropic_result_output(block)
    } else if let Some(raw) = ext.get("raw_output") {
        raw.clone()
    } else if *plain && !*is_error && parts.len() == 1 && parts[0].as_text().is_some() {
        json!(parts[0].as_text().unwrap_or_default())
    } else {
        let mut out = Vec::new();
        if *is_error {
            out.push(json!({"type": "input_text", "text": TOOL_RESULT_ERROR_MARKER}));
        }
        out.extend(parts.iter().filter_map(|part| encode_part(part, false)));
        Value::Array(out)
    };
    let kind = match kind {
        CallKind::Custom => "custom_tool_call_output",
        CallKind::ToolSearch => "tool_search_output",
        CallKind::Function => "function_call_output",
    };
    json!({"type": kind, "call_id": call_id, "output": output})
}

fn encode_call(item: &Item, ex: &Exchange, status: Option<&str>) -> Value {
    let Item::Call {
        call_id,
        id,
        name,
        namespace,
        arguments,
        kind,
        ..
    } = item
    else {
        return Value::Null;
    };
    let mut value = match kind {
        CallKind::Custom => {
            json!({"type": "custom_tool_call", "call_id": call_id, "name": name, "input": arguments})
        }
        CallKind::ToolSearch => json!({
            "type": "tool_search_call",
            "call_id": call_id,
            "execution": "client",
            "arguments": serde_json::from_str::<Value>(arguments).ok().filter(Value::is_object).unwrap_or_else(|| json!({}))
        }),
        CallKind::Function => {
            let mut value = json!({"type": "function_call", "call_id": call_id, "name": name, "arguments": arguments});
            if ex.client() == WireFormat::OpenAiResponses {
                if let Some(namespace) = namespace.as_deref().filter(|ns| !ns.is_empty()) {
                    value["namespace"] = json!(namespace);
                }
            } else if let Some(namespace) = namespace.as_deref().filter(|ns| !ns.is_empty()) {
                value["name"] = json!(super::tools::flat_name(namespace, name));
            }
            value
        }
    };
    if let Some(status) = status {
        value["status"] = json!(status);
        let prefix = match kind {
            CallKind::Custom => "ctc",
            _ => "fc",
        };
        if *kind != CallKind::ToolSearch {
            value["id"] = json!(id.clone().unwrap_or_else(|| format!("{prefix}_{call_id}")));
        }
    }
    value
}

pub fn encode_request(request: &Request, ex: &Exchange) -> Result<Value, ProxyError> {
    let mut instructions = Vec::new();
    let mut input = Vec::new();
    let mut leading = true;
    for item in &request.items {
        match item {
            Item::Message { role, parts, .. } if role.is_system() => {
                let text = parts
                    .iter()
                    .filter_map(Part::as_text)
                    .filter(|t| !t.trim().is_empty())
                    .collect::<Vec<_>>()
                    .join("\n\n");
                if text.is_empty() {
                    continue;
                }
                if leading {
                    instructions.push(text);
                } else {
                    input.push(json!({
                        "role": if *role == Role::System { "system" } else { "developer" },
                        "content": [{"type": "input_text", "text": text}]
                    }));
                }
            }
            Item::Message { role, parts, ext } => {
                leading = false;
                let assistant = *role == Role::Assistant;
                let mut content = Vec::new();
                for part in parts {
                    if let Part::Native {
                        format: WireFormat::OpenAiResponses,
                        value,
                    } = part
                    {
                        if value.get("role").is_none()
                            && value
                                .get("type")
                                .is_some_and(|t| t != "input_text" && t != "output_text")
                        {
                            if !content.is_empty() {
                                input.push(json!({"role": if assistant { "assistant" } else { "user" }, "content": std::mem::take(&mut content)}));
                            }
                            input.push(value.clone());
                            continue;
                        }
                    }
                    if let Some(value) = encode_part(part, assistant) {
                        content.push(value);
                    }
                }
                if !content.is_empty() {
                    let mut message = json!({"role": if assistant { "assistant" } else { "user" }, "content": content});
                    if let Some(id) = ext.get("id") {
                        message["id"] = id.clone();
                        message["type"] = json!("message");
                    }
                    input.push(message);
                }
            }
            Item::Reasoning { id, text, opaque } => {
                leading = false;
                let id = id
                    .clone()
                    .unwrap_or_else(|| format!("rs_{}", uuid::Uuid::new_v4().simple()));
                if let Some(value) = opaque
                    .as_ref()
                    .and_then(|opaque| envelope::to_responses_item(&id, text, Some(opaque)))
                {
                    input.push(value);
                }
            }
            Item::Call { .. } => {
                leading = false;
                input.push(encode_call(item, ex, None));
            }
            Item::Output { .. } => {
                leading = false;
                input.push(encode_output(item));
            }
        }
    }
    // A reasoning item needs a following item of the same generation.
    let mut index = input.len();
    let mut has_follower = false;
    while index > 0 {
        index -= 1;
        let kind = input[index].get("type").and_then(Value::as_str);
        let assistant = input[index].get("role").and_then(Value::as_str) == Some("assistant");
        if kind == Some("reasoning") {
            if !has_follower {
                input.remove(index);
            }
        } else {
            has_follower = matches!(
                kind,
                Some("function_call" | "custom_tool_call" | "tool_search_call" | "web_search_call")
            ) || assistant;
        }
    }
    let mut result = json!({"model": request.model, "input": input, "stream": request.stream});
    if !instructions.is_empty() {
        result["instructions"] = json!(instructions.join("\n\n"));
    }
    if let Some(max) = ex.route.max_tokens_override.or(request.max_output_tokens) {
        result["max_output_tokens"] = json!(max);
    }
    if let Some(temperature) = request.temperature {
        result["temperature"] = json!(temperature);
    }
    if let Some(top_p) = request.top_p {
        result["top_p"] = json!(top_p);
    }
    let caps = &ex.route.caps;
    if caps.reasoning.effort == EffortParam::None
        && caps.reasoning.thinking == crate::domain::ThinkingParam::None
        && !matches!(ex.route.dialect, Dialect::Copilot | Dialect::CodexOAuth)
        && super::chat::takes_reasoning_effort(&request.model)
    {
        if let Some(effort) = request.reasoning.as_ref().and_then(|r| {
            r.effort.clone().or_else(|| {
                r.budget_tokens
                    .map(|b| reasoning::effort_from_budget(Some(b)).to_string())
            })
        }) {
            result["reasoning"] = json!({"effort": effort});
        }
    } else {
        reasoning::apply_responses(&mut result, request, caps);
    }
    let mut tools: Vec<Value> = ex
        .tools
        .flat
        .iter()
        .map(|tool| {
            let mut value = json!({"type": "function", "name": tool.name, "parameters": super::chat::clean_schema(tool.parameters.clone())});
            if let Some(description) = &tool.description {
                value["description"] = json!(description);
            }
            if let Some(strict) = tool.strict {
                value["strict"] = json!(strict);
            }
            value
        })
        .collect();
    tools.extend(request.tools.iter().filter_map(|tool| match &tool.kind {
        ToolKind::Native {
            format: WireFormat::OpenAiResponses,
            value,
        } => Some(value.clone()),
        _ => None,
    }));
    if !tools.is_empty() {
        result["tools"] = Value::Array(tools);
        if let Some(choice) = &request.tool_choice {
            result["tool_choice"] = match choice {
                ToolChoice::Auto => json!("auto"),
                ToolChoice::None => json!("none"),
                ToolChoice::Required => json!("required"),
                ToolChoice::Named {
                    name,
                    namespace,
                    kind,
                } => {
                    json!({"type": "function", "name": ex.tools.flat_for(name, namespace.as_deref(), kind)})
                }
            };
        }
        if let Some(parallel) = request.parallel_tool_calls {
            result["parallel_tool_calls"] = json!(parallel);
        }
    }
    if let Some(format) = &request.response_format {
        result["text"] = json!({"format": format});
    }
    if let Some(key) = ex
        .route
        .prompt_cache_key
        .clone()
        .or_else(|| request.prompt_cache_key.clone())
    {
        result["prompt_cache_key"] = json!(key);
    }
    if let Some(metadata) = &request.metadata {
        if ex.route.client != WireFormat::Anthropic {
            result["metadata"] = metadata.clone();
        }
    }
    if let Some(user) = &request.user {
        result["user"] = json!(user);
    }
    Ok(result)
}

// ---------------------------------------------------------------- reply

pub fn usage_from(usage: &Value) -> Usage {
    let number = |pointer: &str| usage.pointer(pointer).and_then(Value::as_u64);
    let input = number("/input_tokens")
        .or_else(|| number("/prompt_tokens"))
        .unwrap_or(0);
    let cache_read = number("/cache_read_input_tokens")
        .or_else(|| number("/input_tokens_details/cached_tokens"))
        .or_else(|| number("/prompt_tokens_details/cached_tokens"))
        .unwrap_or(0);
    let cache_write = number("/cache_creation_input_tokens")
        .or_else(|| number("/input_tokens_details/cache_write_tokens"))
        .or_else(|| number("/prompt_tokens_details/cache_write_tokens"))
        .unwrap_or(0);
    Usage {
        input,
        output: number("/output_tokens")
            .or_else(|| number("/completion_tokens"))
            .unwrap_or(0),
        cache_read,
        cache_write,
        reasoning: number("/output_tokens_details/reasoning_tokens").unwrap_or(0),
    }
}

pub fn usage_to(usage: &Usage) -> Value {
    let mut value = json!({
        "input_tokens": usage.input,
        "output_tokens": usage.output,
        "total_tokens": usage.input + usage.output,
        "output_tokens_details": {"reasoning_tokens": usage.reasoning},
    });
    if usage.cache_read > 0 || usage.cache_write > 0 {
        value["input_tokens_details"] =
            json!({"cached_tokens": usage.cache_read, "cache_write_tokens": usage.cache_write});
    }
    if usage.cache_write > 0 {
        value["cache_creation_input_tokens"] = json!(usage.cache_write);
    }
    value
}

fn decode_output_item(item: &Value, tools: &ToolRegistry) -> Option<Item> {
    match item.get("type").and_then(Value::as_str)? {
        "reasoning" => {
            let (opaque, text) = match envelope::from_responses(item) {
                Some((opaque, text)) => (
                    Some(opaque),
                    text.unwrap_or_else(|| envelope::summary_text(item)),
                ),
                None => (None, envelope::summary_text(item)),
            };
            Some(Item::Reasoning {
                id: item.get("id").and_then(Value::as_str).map(str::to_string),
                text,
                opaque,
            })
        }
        "message" => {
            let parts: Vec<Part> = item
                .get("content")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|part| match part.get("type").and_then(Value::as_str) {
                    Some("output_text" | "text") => Some(Part::text(
                        part.get("text").and_then(Value::as_str).unwrap_or_default(),
                    )),
                    Some("refusal") => Some(Part::Refusal(
                        part.get("refusal")
                            .and_then(Value::as_str)
                            .unwrap_or_default()
                            .to_string(),
                    )),
                    _ => None,
                })
                .collect();
            let mut ext = Ext::new();
            if let Some(id) = item.get("id").and_then(Value::as_str) {
                ext.insert("id".into(), json!(id));
            }
            Some(Item::Message {
                role: Role::Assistant,
                parts,
                ext,
            })
        }
        "function_call" => {
            let flat = item.get("name").and_then(Value::as_str).unwrap_or_default();
            let raw = common::normalize_args(
                item.get("arguments")
                    .and_then(Value::as_str)
                    .unwrap_or_default(),
            );
            let (name, mut namespace, kind, arguments) = restore_call(tools, flat, &raw);
            if let Some(ns) = item.get("namespace").and_then(Value::as_str) {
                namespace = Some(ns.to_string());
            }
            Some(Item::Call {
                call_id: item
                    .get("call_id")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
                id: item.get("id").and_then(Value::as_str).map(str::to_string),
                name,
                namespace,
                arguments,
                kind,
                signature: None,
                ext: Ext::new(),
            })
        }
        "custom_tool_call" => Some(Item::Call {
            call_id: item
                .get("call_id")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string(),
            id: item.get("id").and_then(Value::as_str).map(str::to_string),
            name: item
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string(),
            namespace: None,
            arguments: item
                .get("input")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string(),
            kind: CallKind::Custom,
            signature: None,
            ext: Ext::new(),
        }),
        "tool_search_call" => Some(Item::Call {
            call_id: item
                .get("call_id")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string(),
            id: item.get("id").and_then(Value::as_str).map(str::to_string),
            name: super::tools::TOOL_SEARCH_NAME.into(),
            namespace: None,
            arguments: item
                .get("arguments")
                .map(canonical_json_string)
                .unwrap_or_else(|| "{}".into()),
            kind: CallKind::ToolSearch,
            signature: None,
            ext: Ext::new(),
        }),
        _ => None,
    }
}

fn status_of(body: &Value, has_calls: bool) -> (StopReason, Status) {
    match body.get("status").and_then(Value::as_str) {
        Some("failed") => {
            let error = body.get("error").cloned().unwrap_or_default();
            (
                StopReason::EndTurn,
                Status::Failed(IrError {
                    status: 502,
                    kind: error
                        .get("type")
                        .and_then(Value::as_str)
                        .unwrap_or("api_error")
                        .to_string(),
                    message: error
                        .get("message")
                        .and_then(Value::as_str)
                        .unwrap_or("upstream response failed")
                        .to_string(),
                    code: error
                        .get("code")
                        .and_then(Value::as_str)
                        .map(str::to_string),
                }),
            )
        }
        Some("incomplete") => {
            let stop = match body
                .pointer("/incomplete_details/reason")
                .and_then(Value::as_str)
            {
                Some("content_filter") => StopReason::ContentFilter,
                _ => StopReason::MaxTokens,
            };
            (stop, Status::Incomplete)
        }
        _ => (
            if has_calls {
                StopReason::ToolUse
            } else {
                StopReason::EndTurn
            },
            Status::Completed,
        ),
    }
}

pub fn decode_reply(body: Value, ex: &Exchange) -> Result<Reply, ProxyError> {
    if body.get("error").is_some_and(|error| !error.is_null()) && body.get("output").is_none() {
        let mut reply = Reply::empty("", "");
        reply.status = Status::Failed(
            super::common_error(502, &body)
                .unwrap_or_else(|| IrError::new(502, "api_error", body.to_string())),
        );
        return Ok(reply);
    }
    let mut reply = Reply::empty(
        body.get("id").and_then(Value::as_str).unwrap_or_default(),
        body.get("model")
            .and_then(Value::as_str)
            .unwrap_or_default(),
    );
    reply.created = body.get("created_at").and_then(Value::as_u64);
    reply.items = body
        .get("output")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|item| decode_output_item(item, &ex.tools))
        .collect();
    let (stop, status) = status_of(&body, reply.has_calls());
    reply.stop = stop;
    reply.status = status;
    if let Some(usage) = body.get("usage") {
        reply.usage = usage_from(usage);
    }
    Ok(reply)
}

fn response_id(id: &str) -> String {
    if id.is_empty() {
        format!("resp_{}", uuid::Uuid::new_v4().simple())
    } else if id.starts_with("resp_") {
        id.to_string()
    } else {
        format!("resp_{id}")
    }
}

fn status_fields(reply_stop: StopReason, status: &Status) -> (&'static str, Option<&'static str>) {
    match status {
        Status::Failed(_) => ("failed", None),
        _ => match reply_stop.incomplete_reason() {
            Some(reason) => ("incomplete", Some(reason)),
            None => ("completed", None),
        },
    }
}

/// Output items for a reply, in client shape.
fn output_items(reply: &Reply, ex: &Exchange, response_id: &str) -> Vec<Value> {
    let mut output = Vec::new();
    let mut pending_reasoning: Option<String> = None;
    let mut message_index = 0;
    for item in &reply.items {
        match item {
            Item::Reasoning { id, text, opaque } => {
                let id = id.clone().unwrap_or_else(|| format!("rs_{response_id}"));
                let value = envelope::to_responses_item(&id, text, opaque.as_ref()).or_else(|| {
                    (!text.is_empty()).then(|| json!({"id": id, "type": "reasoning", "summary": [{"type": "summary_text", "text": text}]}))
                });
                if opaque.is_none() && !text.is_empty() {
                    pending_reasoning = Some(text.clone());
                }
                output.extend(value);
            }
            Item::Message { parts, ext, .. } => {
                let content: Vec<Value> = parts
                    .iter()
                    .filter_map(|part| match part {
                        Part::Text { text, .. } if !text.is_empty() => {
                            Some(json!({"type": "output_text", "text": text, "annotations": []}))
                        }
                        Part::Refusal(text) if !text.is_empty() => {
                            Some(json!({"type": "refusal", "refusal": text}))
                        }
                        _ => None,
                    })
                    .collect();
                if content.is_empty() {
                    continue;
                }
                let id = ext
                    .get("id")
                    .and_then(Value::as_str)
                    .map(str::to_string)
                    .unwrap_or_else(|| {
                        if message_index == 0 {
                            format!("{response_id}_msg")
                        } else {
                            format!("{response_id}_msg_{message_index}")
                        }
                    });
                message_index += 1;
                output.push(json!({"id": id, "type": "message", "status": "completed", "role": "assistant", "content": content}));
            }
            Item::Call { .. } => {
                let mut value = encode_call(item, ex, Some("completed"));
                if let Some(text) = &pending_reasoning {
                    value["reasoning_content"] = json!(text);
                }
                output.push(value);
            }
            Item::Output { .. } => {}
        }
    }
    output
}

fn response_object(reply: &Reply, ex: &Exchange, id: &str, output: Vec<Value>) -> Value {
    let (status, incomplete) = status_fields(reply.stop, &reply.status);
    let mut value = json!({
        "id": id,
        "object": "response",
        "created_at": reply.created.unwrap_or(0),
        "status": status,
        "model": if reply.model.is_empty() { ex.client_model.clone() } else { reply.model.clone() },
        "output": output,
        "usage": usage_to(&reply.usage),
    });
    if let Some(reason) = incomplete {
        value["incomplete_details"] = json!({"reason": reason});
    }
    if let Status::Failed(error) = &reply.status {
        value["error"] = json!({"code": error.code.clone().unwrap_or_else(|| error.kind.clone()), "message": error.message});
    }
    value
}

pub fn encode_reply(reply: &Reply, ex: &Exchange) -> Result<Value, ProxyError> {
    let id = response_id(&reply.id);
    let output = output_items(reply, ex, &id);
    Ok(response_object(reply, ex, &id, output))
}

// ---------------------------------------------------------------- stream

struct Slot {
    index: usize,
    kind: String,
    text: String,
    args: String,
    /// The item as the upstream announced it.
    item: Value,
}

pub struct StreamDecoder {
    tools: ToolRegistry,
    started: bool,
    next: usize,
    /// Upstream output index → slot.
    slots: BTreeMap<u64, Slot>,
    /// Upstream output indexes already closed.
    closed: std::collections::BTreeSet<u64>,
    finished: bool,
    produced: bool,
    /// A tool call was streamed (the final `output` may be empty).
    saw_call: bool,
    usage: Usage,
}

impl StreamDecoder {
    pub fn new(ex: &Exchange) -> Self {
        Self {
            tools: ex.tools.clone(),
            started: false,
            next: 0,
            slots: BTreeMap::new(),
            closed: Default::default(),
            finished: false,
            produced: false,
            saw_call: false,
            usage: Usage::default(),
        }
    }

    fn start(&mut self, response: &Value, out: &mut Vec<Event>) {
        if self.started {
            return;
        }
        self.started = true;
        out.push(Event::Start {
            id: response
                .get("id")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string(),
            model: response
                .get("model")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string(),
            usage: Usage::default(),
        });
    }

    fn open(&mut self, position: u64, item: &Value, out: &mut Vec<Event>) {
        if self.slots.contains_key(&position) {
            return;
        }
        let kind = item
            .get("type")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        let head = match kind.as_str() {
            "message" => Head::Message {
                role: Role::Assistant,
            },
            "reasoning" => Head::Reasoning {
                id: item.get("id").and_then(Value::as_str).map(str::to_string),
            },
            "function_call" | "custom_tool_call" | "tool_search_call" => {
                let (name, namespace, kind, _) = match kind.as_str() {
                    "function_call" => {
                        let flat = item.get("name").and_then(Value::as_str).unwrap_or_default();
                        let (name, ns, kind, args) = restore_call(&self.tools, flat, "");
                        (
                            name,
                            item.get("namespace")
                                .and_then(Value::as_str)
                                .map(str::to_string)
                                .or(ns),
                            kind,
                            args,
                        )
                    }
                    "custom_tool_call" => (
                        item.get("name")
                            .and_then(Value::as_str)
                            .unwrap_or_default()
                            .to_string(),
                        None,
                        CallKind::Custom,
                        String::new(),
                    ),
                    _ => (
                        super::tools::TOOL_SEARCH_NAME.to_string(),
                        None,
                        CallKind::ToolSearch,
                        String::new(),
                    ),
                };
                Head::Call {
                    call_id: item
                        .get("call_id")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_string(),
                    id: item.get("id").and_then(Value::as_str).map(str::to_string),
                    name,
                    namespace,
                    kind,
                }
            }
            _ => return,
        };
        self.produced = true;
        let index = self.next;
        self.next += 1;
        out.push(Event::ItemStart { index, head });
        self.slots.insert(
            position,
            Slot {
                index,
                kind,
                text: String::new(),
                args: String::new(),
                item: item.clone(),
            },
        );
    }

    fn close(&mut self, position: u64, item: &Value, out: &mut Vec<Event>) {
        if !self.slots.contains_key(&position) {
            self.open(position, item, out);
        }
        let Some(slot) = self.slots.remove(&position) else {
            return;
        };
        self.closed.insert(position);
        let Some(mut decoded) = decode_output_item(item, &self.tools) else {
            return;
        };
        self.saw_call |= matches!(decoded, Item::Call { .. });
        // Fill text the done event may leave out.
        match &mut decoded {
            Item::Message { parts, .. } if parts.is_empty() && !slot.text.is_empty() => {
                parts.push(Part::text(slot.text.clone()))
            }
            Item::Reasoning { text, .. } if text.is_empty() && !slot.text.is_empty() => {
                *text = slot.text.clone()
            }
            Item::Call {
                arguments, kind, ..
            } if (arguments.is_empty() || arguments == "{}") && !slot.args.is_empty() => {
                *arguments = match kind {
                    CallKind::Custom => slot.args.clone(),
                    _ => common::normalize_args(&slot.args),
                };
            }
            _ => {}
        }
        if let Item::Call {
            arguments,
            kind: CallKind::Function,
            ..
        } = &decoded
        {
            if slot.args.is_empty() && arguments != "{}" {
                out.push(Event::ArgsDelta {
                    index: slot.index,
                    delta: arguments.clone(),
                });
            }
        }
        if let Item::Message { parts, .. } = &decoded {
            if slot.text.is_empty() {
                let text = common::joined_text(parts);
                if !text.is_empty() {
                    out.push(Event::TextDelta {
                        index: slot.index,
                        text,
                    });
                }
            }
        }
        out.push(Event::ItemDone {
            index: slot.index,
            item: decoded,
        });
    }

    fn finish_with(&mut self, response: &Value, out: &mut Vec<Event>) {
        if self.finished {
            return;
        }
        self.start(response, out);
        // Items the upstream never closed: take them from the final output.
        if let Some(items) = response.get("output").and_then(Value::as_array) {
            for (position, item) in items.iter().enumerate() {
                if !self.closed.contains(&(position as u64)) {
                    self.close(position as u64, item, out);
                }
            }
        }
        let open: Vec<u64> = self.slots.keys().copied().collect();
        for position in open {
            let slot = &self.slots[&position];
            let item = match slot.kind.as_str() {
                "message" => {
                    json!({"type": "message", "content": [{"type": "output_text", "text": slot.text}]})
                }
                "reasoning" => {
                    json!({"type": "reasoning", "summary": [{"type": "summary_text", "text": slot.text}]})
                }
                "function_call" => {
                    let mut item = slot.item.clone();
                    item["arguments"] = Value::String(slot.args.clone());
                    item
                }
                "custom_tool_call" => {
                    let mut item = slot.item.clone();
                    item["input"] = Value::String(slot.args.clone());
                    item
                }
                _ => continue,
            };
            self.close(position, &item, out);
        }
        if let Some(usage) = response.get("usage").filter(|usage| usage.is_object()) {
            self.usage = usage_from(usage);
        }
        let has_calls = self.saw_call
            || response
                .get("output")
                .and_then(Value::as_array)
                .is_some_and(|items| {
                    items.iter().any(|item| {
                        matches!(
                            item.get("type").and_then(Value::as_str),
                            Some("function_call" | "custom_tool_call" | "tool_search_call")
                        )
                    })
                });
        let (stop, status) = status_of(response, has_calls);
        self.finished = true;
        out.push(Event::Finish {
            stop,
            status,
            usage: self.usage,
            stop_sequence: None,
        });
    }
}

impl Decoder for StreamDecoder {
    fn feed(&mut self, sse: &Sse, out: &mut Vec<Event>) {
        if self.finished {
            return;
        }
        let Some(data) = sse.json() else {
            return;
        };
        let kind = data
            .get("type")
            .and_then(Value::as_str)
            .or(sse.event.as_deref())
            .unwrap_or_default()
            .to_string();
        let position = data
            .get("output_index")
            .and_then(Value::as_u64)
            .unwrap_or(0);
        match kind.as_str() {
            "response.created" | "response.in_progress" => {
                if let Some(response) = data.get("response") {
                    self.start(response, out);
                }
            }
            "response.output_item.added" => {
                self.start(&Value::Null, out);
                if let Some(item) = data.get("item") {
                    self.open(position, item, out);
                }
            }
            "response.output_text.delta" | "response.refusal.delta" => {
                let delta = data
                    .get("delta")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                if !self.slots.contains_key(&position) {
                    self.start(&Value::Null, out);
                    self.open(position, &json!({"type": "message"}), out);
                }
                if let Some(slot) = self.slots.get_mut(&position) {
                    if !delta.is_empty() {
                        slot.text.push_str(delta);
                        out.push(Event::TextDelta {
                            index: slot.index,
                            text: delta.to_string(),
                        });
                    }
                }
            }
            "response.reasoning_summary_text.delta" | "response.reasoning_text.delta" => {
                let delta = data
                    .get("delta")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                if !self.slots.contains_key(&position) {
                    self.start(&Value::Null, out);
                    self.open(position, &json!({"type": "reasoning"}), out);
                }
                if let Some(slot) = self.slots.get_mut(&position) {
                    if !delta.is_empty() {
                        if kind == "response.reasoning_summary_text.delta"
                            && !slot.text.is_empty()
                            && data
                                .get("summary_index")
                                .and_then(Value::as_u64)
                                .unwrap_or(0)
                                > 0
                            && slot.args.is_empty()
                        {
                            slot.args.push('x');
                            slot.text.push_str("\n\n");
                            out.push(Event::ReasoningDelta {
                                index: slot.index,
                                text: "\n\n".into(),
                            });
                        }
                        slot.text.push_str(delta);
                        out.push(Event::ReasoningDelta {
                            index: slot.index,
                            text: delta.to_string(),
                        });
                    }
                }
            }
            "response.function_call_arguments.delta" | "response.custom_tool_call_input.delta" => {
                let delta = data
                    .get("delta")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                if let Some(slot) = self.slots.get_mut(&position) {
                    if !delta.is_empty() {
                        slot.args.push_str(delta);
                        if kind == "response.function_call_arguments.delta" {
                            out.push(Event::ArgsDelta {
                                index: slot.index,
                                delta: delta.to_string(),
                            });
                        }
                    }
                }
            }
            "response.function_call_arguments.done" | "response.custom_tool_call_input.done" => {
                let field = if kind == "response.function_call_arguments.done" {
                    "arguments"
                } else {
                    "input"
                };
                let full = data.get(field).and_then(Value::as_str).unwrap_or_default();
                if let Some(slot) = self.slots.get_mut(&position) {
                    if slot.args.is_empty() && !full.is_empty() {
                        slot.args.push_str(full);
                        if field == "arguments" {
                            out.push(Event::ArgsDelta {
                                index: slot.index,
                                delta: full.to_string(),
                            });
                        }
                    }
                }
            }
            "response.output_item.done" => {
                if let Some(item) = data.get("item") {
                    self.start(&Value::Null, out);
                    self.close(position, item, out);
                }
            }
            "response.completed" | "response.incomplete" | "response.failed" | "response.done" => {
                let response = data.get("response").cloned().unwrap_or_default();
                self.finish_with(&response, out);
            }
            "error" => {
                let error = data.get("error").cloned().unwrap_or(data.clone());
                self.finished = true;
                out.push(Event::Finish {
                    stop: StopReason::EndTurn,
                    status: Status::Failed(IrError {
                        status: 502,
                        kind: error
                            .get("type")
                            .and_then(Value::as_str)
                            .unwrap_or("api_error")
                            .to_string(),
                        message: error
                            .get("message")
                            .and_then(Value::as_str)
                            .unwrap_or("upstream stream error")
                            .to_string(),
                        code: error
                            .get("code")
                            .and_then(Value::as_str)
                            .map(str::to_string),
                    }),
                    usage: self.usage,
                    stop_sequence: None,
                });
            }
            _ => {}
        }
    }

    fn finish(&mut self, out: &mut Vec<Event>) {
        if self.finished {
            return;
        }
        if !self.produced {
            self.finished = true;
            out.push(Event::Finish {
                stop: StopReason::EndTurn,
                status: Status::Failed(IrError::new(
                    502,
                    "api_error",
                    "upstream stream ended before any output",
                )),
                usage: self.usage,
                stop_sequence: None,
            });
            return;
        }
        self.finish_with(
            &json!({"status": "incomplete", "incomplete_details": {"reason": "max_output_tokens"}}),
            out,
        );
    }

    fn finished(&self) -> bool {
        self.finished
    }
}

struct OpenItem {
    position: usize,
    head: Head,
    text: String,
    args: String,
}

pub struct StreamEncoder {
    ex: Exchange,
    id: String,
    model: String,
    sequence: u64,
    started: bool,
    open: BTreeMap<usize, OpenItem>,
    output: Vec<Value>,
    /// Finished items by IR index: the final output keeps upstream order even
    /// when a later item was announced first.
    finished_items: BTreeMap<usize, Value>,
    pending_reasoning: Option<String>,
    done: bool,
    message_count: usize,
}

impl StreamEncoder {
    pub fn new(ex: &Exchange) -> Self {
        Self {
            ex: ex.clone(),
            id: response_id(""),
            model: ex.client_model.clone(),
            sequence: 0,
            started: false,
            open: BTreeMap::new(),
            output: Vec::new(),
            finished_items: BTreeMap::new(),
            pending_reasoning: None,
            done: false,
            message_count: 0,
        }
    }

    fn emit(&mut self, kind: &str, mut data: Value, out: &mut String) {
        data["type"] = json!(kind);
        data["sequence_number"] = json!(self.sequence);
        self.sequence += 1;
        out.push_str(&sse_named(kind, &data));
    }

    fn shell(&self, status: &str) -> Value {
        json!({"id": self.id, "object": "response", "created_at": 0, "status": status, "model": self.model, "output": []})
    }

    fn ensure_started(&mut self, out: &mut String) {
        if self.started {
            return;
        }
        self.started = true;
        let shell = self.shell("in_progress");
        self.emit("response.created", json!({"response": shell}), out);
        let shell = self.shell("in_progress");
        self.emit("response.in_progress", json!({"response": shell}), out);
    }

    fn message_id(&mut self) -> String {
        let id = if self.message_count == 0 {
            format!("{}_msg", self.id)
        } else {
            format!("{}_msg_{}", self.id, self.message_count)
        };
        self.message_count += 1;
        id
    }

    fn added(&mut self, index: usize, head: &Head, out: &mut String) {
        let position = self.output.len() + self.open.len();
        let item = match head {
            Head::Message { .. } => {
                let id = self.message_id();
                json!({"id": id, "type": "message", "status": "in_progress", "role": "assistant", "content": []})
            }
            Head::Reasoning { id } => {
                json!({"id": id.clone().unwrap_or_else(|| format!("rs_{}", self.id)), "type": "reasoning", "summary": []})
            }
            Head::Call {
                call_id,
                id,
                name,
                namespace,
                kind,
            } => {
                let call = Item::Call {
                    call_id: call_id.clone(),
                    id: id.clone(),
                    name: name.clone(),
                    namespace: namespace.clone(),
                    arguments: String::new(),
                    kind: kind.clone(),
                    signature: None,
                    ext: Ext::new(),
                };
                let mut value = encode_call(&call, &self.ex, Some("in_progress"));
                if *kind == CallKind::ToolSearch {
                    value["arguments"] = json!({});
                }
                value
            }
        };
        self.emit(
            "response.output_item.added",
            json!({"output_index": position, "item": item.clone()}),
            out,
        );
        if let Head::Message { .. } = head {
            self.emit(
                "response.content_part.added",
                json!({"output_index": position, "item_id": item["id"], "content_index": 0, "part": {"type": "output_text", "text": "", "annotations": []}}),
                out,
            );
        }
        if let Head::Reasoning { .. } = head {
            self.emit(
                "response.reasoning_summary_part.added",
                json!({"output_index": position, "item_id": item["id"], "summary_index": 0, "part": {"type": "summary_text", "text": ""}}),
                out,
            );
        }
        let mut stored = item;
        stored["__position"] = json!(position);
        self.open.insert(
            index,
            OpenItem {
                position,
                head: head.clone(),
                text: String::new(),
                args: String::new(),
            },
        );
        let _ = stored;
    }

    fn item_id(&self, index: usize) -> Value {
        let Some(open) = self.open.get(&index) else {
            return Value::Null;
        };
        match &open.head {
            Head::Message { .. } => json!(if open.position == 0 || self.message_count <= 1 {
                format!("{}_msg", self.id)
            } else {
                format!("{}_msg_{}", self.id, self.message_count - 1)
            }),
            Head::Reasoning { id } => {
                json!(id.clone().unwrap_or_else(|| format!("rs_{}", self.id)))
            }
            Head::Call {
                call_id, id, kind, ..
            } => json!(id.clone().unwrap_or_else(|| format!(
                "{}_{call_id}",
                if *kind == CallKind::Custom {
                    "ctc"
                } else {
                    "fc"
                }
            ))),
        }
    }
}

impl Encoder for StreamEncoder {
    fn encode(&mut self, event: &Event, out: &mut String) {
        if self.done {
            return;
        }
        match event {
            Event::Start { id, model, .. } => {
                if !self.started {
                    if !id.is_empty() {
                        self.id = response_id(id);
                    }
                    if !model.is_empty() {
                        self.model = model.clone();
                    }
                }
                self.ensure_started(out);
            }
            Event::ItemStart { index, head } => {
                self.ensure_started(out);
                self.added(*index, head, out);
            }
            Event::TextDelta { index, text } => {
                let item_id = self.item_id(*index);
                let Some(open) = self.open.get_mut(index) else {
                    return;
                };
                open.text.push_str(text);
                let position = open.position;
                self.emit("response.output_text.delta", json!({"output_index": position, "item_id": item_id, "content_index": 0, "delta": text}), out);
            }
            Event::ReasoningDelta { index, text } => {
                let item_id = self.item_id(*index);
                let Some(open) = self.open.get_mut(index) else {
                    return;
                };
                open.text.push_str(text);
                let position = open.position;
                self.emit("response.reasoning_summary_text.delta", json!({"output_index": position, "item_id": item_id, "summary_index": 0, "delta": text}), out);
            }
            Event::ArgsDelta { index, delta } => {
                let item_id = self.item_id(*index);
                let Some(open) = self.open.get_mut(index) else {
                    return;
                };
                open.args.push_str(delta);
                let position = open.position;
                if let Head::Call {
                    kind: CallKind::Function,
                    ..
                } = open.head
                {
                    self.emit(
                        "response.function_call_arguments.delta",
                        json!({"output_index": position, "item_id": item_id, "delta": delta}),
                        out,
                    );
                }
            }
            Event::ItemDone { index, item } => {
                let item_id = self.item_id(*index);
                let Some(open) = self.open.remove(index) else {
                    return;
                };
                let position = open.position;
                let mut reply = Reply::empty(&self.id, &self.model);
                reply.items = vec![item.clone()];
                let mut values = output_items(&reply, &self.ex, &self.id);
                let Some(mut value) = values.pop() else {
                    return;
                };
                if value.get("id").is_none() || matches!(item, Item::Message { .. }) {
                    if let Some(id) = item_id.as_str() {
                        if !matches!(
                            item,
                            Item::Call {
                                kind: CallKind::ToolSearch,
                                ..
                            }
                        ) {
                            value["id"] = json!(id);
                        }
                    }
                }
                match item {
                    Item::Message { .. } => {
                        let text = value
                            .pointer("/content/0/text")
                            .and_then(Value::as_str)
                            .unwrap_or_default()
                            .to_string();
                        if open.text.is_empty() && !text.is_empty() {
                            self.emit("response.output_text.delta", json!({"output_index": position, "item_id": item_id, "content_index": 0, "delta": text}), out);
                        }
                        self.emit("response.output_text.done", json!({"output_index": position, "item_id": item_id, "content_index": 0, "text": text}), out);
                        self.emit("response.content_part.done", json!({"output_index": position, "item_id": item_id, "content_index": 0, "part": {"type": "output_text", "text": text, "annotations": []}}), out);
                    }
                    Item::Reasoning { text, opaque, .. } => {
                        if opaque.is_none() && !text.is_empty() {
                            self.pending_reasoning = Some(text.clone());
                        }
                        self.emit("response.reasoning_summary_text.done", json!({"output_index": position, "item_id": item_id, "summary_index": 0, "text": text}), out);
                        self.emit("response.reasoning_summary_part.done", json!({"output_index": position, "item_id": item_id, "summary_index": 0, "part": {"type": "summary_text", "text": text}}), out);
                    }
                    Item::Call {
                        arguments, kind, ..
                    } => {
                        if let Some(reasoning) = &self.pending_reasoning {
                            value["reasoning_content"] = json!(reasoning);
                        }
                        match kind {
                            CallKind::Function => {
                                if open.args.is_empty() && !arguments.is_empty() {
                                    self.emit("response.function_call_arguments.delta", json!({"output_index": position, "item_id": item_id, "delta": arguments}), out);
                                }
                                self.emit("response.function_call_arguments.done", json!({"output_index": position, "item_id": item_id, "arguments": arguments}), out);
                            }
                            CallKind::Custom => {
                                self.emit("response.custom_tool_call_input.delta", json!({"output_index": position, "item_id": item_id, "delta": arguments}), out);
                                self.emit("response.custom_tool_call_input.done", json!({"output_index": position, "item_id": item_id, "input": arguments}), out);
                            }
                            CallKind::ToolSearch => {}
                        }
                    }
                    Item::Output { .. } => {}
                }
                self.emit(
                    "response.output_item.done",
                    json!({"output_index": position, "item": value.clone()}),
                    out,
                );
                while self.output.len() <= position {
                    self.output.push(Value::Null);
                }
                self.output[position] = value.clone();
                self.finished_items.insert(*index, value);
            }
            Event::Finish {
                stop,
                status,
                usage,
                ..
            } => {
                self.ensure_started(out);
                self.done = true;
                let mut reply = Reply::empty(&self.id, &self.model);
                reply.stop = *stop;
                reply.status = status.clone();
                reply.usage = *usage;
                let output: Vec<Value> = self.finished_items.values().cloned().collect();
                let response = response_object(&reply, &self.ex, &self.id, output);
                let kind = match response.get("status").and_then(Value::as_str) {
                    Some("failed") => "response.failed",
                    Some("incomplete") => "response.incomplete",
                    _ => "response.completed",
                };
                self.emit(kind, json!({"response": response}), out);
            }
        }
    }
}
