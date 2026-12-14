//! OpenAI Chat Completions codec.

use std::collections::BTreeMap;

use serde_json::{json, Map, Value};

use super::common::{self, invalid};
use super::events::{sse_data, Event, Head, Sse};
use super::ir::*;
use super::reasoning;
use super::stream::{Decoder, Encoder};
use super::tools::restore_call;
use super::{Exchange, Route};
use crate::domain::{Dialect, EffortParam, WireFormat};
use crate::proxy::error::ProxyError;
use crate::proxy::json_canonical::canonical_json_string;
use crate::proxy::tool_media::{self, ToolMediaScope, TOOL_RESULT_MEDIA_MOVED_MARKER};

/// Fields a Chat upstream accepts as they are.
pub const PASSTHROUGH_FIELDS: &[&str] = &[
    "frequency_penalty",
    "logit_bias",
    "logprobs",
    "metadata",
    "n",
    "presence_penalty",
    "seed",
    "service_tier",
    "stream_options",
    "top_logprobs",
    "user",
];

const TOOL_CALL_REASONING_PLACEHOLDER: &str = "tool call";

pub fn is_o_series(model: &str) -> bool {
    model.len() > 1
        && model.starts_with('o')
        && model.as_bytes().get(1).is_some_and(u8::is_ascii_digit)
}

/// OpenAI models that take `reasoning_effort` without a declared dialect.
pub fn takes_reasoning_effort(model: &str) -> bool {
    is_o_series(model)
        || model
            .to_lowercase()
            .strip_prefix("gpt-")
            .and_then(|rest| rest.chars().next())
            .is_some_and(|c| c.is_ascii_digit() && c >= '5')
}

/// Root schemas become objects; `format: uri` is dropped (strict gateways
/// reject it).
pub fn clean_schema(schema: Value) -> Value {
    clean_schema_inner(schema, true)
}

fn clean_schema_inner(mut schema: Value, root: bool) -> Value {
    if let Some(object) = schema.as_object_mut() {
        let missing_type = root && !object.contains_key("type");
        if missing_type {
            object.insert("type".into(), json!("object"));
            object.entry("properties").or_insert_with(|| json!({}));
        }
        if object.get("format").and_then(Value::as_str) == Some("uri") {
            object.remove("format");
        }
        if let Some(properties) = object.get_mut("properties").and_then(Value::as_object_mut) {
            for value in properties.values_mut() {
                *value = clean_schema_inner(value.take(), false);
            }
        }
        if let Some(items) = object.get_mut("items") {
            *items = clean_schema_inner(items.take(), false);
        }
    }
    schema
}

// ---------------------------------------------------------------- request

fn decode_content(content: &Value) -> Vec<Part> {
    match content {
        Value::String(text) => vec![Part::text(text.clone())],
        Value::Array(parts) => parts
            .iter()
            .filter_map(|part| match part.get("type").and_then(Value::as_str) {
                Some("text") => Some(Part::text(
                    part.get("text").and_then(Value::as_str).unwrap_or_default(),
                )),
                Some("refusal") => Some(Part::Refusal(
                    part.get("refusal")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_string(),
                )),
                Some("image_url" | "file") => common::part_from_chat_media(part),
                _ => Some(Part::Native {
                    format: WireFormat::OpenAiChat,
                    value: part.clone(),
                }),
            })
            .collect(),
        _ => Vec::new(),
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
            .get("max_completion_tokens")
            .or_else(|| body.get("max_tokens"))
            .and_then(Value::as_u64)
            .filter(|value| *value > 0),
        temperature: body.get("temperature").and_then(Value::as_f64),
        top_p: body.get("top_p").and_then(Value::as_f64),
        parallel_tool_calls: body.get("parallel_tool_calls").and_then(Value::as_bool),
        user: body.get("user").and_then(Value::as_str).map(str::to_string),
        reasoning: reasoning::from_effort(
            body.get("reasoning_effort").and_then(Value::as_str),
            false,
        ),
        ..Request::default()
    };
    match body.get("stop") {
        Some(Value::String(stop)) => request.stop = vec![stop.clone()],
        Some(Value::Array(stops)) => {
            request.stop = stops
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        }
        _ => {}
    }
    if let Some(format) = body.get("response_format") {
        request.response_format = match format.get("type").and_then(Value::as_str) {
            Some("json_schema") => {
                let schema = format.get("json_schema").cloned().unwrap_or_default();
                let mut out = json!({"type": "json_schema"});
                for key in ["name", "schema", "strict", "description"] {
                    if let Some(value) = schema.get(key) {
                        out[key] = value.clone();
                    }
                }
                Some(out)
            }
            Some(_) => Some(format.clone()),
            None => None,
        };
    }
    for field in PASSTHROUGH_FIELDS {
        if let Some(value) = body.get(*field) {
            request.ext.insert((*field).to_string(), value.clone());
        }
    }
    let messages = body
        .get("messages")
        .and_then(Value::as_array)
        .ok_or_else(|| invalid("Chat request has no messages array"))?;
    for message in messages {
        let role = message
            .get("role")
            .and_then(Value::as_str)
            .unwrap_or("user");
        let content = message.get("content").cloned().unwrap_or(Value::Null);
        match role {
            "system" | "developer" => request.items.push(Item::Message {
                role: if role == "system" {
                    Role::System
                } else {
                    Role::Developer
                },
                parts: decode_content(&content),
                ext: Ext::new(),
            }),
            "tool" => {
                let call_id = message
                    .get("tool_call_id")
                    .and_then(Value::as_str)
                    .ok_or_else(|| invalid("Chat tool message has no tool_call_id"))?
                    .to_string();
                let (parts, plain) = match &content {
                    Value::String(text) => (vec![Part::text(text.clone())], true),
                    other => (decode_content(other), false),
                };
                request.items.push(Item::Output {
                    call_id,
                    parts,
                    plain,
                    is_error: false,
                    kind: CallKind::Function,
                    name: None,
                    ext: Ext::new(),
                });
            }
            "assistant" => {
                let reasoning_text = message
                    .get("reasoning_content")
                    .or_else(|| message.get("reasoning"))
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                if !reasoning_text.is_empty() {
                    request.items.push(Item::Reasoning {
                        id: None,
                        text: reasoning_text.to_string(),
                        opaque: None,
                    });
                }
                let parts = decode_content(&content);
                if !parts.is_empty() {
                    request.items.push(Item::Message {
                        role: Role::Assistant,
                        parts,
                        ext: Ext::new(),
                    });
                }
                for call in message
                    .get("tool_calls")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                {
                    let arguments = call
                        .pointer("/function/arguments")
                        .and_then(Value::as_str)
                        .unwrap_or_default();
                    request.items.push(Item::Call {
                        call_id: call
                            .get("id")
                            .and_then(Value::as_str)
                            .unwrap_or_default()
                            .to_string(),
                        id: None,
                        name: call
                            .pointer("/function/name")
                            .and_then(Value::as_str)
                            .unwrap_or_default()
                            .to_string(),
                        namespace: None,
                        arguments: common::normalize_args(arguments),
                        kind: CallKind::Function,
                        signature: None,
                        ext: Ext::new(),
                    });
                }
            }
            _ => request.items.push(Item::Message {
                role: Role::User,
                parts: decode_content(&content),
                ext: Ext::new(),
            }),
        }
    }
    for tool in body
        .get("tools")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        if tool.get("type").and_then(Value::as_str) == Some("function") {
            let function = tool.get("function").cloned().unwrap_or_default();
            request.tools.push(Tool {
                name: function
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
                description: function
                    .get("description")
                    .and_then(Value::as_str)
                    .map(str::to_string),
                parameters: function.get("parameters").cloned(),
                strict: function.get("strict").and_then(Value::as_bool),
                kind: ToolKind::Function,
                ext: Ext::new(),
            });
        } else {
            request.tools.push(Tool {
                name: tool
                    .get("type")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
                description: None,
                parameters: None,
                strict: None,
                kind: ToolKind::Native {
                    format: WireFormat::OpenAiChat,
                    value: tool.clone(),
                },
                ext: Ext::new(),
            });
        }
    }
    request.tool_choice = match body.get("tool_choice") {
        Some(Value::String(choice)) => match choice.as_str() {
            "none" => Some(ToolChoice::None),
            "required" => Some(ToolChoice::Required),
            _ => Some(ToolChoice::Auto),
        },
        Some(Value::Object(_)) => body
            .pointer("/tool_choice/function/name")
            .and_then(Value::as_str)
            .map(|name| ToolChoice::Named {
                name: name.to_string(),
                namespace: None,
                kind: CallKind::Function,
            }),
        _ => None,
    };
    Ok(request)
}

fn media_part(part: &Part) -> Option<Value> {
    match part {
        Part::Image { source, detail, .. } => {
            let mut image = json!({"url": source.as_url()});
            if let Some(detail) = detail {
                image["detail"] = json!(detail);
            }
            Some(json!({"type": "image_url", "image_url": image}))
        }
        Part::File {
            source, filename, ..
        } => {
            let mut file = Map::new();
            match source {
                MediaSource::FileId(id) => {
                    file.insert("file_id".into(), json!(id));
                }
                other => {
                    file.insert("file_data".into(), json!(other.as_url()));
                }
            }
            if let Some(filename) = filename {
                file.insert("filename".into(), json!(filename));
            }
            Some(json!({"type": "file", "file": file}))
        }
        Part::Native {
            format: WireFormat::OpenAiChat,
            value,
        } => Some(value.clone()),
        _ => None,
    }
}

/// Chat message content: a string when all parts are text.
fn encode_content(parts: &[Part], separator: &str) -> Value {
    if parts.iter().all(|part| part.as_text().is_some()) {
        return json!(parts
            .iter()
            .filter_map(Part::as_text)
            .filter(|text| !text.is_empty())
            .collect::<Vec<_>>()
            .join(separator));
    }
    Value::Array(
        parts
            .iter()
            .filter_map(|part| match part.as_text() {
                Some("") => None,
                Some(text) => Some(json!({"type": "text", "text": text})),
                None => media_part(part),
            })
            .collect(),
    )
}

/// The text a tool message carries and the media that must move to a user
/// message (Chat tool messages are text-only, M3).
fn encode_output(item: &Item) -> (String, Vec<Value>) {
    let Item::Output { parts, ext, .. } = item else {
        return (String::new(), Vec::new());
    };
    // The source value, when the decoder kept it, decides the text byte for
    // byte as before (prompt-cache stability).
    if let Some(item_value) = ext.get("responses:item") {
        let mut transformed = item_value.clone();
        let mut media = Vec::new();
        let replacement = json!({"type": "text", "text": TOOL_RESULT_MEDIA_MOVED_MARKER});
        let replaced = transformed
            .get_mut("output")
            .map(|output| {
                tool_media::strip_and_clamp_media_from_tool_value(
                    output,
                    &mut media,
                    ToolMediaScope::AllSupported,
                    &replacement,
                    TOOL_RESULT_MEDIA_MOVED_MARKER,
                )
            })
            .unwrap_or(0);
        let text = if replaced > 0 {
            canonical_json_string(&transformed)
        } else {
            canonical_json_string(item_value)
        };
        return (text, media);
    }
    if let Some(raw) = ext.get("raw_output") {
        if let Some(plan) = tool_media::plan_chat_tool_output_media(raw.clone()) {
            return (plan.tool_content, plan.media_parts);
        }
        return match raw {
            Value::String(text) => (text.clone(), Vec::new()),
            Value::Null => (String::new(), Vec::new()),
            other => (canonical_json_string(other), Vec::new()),
        };
    }
    let text = common::joined_text(parts);
    let media: Vec<Value> = parts.iter().filter_map(media_part).collect();
    let text = if !media.is_empty() && text.is_empty() {
        TOOL_RESULT_MEDIA_MOVED_MARKER.to_string()
    } else {
        text
    };
    (text, media)
}

struct MessageBuilder<'a> {
    ex: &'a Exchange,
    messages: Vec<Value>,
    pending_media: Vec<Value>,
    /// Reasoning text waiting for the next assistant message.
    pending_reasoning: Vec<String>,
    replay_reasoning: bool,
}

impl MessageBuilder<'_> {
    fn flush_media(&mut self) {
        if !self.pending_media.is_empty() {
            self.messages
                .push(json!({"role": "user", "content": std::mem::take(&mut self.pending_media)}));
        }
    }

    /// The assistant message the next assistant-side item joins, if the last
    /// message is one.
    fn assistant(&mut self) -> &mut Map<String, Value> {
        let reuse = self.messages.last().is_some_and(|message| {
            message.get("role").and_then(Value::as_str) == Some("assistant")
        });
        if !reuse {
            self.flush_media();
            self.messages
                .push(json!({"role": "assistant", "content": null}));
        }
        self.messages
            .last_mut()
            .and_then(Value::as_object_mut)
            .expect("assistant")
    }

    fn attach_reasoning(&mut self) {
        if self.pending_reasoning.is_empty() || !self.replay_reasoning {
            self.pending_reasoning.clear();
            return;
        }
        let text = std::mem::take(&mut self.pending_reasoning).join("\n\n");
        let message = self.assistant();
        let merged = match message.get("reasoning_content").and_then(Value::as_str) {
            Some(existing) if !existing.is_empty() => format!("{existing}\n\n{text}"),
            _ => text,
        };
        message.insert("reasoning_content".into(), json!(merged));
    }

    fn push(&mut self, item: &Item) -> Result<(), ProxyError> {
        match item {
            Item::Message { role, parts, .. } if role.is_system() => {
                self.flush_media();
                let text = parts
                    .iter()
                    .filter_map(Part::as_text)
                    .filter(|text| !text.is_empty())
                    .collect::<Vec<_>>()
                    .join("\n");
                if !text.is_empty() {
                    self.messages
                        .push(json!({"role": "system", "content": text}));
                }
            }
            Item::Message {
                role: Role::Assistant,
                parts,
                ..
            } => {
                let content = encode_content(parts, "\n");
                let has_calls = self.messages.last().is_some_and(|message| {
                    message.get("role").and_then(Value::as_str) == Some("assistant")
                        && message.get("tool_calls").is_some()
                });
                if has_calls {
                    self.flush_media();
                    self.messages
                        .push(json!({"role": "assistant", "content": null}));
                }
                let message = self.assistant();
                match message.get("content") {
                    Some(Value::String(existing)) if !existing.is_empty() => {
                        let joined =
                            format!("{existing}\n{}", content.as_str().unwrap_or_default());
                        message.insert("content".into(), json!(joined));
                    }
                    _ => {
                        message.insert("content".into(), content);
                    }
                }
                self.attach_reasoning();
            }
            Item::Message { parts, .. } => {
                self.close_reasoning();
                self.flush_media();
                self.messages
                    .push(json!({"role": "user", "content": encode_content(parts, "\n")}));
            }
            Item::Reasoning { text, .. } => {
                if !text.trim().is_empty() {
                    let text = text.trim().to_string();
                    if !self.pending_reasoning.contains(&text) {
                        self.pending_reasoning.push(text);
                    }
                }
            }
            Item::Call {
                call_id,
                name,
                namespace,
                kind,
                arguments,
                ..
            } => {
                let flat = self.ex.tools.flat_for(name, namespace.as_deref(), kind);
                let arguments = match kind {
                    CallKind::Custom => canonical_json_string(
                        &json!({ super::tools::CUSTOM_INPUT_FIELD: arguments }),
                    ),
                    _ => common::canonical_args(&common::parse_args(arguments, call_id, name)?),
                };
                let call = json!({
                    "id": call_id,
                    "type": "function",
                    "function": {"name": flat, "arguments": arguments}
                });
                let message = self.assistant();
                match message.get_mut("tool_calls").and_then(Value::as_array_mut) {
                    Some(calls) => calls.push(call),
                    None => {
                        message.insert("tool_calls".into(), json!([call]));
                    }
                }
                if message.get("content").is_none_or(Value::is_null) {
                    message.insert("content".into(), json!(""));
                }
                self.attach_reasoning();
            }
            Item::Output { call_id, .. } => {
                self.close_reasoning();
                let (text, media) = encode_output(item);
                if !media.is_empty() {
                    self.pending_media.push(json!({
                        "type": "text",
                        "text": format!("[cc-switch-tui: media output of tool call {call_id}]")
                    }));
                    self.pending_media.extend(media);
                }
                self.messages
                    .push(json!({"role": "tool", "tool_call_id": call_id, "content": text}));
            }
        }
        Ok(())
    }

    /// Reasoning that no later assistant item claimed belongs to the last
    /// assistant message.
    fn close_reasoning(&mut self) {
        if self.pending_reasoning.is_empty() {
            return;
        }
        let has_assistant = self
            .messages
            .iter()
            .rev()
            .find(|message| message.get("role").and_then(Value::as_str) != Some("tool"))
            .is_some_and(|message| {
                message.get("role").and_then(Value::as_str) == Some("assistant")
            });
        if !has_assistant || !self.replay_reasoning {
            self.pending_reasoning.clear();
            return;
        }
        let text = std::mem::take(&mut self.pending_reasoning).join("\n\n");
        if let Some(message) = self
            .messages
            .iter_mut()
            .rev()
            .find(|message| message.get("role").and_then(Value::as_str) == Some("assistant"))
            .and_then(Value::as_object_mut)
        {
            let merged = match message.get("reasoning_content").and_then(Value::as_str) {
                Some(existing) if !existing.is_empty() => format!("{existing}\n\n{text}"),
                _ => text,
            };
            message.insert("reasoning_content".into(), json!(merged));
        }
    }

    fn finish(mut self) -> Vec<Value> {
        self.flush_media();
        self.close_reasoning();
        if self.replay_reasoning {
            for message in &mut self.messages {
                let tool_turn = message.get("role").and_then(Value::as_str) == Some("assistant")
                    && message
                        .get("tool_calls")
                        .and_then(Value::as_array)
                        .is_some_and(|calls| !calls.is_empty());
                let has = message
                    .get("reasoning_content")
                    .and_then(Value::as_str)
                    .is_some_and(|text| !text.trim().is_empty());
                if tool_turn && !has {
                    message["reasoning_content"] = json!(TOOL_CALL_REASONING_PLACEHOLDER);
                }
            }
        }
        self.messages
    }
}

pub fn encode_request(request: &Request, ex: &Exchange) -> Result<Value, ProxyError> {
    let caps = &ex.route.caps;
    let mut builder = MessageBuilder {
        ex,
        messages: Vec::new(),
        pending_media: Vec::new(),
        pending_reasoning: Vec::new(),
        replay_reasoning: caps.replay_reasoning_content,
    };
    for item in &request.items {
        builder.push(item)?;
    }
    let mut messages = builder.finish();
    if caps.leading_system_only {
        let mut system = Vec::new();
        messages.retain(|message| {
            if message.get("role").and_then(Value::as_str) == Some("system") {
                if let Some(text) = message.get("content").and_then(Value::as_str) {
                    if !text.trim().is_empty() {
                        system.push(text.to_string());
                    }
                }
                return false;
            }
            true
        });
        if !system.is_empty() {
            messages.insert(0, json!({"role": "system", "content": system.join("\n\n")}));
        }
    }
    let mut result = json!({"model": request.model, "messages": messages});
    if let Some(max) = ex.route.max_tokens_override.or(request.max_output_tokens) {
        if is_o_series(&request.model) {
            result["max_completion_tokens"] = json!(max);
        } else {
            result["max_tokens"] = json!(max);
        }
    }
    if let Some(temperature) = request.temperature {
        result["temperature"] = json!(temperature);
    }
    if let Some(top_p) = request.top_p {
        result["top_p"] = json!(top_p);
    }
    if !request.stop.is_empty() {
        result["stop"] = json!(request.stop);
    }
    result["stream"] = json!(request.stream);
    if caps.reasoning.effort == EffortParam::None
        && caps.reasoning.thinking == crate::domain::ThinkingParam::None
        // A dialect with no reasoning control of its own (Standard, or a
        // vendor reached through its Chat API without one) passes effort
        // to the OpenAI models that take it.
        && !matches!(ex.route.dialect, Dialect::Copilot | Dialect::CodexOAuth)
        && takes_reasoning_effort(&request.model)
    {
        if let Some(effort) = request.reasoning.as_ref().and_then(|r| {
            r.effort.clone().or_else(|| {
                r.budget_tokens
                    .map(|b| reasoning::effort_from_budget(Some(b)).to_string())
            })
        }) {
            result["reasoning_effort"] = json!(effort);
        }
    } else {
        reasoning::apply_chat(
            &mut result,
            request,
            caps,
            ex.route.effort_levels.as_deref(),
        );
    }
    let tools: Vec<Value> = ex
        .tools
        .flat
        .iter()
        .map(|tool| {
            let mut function =
                json!({"name": tool.name, "parameters": clean_schema(tool.parameters.clone())});
            if let Some(description) = &tool.description {
                function["description"] = json!(description);
            }
            if let Some(strict) = tool.strict {
                function["strict"] = json!(strict);
            }
            json!({"type": "function", "function": function})
        })
        .chain(request.tools.iter().filter_map(|tool| match &tool.kind {
            ToolKind::Native {
                format: WireFormat::OpenAiChat,
                value,
            } => Some(value.clone()),
            _ => None,
        }))
        .collect();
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
                } => json!({
                    "type": "function",
                    "function": {"name": ex.tools.flat_for(name, namespace.as_deref(), kind)}
                }),
            };
        }
        if let Some(parallel) = request.parallel_tool_calls {
            result["parallel_tool_calls"] = json!(parallel);
        }
    }
    if let Some(format) = &request.response_format {
        result["response_format"] = match format.get("type").and_then(Value::as_str) {
            Some("json_schema") => {
                let mut schema = Map::new();
                for key in ["name", "schema", "strict", "description"] {
                    if let Some(value) = format.get(key) {
                        schema.insert(key.into(), value.clone());
                    }
                }
                json!({"type": "json_schema", "json_schema": schema})
            }
            _ => format.clone(),
        };
    }
    if let Some(key) = &ex.route.prompt_cache_key {
        result["prompt_cache_key"] = json!(key);
    }
    for field in PASSTHROUGH_FIELDS {
        if let Some(value) = request.ext.get(*field) {
            result[*field] = value.clone();
        }
    }
    if request.stream {
        match result.get_mut("stream_options") {
            Some(Value::Object(options)) => {
                options.insert("include_usage".into(), json!(true));
            }
            _ => result["stream_options"] = json!({"include_usage": true}),
        }
    }
    Ok(result)
}

// ---------------------------------------------------------------- reply

pub fn stop_from(reason: Option<&str>) -> Option<StopReason> {
    Some(match reason? {
        "length" => StopReason::MaxTokens,
        "tool_calls" | "function_call" => StopReason::ToolUse,
        "content_filter" => StopReason::ContentFilter,
        "stop" => StopReason::EndTurn,
        _ => StopReason::EndTurn,
    })
}

fn stop_to(stop: StopReason) -> &'static str {
    match stop {
        StopReason::ToolUse => "tool_calls",
        StopReason::MaxTokens | StopReason::ContextWindow => "length",
        StopReason::ContentFilter | StopReason::Refusal => "content_filter",
        _ => "stop",
    }
}

pub fn usage_from(usage: &Value) -> Usage {
    let number = |pointer: &str| usage.pointer(pointer).and_then(Value::as_u64);
    let cache_read = number("/cache_read_input_tokens")
        .or_else(|| number("/prompt_tokens_details/cached_tokens"))
        .or_else(|| number("/prompt_cache_hit_tokens"))
        .unwrap_or(0);
    let cache_write = number("/cache_creation_input_tokens")
        .or_else(|| number("/prompt_tokens_details/cache_write_tokens"))
        .unwrap_or(0);
    Usage {
        input: number("/prompt_tokens")
            .or_else(|| number("/input_tokens"))
            .unwrap_or(0),
        output: number("/completion_tokens")
            .or_else(|| number("/output_tokens"))
            .unwrap_or(0),
        cache_read,
        cache_write,
        reasoning: number("/completion_tokens_details/reasoning_tokens").unwrap_or(0),
    }
}

pub fn usage_to(usage: &Usage) -> Value {
    let mut value = json!({
        "prompt_tokens": usage.input,
        "completion_tokens": usage.output,
        "total_tokens": usage.input + usage.output,
        "prompt_tokens_details": {"cached_tokens": usage.cache_read},
    });
    if usage.cache_write > 0 {
        value["cache_creation_input_tokens"] = json!(usage.cache_write);
    }
    if usage.reasoning > 0 {
        value["completion_tokens_details"] = json!({"reasoning_tokens": usage.reasoning});
    }
    value
}

/// A 2xx body that carries an error instead of a completion.
pub fn body_error(body: &Value) -> Option<IrError> {
    let has_error = body.get("error").is_some_and(|error| !error.is_null())
        || matches!(body.pointer("/base_resp/status_code").and_then(Value::as_i64), Some(code) if code != 0);
    if !has_error {
        return None;
    }
    let mut error = super::common_error(422, body)?;
    if error.status < 400 {
        error.status = 422;
    }
    Some(error)
}

/// Reasoning text from any of the fields Chat vendors use, in priority
/// order: `reasoning_content`, `reasoning` (string or object),
/// `reasoning_text` (GitHub Copilot), `reasoning_details`.
pub fn reasoning_text(value: &Value) -> String {
    for key in ["reasoning_content", "reasoning"] {
        if let Some(text) = value
            .get(key)
            .and_then(Value::as_str)
            .filter(|t| !t.is_empty())
        {
            return text.to_string();
        }
    }
    if let Some(reasoning) = value.get("reasoning") {
        for key in ["content", "text", "summary"] {
            if let Some(text) = reasoning
                .get(key)
                .and_then(Value::as_str)
                .filter(|t| !t.is_empty())
            {
                return text.to_string();
            }
        }
    }
    if let Some(text) = value
        .get("reasoning_text")
        .and_then(Value::as_str)
        .filter(|t| !t.is_empty())
    {
        return text.to_string();
    }
    value
        .get("reasoning_details")
        .map(details_text)
        .unwrap_or_default()
}

fn details_text(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        Value::Array(parts) => parts
            .iter()
            .map(details_text)
            .filter(|text| !text.is_empty())
            .collect::<Vec<_>>()
            .join("\n\n"),
        Value::Object(_) => {
            for key in ["text", "content", "summary"] {
                if let Some(text) = value
                    .get(key)
                    .and_then(Value::as_str)
                    .filter(|t| !t.is_empty())
                {
                    return text.to_string();
                }
            }
            value.get("parts").map(details_text).unwrap_or_default()
        }
        _ => String::new(),
    }
}

/// Splits a leading `<think>…</think>` block off reply text.
pub fn split_think(text: &str) -> Option<(String, String)> {
    let rest = text.trim_start().strip_prefix("<think>")?;
    let (reasoning, answer) = rest.split_once("</think>")?;
    Some((
        reasoning.trim().to_string(),
        answer.trim_start().to_string(),
    ))
}

fn content_text(content: &Value) -> (String, Vec<Part>) {
    match content {
        Value::String(text) => (text.clone(), Vec::new()),
        Value::Array(parts) => {
            let mut text = String::new();
            let mut other = Vec::new();
            for part in parts {
                match part.get("type").and_then(Value::as_str) {
                    Some("text" | "output_text") => {
                        text.push_str(part.get("text").and_then(Value::as_str).unwrap_or_default())
                    }
                    Some("refusal") => other.push(Part::Refusal(
                        part.get("refusal")
                            .and_then(Value::as_str)
                            .unwrap_or_default()
                            .to_string(),
                    )),
                    _ => {}
                }
            }
            (text, other)
        }
        _ => (String::new(), Vec::new()),
    }
}

pub fn decode_reply(body: Value, ex: &Exchange) -> Result<Reply, ProxyError> {
    if let Some(error) = body_error(&body) {
        let mut reply = Reply::empty("", "");
        reply.status = Status::Failed(error);
        return Ok(reply);
    }
    let mut reply = Reply::empty(
        body.get("id").and_then(Value::as_str).unwrap_or_default(),
        body.get("model")
            .and_then(Value::as_str)
            .unwrap_or_default(),
    );
    reply.created = body.get("created").and_then(Value::as_u64);
    let Some(choices) = body.get("choices").and_then(Value::as_array) else {
        reply.status = Status::Failed(IrError::new(
            502,
            "api_error",
            "upstream reply has no choices",
        ));
        return Ok(reply);
    };
    let choice = choices.first().cloned().unwrap_or_default();
    if body
        .get("choices")
        .and_then(Value::as_array)
        .is_some_and(Vec::is_empty)
    {
        if let Some(usage) = body.get("usage") {
            reply.usage = usage_from(usage);
        }
        return Ok(reply);
    }
    let message = choice.get("message").cloned().unwrap_or_default();
    let mut thinking = reasoning_text(&message);
    let mut parts = Vec::new();
    match message.get("content") {
        // Separate text parts stay separate blocks.
        Some(Value::Array(content)) => {
            for part in content {
                match part.get("type").and_then(Value::as_str) {
                    Some("text" | "output_text") => {
                        let text = part.get("text").and_then(Value::as_str).unwrap_or_default();
                        if !text.is_empty() {
                            parts.push(Part::text(text));
                        }
                    }
                    Some("refusal") => parts.push(Part::Refusal(
                        part.get("refusal")
                            .and_then(Value::as_str)
                            .unwrap_or_default()
                            .to_string(),
                    )),
                    _ => {}
                }
            }
        }
        content => {
            let (mut text, _) = content_text(content.unwrap_or(&Value::Null));
            if let Some((think, answer)) = split_think(&text) {
                if thinking.is_empty() {
                    thinking = think;
                }
                text = answer;
            }
            if !text.is_empty() {
                parts.push(Part::text(text));
            }
        }
    }
    if !thinking.is_empty() {
        reply.items.insert(
            0,
            Item::Reasoning {
                id: None,
                text: thinking,
                opaque: None,
            },
        );
    }
    if let Some(refusal) = message
        .get("refusal")
        .and_then(Value::as_str)
        .filter(|text| !text.is_empty())
    {
        parts.push(Part::Refusal(refusal.to_string()));
    }
    if !parts.is_empty() {
        reply.items.push(Item::Message {
            role: Role::Assistant,
            parts,
            ext: Ext::new(),
        });
    }
    let mut calls: Vec<Value> = message
        .get("tool_calls")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    if let Some(function_call) = message.get("function_call") {
        let id = function_call
            .get("id")
            .and_then(Value::as_str)
            .filter(|id| !id.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| format!("call_{}", uuid::Uuid::new_v4().simple()));
        calls.push(json!({"id": id, "function": function_call}));
    }
    for call in calls {
        let flat = call
            .pointer("/function/name")
            .and_then(Value::as_str)
            .unwrap_or_default();
        if flat.trim().is_empty() {
            continue;
        }
        let raw = call
            .pointer("/function/arguments")
            .and_then(Value::as_str)
            .unwrap_or_default();
        let (name, namespace, kind, arguments) =
            restore_call(&ex.tools, flat, &common::normalize_args(raw));
        reply.items.push(Item::Call {
            call_id: call
                .get("id")
                .and_then(Value::as_str)
                .filter(|id| !id.is_empty())
                .map(str::to_string)
                .unwrap_or_else(|| format!("call_{}", uuid::Uuid::new_v4().simple())),
            id: None,
            name,
            namespace,
            arguments,
            kind,
            signature: None,
            ext: Ext::new(),
        });
    }
    let stop = stop_from(choice.get("finish_reason").and_then(Value::as_str))
        .unwrap_or(StopReason::EndTurn);
    reply.stop = if reply.has_calls() && stop == StopReason::EndTurn {
        StopReason::ToolUse
    } else {
        stop
    };
    if reply.stop.incomplete_reason().is_some() {
        reply.status = Status::Incomplete;
    }
    if let Some(usage) = body.get("usage") {
        reply.usage = usage_from(usage);
    }
    Ok(reply)
}

pub fn encode_reply(reply: &Reply, ex: &Exchange) -> Result<Value, ProxyError> {
    let mut content = String::new();
    let mut reasoning_text = String::new();
    let mut calls = Vec::new();
    for item in &reply.items {
        match item {
            Item::Message { parts, .. } => content.push_str(&common::joined_text(parts)),
            Item::Reasoning { text, .. } => reasoning_text.push_str(text),
            Item::Call {
                call_id,
                name,
                namespace,
                kind,
                arguments,
                ..
            } => calls.push(json!({
                "id": call_id,
                "type": "function",
                "function": {"name": ex.tools.flat_for(name, namespace.as_deref(), kind), "arguments": arguments}
            })),
            Item::Output { .. } => {}
        }
    }
    let mut message = json!({"role": "assistant", "content": if content.is_empty() && !calls.is_empty() { Value::Null } else { json!(content) }});
    if !reasoning_text.is_empty() {
        message["reasoning_content"] = json!(reasoning_text);
    }
    if !calls.is_empty() {
        message["tool_calls"] = Value::Array(calls);
    }
    let stop = if reply.has_calls() && reply.stop == StopReason::EndTurn {
        StopReason::ToolUse
    } else {
        reply.stop
    };
    Ok(json!({
        "id": if reply.id.is_empty() { format!("chatcmpl-{}", uuid::Uuid::new_v4().simple()) } else { reply.id.clone() },
        "object": "chat.completion",
        "created": reply.created.unwrap_or_else(now),
        "model": if reply.model.is_empty() { ex.client_model.clone() } else { reply.model.clone() },
        "choices": [{"index": 0, "message": message, "finish_reason": stop_to(stop)}],
        "usage": usage_to(&reply.usage),
    }))
}

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0)
}

// ---------------------------------------------------------------- stream

struct CallSlot {
    index: usize,
    call_id: String,
    flat: String,
    args: String,
    started: bool,
}

pub struct StreamDecoder {
    tools: super::tools::ToolRegistry,
    started: bool,
    next: usize,
    text: Option<(usize, String)>,
    reasoning: Option<(usize, String)>,
    calls: BTreeMap<u64, CallSlot>,
    stop: Option<StopReason>,
    usage: Usage,
    finished: bool,
    produced: bool,
    id: String,
    model: String,
}

impl StreamDecoder {
    pub fn new(ex: &Exchange) -> Self {
        Self {
            tools: ex.tools.clone(),
            started: false,
            next: 0,
            text: None,
            reasoning: None,
            calls: BTreeMap::new(),
            stop: None,
            usage: Usage::default(),
            finished: false,
            produced: false,
            id: String::new(),
            model: String::new(),
        }
    }

    fn start(&mut self, out: &mut Vec<Event>) {
        if !self.started {
            self.started = true;
            out.push(Event::Start {
                id: self.id.clone(),
                model: self.model.clone(),
                usage: Usage::default(),
            });
        }
    }

    fn close_reasoning(&mut self, out: &mut Vec<Event>) {
        if let Some((index, text)) = self.reasoning.take() {
            out.push(Event::ItemDone {
                index,
                item: Item::Reasoning {
                    id: None,
                    text,
                    opaque: None,
                },
            });
        }
    }

    fn close_text(&mut self, out: &mut Vec<Event>) {
        if let Some((index, text)) = self.text.take() {
            out.push(Event::ItemDone {
                index,
                item: Item::Message {
                    role: Role::Assistant,
                    parts: vec![Part::text(text)],
                    ext: Ext::new(),
                },
            });
        }
    }

    fn close_calls(&mut self, out: &mut Vec<Event>) {
        for (_, slot) in std::mem::take(&mut self.calls) {
            if !slot.started {
                continue;
            }
            let (name, namespace, kind, arguments) =
                restore_call(&self.tools, &slot.flat, &common::normalize_args(&slot.args));
            out.push(Event::ItemDone {
                index: slot.index,
                item: Item::Call {
                    call_id: slot.call_id,
                    id: None,
                    name,
                    namespace,
                    arguments,
                    kind,
                    signature: None,
                    ext: Ext::new(),
                },
            });
        }
    }

    fn close_all(&mut self, out: &mut Vec<Event>) {
        self.close_reasoning(out);
        self.close_text(out);
        self.close_calls(out);
    }

    fn finish_with(&mut self, out: &mut Vec<Event>, status: Status) {
        if self.finished {
            return;
        }
        self.start(out);
        self.close_all(out);
        self.finished = true;
        let stop = self.stop.unwrap_or(StopReason::EndTurn);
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
        if sse.is_done() {
            let status = match self.stop {
                Some(stop) if stop.incomplete_reason().is_some() => Status::Incomplete,
                Some(_) => Status::Completed,
                None if self.produced => Status::Completed,
                None => Status::Failed(IrError::new(
                    502,
                    "api_error",
                    "upstream stream ended before any output",
                )),
            };
            self.finish_with(out, status);
            return;
        }
        let Some(chunk) = sse.json() else {
            return;
        };
        if let Some(error) = body_error(&chunk) {
            self.finish_with(out, Status::Failed(error));
            return;
        }
        if self.id.is_empty() {
            self.id = chunk
                .get("id")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string();
            self.model = chunk
                .get("model")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string();
        }
        self.start(out);
        if let Some(usage) = chunk.get("usage").filter(|usage| usage.is_object()) {
            self.usage = usage_from(usage);
        }
        let Some(choice) = chunk
            .get("choices")
            .and_then(Value::as_array)
            .and_then(|c| c.first())
        else {
            return;
        };
        let delta = choice.get("delta").cloned().unwrap_or_default();
        let thinking = reasoning_text(&delta);
        if !thinking.is_empty() {
            self.produced = true;
            if self.reasoning.is_none() {
                self.close_text(out);
                let index = self.next;
                self.next += 1;
                out.push(Event::ItemStart {
                    index,
                    head: Head::Reasoning { id: None },
                });
                self.reasoning = Some((index, String::new()));
            }
            if let Some((index, text)) = self.reasoning.as_mut() {
                text.push_str(&thinking);
                out.push(Event::ReasoningDelta {
                    index: *index,
                    text: thinking,
                });
            }
        }
        let (text, _) = content_text(delta.get("content").unwrap_or(&Value::Null));
        if !text.is_empty() {
            self.produced = true;
            self.close_reasoning(out);
            if self.text.is_none() {
                let index = self.next;
                self.next += 1;
                out.push(Event::ItemStart {
                    index,
                    head: Head::Message {
                        role: Role::Assistant,
                    },
                });
                self.text = Some((index, String::new()));
            }
            if let Some((index, buffer)) = self.text.as_mut() {
                buffer.push_str(&text);
                out.push(Event::TextDelta {
                    index: *index,
                    text,
                });
            }
        }
        for call in delta
            .get("tool_calls")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            self.produced = true;
            let position = call
                .get("index")
                .and_then(Value::as_u64)
                .unwrap_or(self.calls.len() as u64);
            if !self.calls.contains_key(&position) {
                self.close_reasoning(out);
                self.close_text(out);
                let index = self.next;
                self.next += 1;
                self.calls.insert(
                    position,
                    CallSlot {
                        index,
                        call_id: String::new(),
                        flat: String::new(),
                        args: String::new(),
                        started: false,
                    },
                );
            }
            let slot = self.calls.get_mut(&position).expect("slot");
            if let Some(id) = call
                .get("id")
                .and_then(Value::as_str)
                .filter(|id| !id.is_empty())
            {
                slot.call_id = id.to_string();
            }
            if let Some(name) = call
                .pointer("/function/name")
                .and_then(Value::as_str)
                .filter(|n| !n.is_empty())
            {
                slot.flat.push_str(name);
            }
            if !slot.started && !slot.flat.is_empty() {
                slot.started = true;
                if slot.call_id.is_empty() {
                    slot.call_id = format!("call_{}", uuid::Uuid::new_v4().simple());
                }
                let (name, namespace, kind, _) = restore_call(&self.tools, &slot.flat, "");
                out.push(Event::ItemStart {
                    index: slot.index,
                    head: Head::Call {
                        call_id: slot.call_id.clone(),
                        id: None,
                        name,
                        namespace,
                        kind,
                    },
                });
            }
            if let Some(args) = call.pointer("/function/arguments").and_then(Value::as_str) {
                slot.args.push_str(args);
                let restored_kind = self
                    .tools
                    .restore(&slot.flat)
                    .map(|identity| identity.kind.clone());
                if slot.started
                    && !args.is_empty()
                    && matches!(restored_kind, None | Some(CallKind::Function))
                {
                    out.push(Event::ArgsDelta {
                        index: slot.index,
                        delta: args.to_string(),
                    });
                }
            }
        }
        if let Some(reason) = choice.get("finish_reason").and_then(Value::as_str) {
            let mut stop = stop_from(Some(reason)).unwrap_or(StopReason::EndTurn);
            if stop == StopReason::EndTurn && self.calls.values().any(|slot| slot.started) {
                stop = StopReason::ToolUse;
            }
            // A later, weaker finish never downgrades an earlier one (S1).
            self.stop = Some(match self.stop {
                Some(current) if current.rank() > stop.rank() => current,
                _ => stop,
            });
            self.close_all(out);
        }
    }

    fn finish(&mut self, out: &mut Vec<Event>) {
        let status = match self.stop {
            Some(stop) if stop.incomplete_reason().is_some() => Status::Incomplete,
            Some(_) => Status::Completed,
            None if self.produced => {
                self.stop = Some(StopReason::MaxTokens);
                Status::Incomplete
            }
            None => Status::Failed(IrError::new(
                502,
                "api_error",
                "upstream stream ended before any output",
            )),
        };
        self.finish_with(out, status);
    }

    fn finished(&self) -> bool {
        self.finished
    }
}

pub struct StreamEncoder {
    id: String,
    model: String,
    created: u64,
    started: bool,
    /// IR index → Chat tool-call position.
    calls: BTreeMap<usize, usize>,
    emitted_args: BTreeMap<usize, bool>,
    flat_names: BTreeMap<usize, String>,
    tools: super::tools::ToolRegistry,
    has_calls: bool,
    done: bool,
}

impl StreamEncoder {
    pub fn new(ex: &Exchange) -> Self {
        Self {
            id: format!("chatcmpl-{}", uuid::Uuid::new_v4().simple()),
            model: ex.client_model.clone(),
            created: now(),
            started: false,
            calls: BTreeMap::new(),
            emitted_args: BTreeMap::new(),
            flat_names: BTreeMap::new(),
            tools: ex.tools.clone(),
            has_calls: false,
            done: false,
        }
    }

    fn chunk(&self, delta: Value, finish: Option<&str>) -> Value {
        json!({
            "id": self.id,
            "object": "chat.completion.chunk",
            "created": self.created,
            "model": self.model,
            "choices": [{"index": 0, "delta": delta, "finish_reason": finish}],
        })
    }

    fn ensure_started(&mut self, out: &mut String) {
        if !self.started {
            self.started = true;
            out.push_str(&sse_data(
                &self.chunk(json!({"role": "assistant", "content": ""}), None),
            ));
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
                if !id.is_empty() {
                    self.id = id.clone();
                }
                if !model.is_empty() {
                    self.model = model.clone();
                }
                self.ensure_started(out);
            }
            Event::ItemStart {
                index,
                head:
                    Head::Call {
                        call_id,
                        name,
                        namespace,
                        kind,
                        ..
                    },
            } => {
                self.ensure_started(out);
                self.has_calls = true;
                let position = self.calls.len();
                self.calls.insert(*index, position);
                let flat = self.tools.flat_for(name, namespace.as_deref(), kind);
                self.flat_names.insert(*index, flat.clone());
                out.push_str(&sse_data(&self.chunk(
                    json!({"tool_calls": [{"index": position, "id": call_id, "type": "function", "function": {"name": flat, "arguments": ""}}]}),
                    None,
                )));
            }
            Event::ItemStart { .. } => self.ensure_started(out),
            Event::TextDelta { text, .. } => {
                self.ensure_started(out);
                out.push_str(&sse_data(&self.chunk(json!({"content": text}), None)));
            }
            Event::ReasoningDelta { text, .. } => {
                self.ensure_started(out);
                out.push_str(&sse_data(
                    &self.chunk(json!({"reasoning_content": text}), None),
                ));
            }
            Event::ArgsDelta { index, delta } => {
                if let Some(position) = self.calls.get(index).copied() {
                    self.emitted_args.insert(*index, true);
                    out.push_str(&sse_data(&self.chunk(
                        json!({"tool_calls": [{"index": position, "function": {"arguments": delta}}]}),
                        None,
                    )));
                }
            }
            Event::ItemDone {
                index,
                item: Item::Call {
                    arguments, kind, ..
                },
            } => {
                let Some(position) = self.calls.get(index).copied() else {
                    return;
                };
                if !self.emitted_args.get(index).copied().unwrap_or(false) {
                    let arguments = match kind {
                        CallKind::Custom => canonical_json_string(
                            &json!({ super::tools::CUSTOM_INPUT_FIELD: arguments }),
                        ),
                        _ => arguments.clone(),
                    };
                    out.push_str(&sse_data(&self.chunk(
                        json!({"tool_calls": [{"index": position, "function": {"arguments": arguments}}]}),
                        None,
                    )));
                }
            }
            Event::ItemDone { .. } => {}
            Event::Finish {
                stop,
                status,
                usage,
                ..
            } => {
                self.ensure_started(out);
                self.done = true;
                if let Status::Failed(error) = status {
                    out.push_str(&sse_data(&super::encode_error(
                        WireFormat::OpenAiChat,
                        error,
                    )));
                    out.push_str("data: [DONE]\n\n");
                    return;
                }
                let stop = if self.has_calls && *stop == StopReason::EndTurn {
                    StopReason::ToolUse
                } else {
                    *stop
                };
                out.push_str(&sse_data(&self.chunk(json!({}), Some(stop_to(stop)))));
                let mut usage_chunk = self.chunk(json!({}), None);
                usage_chunk["choices"] = json!([]);
                usage_chunk["usage"] = usage_to(usage);
                out.push_str(&sse_data(&usage_chunk));
                out.push_str("data: [DONE]\n\n");
                let _ = &self.flat_names;
            }
        }
    }
}
