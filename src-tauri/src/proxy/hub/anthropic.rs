//! Anthropic Messages codec.

use serde_json::{json, Map, Value};

use super::common::{self, invalid};
use super::envelope;
use super::events::{sse_named, Event, Head, Sse};
use super::ir::*;
use super::reasoning;
use super::stream::{Decoder, Encoder};
use super::{Exchange, Route};
use crate::domain::WireFormat;
use crate::proxy::error::ProxyError;

const BILLING_HEADER_PREFIX: &str = "x-anthropic-billing-header:";
const LEADING_USER_TEXT: &str = "(continuing the conversation)";

/// Removes Claude Code's leading billing-header line (D1).
pub fn strip_billing_header(text: &str) -> &str {
    if !text.starts_with(BILLING_HEADER_PREFIX) {
        return text;
    }
    match text.find(['\n', '\r']) {
        Some(end) => {
            let rest = &text[end..];
            rest.strip_prefix("\r\n")
                .or_else(|| rest.strip_prefix('\n'))
                .or_else(|| rest.strip_prefix('\r'))
                .unwrap_or(rest)
        }
        None => "",
    }
}

fn cache_of(block: &Value) -> Option<Value> {
    block.get("cache_control").cloned()
}

fn decode_source(source: &Value) -> Option<MediaSource> {
    match source.get("type").and_then(Value::as_str) {
        Some("base64") => Some(MediaSource::Data {
            mime: source
                .get("media_type")
                .and_then(Value::as_str)
                .unwrap_or("application/octet-stream")
                .to_string(),
            data: source.get("data").and_then(Value::as_str)?.to_string(),
        }),
        Some("url") => {
            let url = source
                .get("url")
                .and_then(Value::as_str)
                .unwrap_or_default();
            if url.is_empty() {
                // An empty optional URL falls back to inline data (M1).
                return source
                    .get("data")
                    .and_then(Value::as_str)
                    .map(|data| MediaSource::Data {
                        mime: source
                            .get("media_type")
                            .and_then(Value::as_str)
                            .unwrap_or("application/octet-stream")
                            .to_string(),
                        data: data.to_string(),
                    });
            }
            Some(MediaSource::Url(url.to_string()))
        }
        Some("file") => source
            .get("file_id")
            .and_then(Value::as_str)
            .map(|id| MediaSource::FileId(id.to_string())),
        Some("text") => Some(MediaSource::Data {
            mime: source
                .get("media_type")
                .and_then(Value::as_str)
                .unwrap_or("text/plain")
                .to_string(),
            data: base64::Engine::encode(
                &base64::engine::general_purpose::STANDARD,
                source
                    .get("data")
                    .and_then(Value::as_str)
                    .unwrap_or_default(),
            ),
        }),
        _ => None,
    }
}

pub fn decode_part_public(block: &Value) -> Option<Part> {
    decode_part(block)
}

fn decode_part(block: &Value) -> Option<Part> {
    match block.get("type").and_then(Value::as_str)? {
        "text" => Some(Part::Text {
            text: block
                .get("text")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string(),
            cache: cache_of(block),
        }),
        "image" => Some(Part::Image {
            source: decode_source(block.get("source")?)?,
            detail: None,
            cache: cache_of(block),
        }),
        "document" => Some(Part::File {
            source: decode_source(block.get("source")?)?,
            filename: block
                .get("title")
                .and_then(Value::as_str)
                .map(str::to_string),
            cache: cache_of(block),
        }),
        _ => Some(Part::Native {
            format: WireFormat::Anthropic,
            value: block.clone(),
        }),
    }
}

fn decode_content(content: Option<&Value>) -> Vec<Value> {
    match content {
        Some(Value::String(text)) => vec![json!({"type": "text", "text": text})],
        Some(Value::Array(blocks)) => blocks.clone(),
        _ => Vec::new(),
    }
}

fn decode_tool_result(block: &Value) -> Item {
    let call_id = block
        .get("tool_use_id")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let (parts, plain) = match block.get("content") {
        Some(Value::String(text)) => common::tool_output_parts(&json!(text)),
        Some(Value::Array(blocks)) => {
            let mut parts = Vec::new();
            for inner in blocks {
                match inner.get("type").and_then(Value::as_str) {
                    Some("text") => {
                        let text = inner
                            .get("text")
                            .and_then(Value::as_str)
                            .unwrap_or_default();
                        let (mut decoded, _) = common::tool_output_parts(&json!(text));
                        parts.append(&mut decoded);
                    }
                    _ => {
                        if let Some(part) = decode_part(inner) {
                            parts.push(part);
                        }
                    }
                }
            }
            (parts, false)
        }
        None | Some(Value::Null) => (vec![Part::text("")], true),
        Some(other) => common::tool_output_parts(other),
    };
    let mut ext = Ext::new();
    ext.insert("anthropic:tool_result".into(), block.clone());
    ext.insert(
        "raw_output".into(),
        block.get("content").cloned().unwrap_or(Value::Null),
    );
    Item::Output {
        call_id,
        parts,
        plain,
        is_error: block
            .get("is_error")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        kind: CallKind::Function,
        name: None,
        ext,
    }
}

fn decode_assistant_block(block: &Value, items: &mut Vec<Item>) {
    match block.get("type").and_then(Value::as_str) {
        Some("text") => push_part(items, Role::Assistant, decode_part(block)),
        Some("thinking") => {
            let text = block
                .get("thinking")
                .and_then(Value::as_str)
                .unwrap_or_default();
            let opaque = block
                .get("signature")
                .and_then(Value::as_str)
                .and_then(|signature| envelope::from_anthropic(signature, false));
            items.push(Item::Reasoning {
                id: None,
                text: text.to_string(),
                opaque,
            });
        }
        Some("redacted_thinking") => {
            let opaque = block
                .get("data")
                .and_then(Value::as_str)
                .and_then(|data| envelope::from_anthropic(data, true));
            if opaque.is_some() {
                items.push(Item::Reasoning {
                    id: None,
                    text: String::new(),
                    opaque,
                });
            }
        }
        Some("tool_use") => {
            let input = block.get("input").cloned().unwrap_or_else(|| json!({}));
            items.push(Item::Call {
                call_id: block
                    .get("id")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
                id: None,
                name: block
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
                namespace: None,
                arguments: common::canonical_args(&input),
                kind: CallKind::Function,
                signature: None,
                ext: Ext::new(),
            });
        }
        _ => push_part(items, Role::Assistant, decode_part(block)),
    }
}

/// Appends a part to the trailing message of `role`, or starts one.
fn push_part(items: &mut Vec<Item>, role: Role, part: Option<Part>) {
    let Some(part) = part else {
        return;
    };
    if let Some(Item::Message {
        role: last, parts, ..
    }) = items.last_mut()
    {
        if *last == role {
            parts.push(part);
            return;
        }
    }
    items.push(Item::Message {
        role,
        parts: vec![part],
        ext: Ext::new(),
    });
}

fn decode_tool(tool: &Value) -> Tool {
    let name = tool
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let mut ext = Ext::new();
    if let Some(cache) = cache_of(tool) {
        ext.insert("anthropic:cache_control".into(), cache);
    }
    let is_client_tool = matches!(
        tool.get("type").and_then(Value::as_str),
        None | Some("custom")
    ) && (tool.get("input_schema").is_some() || tool.get("type").is_none());
    if !is_client_tool {
        return Tool {
            name,
            description: None,
            parameters: None,
            strict: None,
            kind: ToolKind::Native {
                format: WireFormat::Anthropic,
                value: tool.clone(),
            },
            ext,
        };
    }
    Tool {
        name,
        description: tool
            .get("description")
            .and_then(Value::as_str)
            .map(str::to_string),
        parameters: tool.get("input_schema").cloned(),
        strict: tool.get("strict").and_then(Value::as_bool),
        kind: ToolKind::Function,
        ext,
    }
}

pub fn decode_request(body: Value, route: &Route) -> Result<Request, ProxyError> {
    let mut request = Request {
        model: body
            .get("model")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string(),
        stream: body.get("stream").and_then(Value::as_bool).unwrap_or(false),
        max_output_tokens: body.get("max_tokens").and_then(Value::as_u64),
        temperature: body.get("temperature").and_then(Value::as_f64),
        top_p: body.get("top_p").and_then(Value::as_f64),
        reasoning: reasoning::from_anthropic(&body),
        metadata: body.get("metadata").cloned(),
        ..Request::default()
    };
    if let Some(stops) = body.get("stop_sequences").and_then(Value::as_array) {
        request.stop = stops
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_string)
            .collect();
    }
    let claude_code = route.claude_code();
    let mut system_parts = Vec::new();
    match body.get("system") {
        Some(Value::String(text)) => {
            let text = if claude_code {
                strip_billing_header(text)
            } else {
                text
            };
            if !text.is_empty() {
                system_parts.push(Part::text(text));
            }
        }
        Some(Value::Array(blocks)) => {
            for block in blocks {
                let text = block
                    .get("text")
                    .and_then(Value::as_str)
                    .unwrap_or_default();
                let text = if claude_code {
                    strip_billing_header(text)
                } else {
                    text
                };
                if text.is_empty() {
                    continue;
                }
                system_parts.push(Part::Text {
                    text: text.to_string(),
                    cache: cache_of(block),
                });
            }
        }
        _ => {}
    }
    if !system_parts.is_empty() {
        request.items.push(Item::Message {
            role: Role::System,
            parts: system_parts,
            ext: Ext::new(),
        });
    }
    for message in body
        .get("messages")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let role = message
            .get("role")
            .and_then(Value::as_str)
            .unwrap_or("user");
        let blocks = decode_content(message.get("content"));
        match role {
            "assistant" => {
                let start = request.items.len();
                for block in &blocks {
                    decode_assistant_block(block, &mut request.items);
                }
                if request.items.len() == start {
                    request.items.push(Item::Message {
                        role: Role::Assistant,
                        parts: Vec::new(),
                        ext: Ext::new(),
                    });
                }
            }
            "system" => {
                let parts = blocks.iter().filter_map(decode_part).collect();
                request.items.push(Item::Message {
                    role: Role::System,
                    parts,
                    ext: Ext::new(),
                });
            }
            _ => {
                for block in &blocks {
                    if block.get("type").and_then(Value::as_str) == Some("tool_result") {
                        request.items.push(decode_tool_result(block));
                    } else {
                        push_part(&mut request.items, Role::User, decode_part(block));
                    }
                }
            }
        }
    }
    request.tools = body
        .get("tools")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .map(decode_tool)
        .collect();
    if let Some(choice) = body.get("tool_choice") {
        if choice
            .get("disable_parallel_tool_use")
            .and_then(Value::as_bool)
            == Some(true)
        {
            request.parallel_tool_calls = Some(false);
        }
        request.tool_choice = match choice.get("type").and_then(Value::as_str) {
            Some("auto") => Some(ToolChoice::Auto),
            Some("any") => Some(ToolChoice::Required),
            Some("none") => Some(ToolChoice::None),
            Some("tool") => {
                choice
                    .get("name")
                    .and_then(Value::as_str)
                    .map(|name| ToolChoice::Named {
                        name: name.to_string(),
                        namespace: None,
                        kind: CallKind::Function,
                    })
            }
            _ => None,
        };
    }
    Ok(request)
}

fn encode_source(source: &MediaSource) -> Value {
    match source {
        MediaSource::Data { mime, data } => {
            json!({"type": "base64", "media_type": mime, "data": data})
        }
        MediaSource::Url(url) => json!({"type": "url", "url": url}),
        MediaSource::FileId(id) => json!({"type": "file", "file_id": id}),
    }
}

fn with_cache(mut block: Value, cache: &Option<Value>) -> Value {
    if let Some(cache) = cache {
        block["cache_control"] = cache.clone();
    }
    block
}

fn encode_part(part: &Part) -> Option<Value> {
    match part {
        Part::Text { text, cache } => {
            Some(with_cache(json!({"type": "text", "text": text}), cache))
        }
        Part::Refusal(text) => Some(json!({"type": "text", "text": text})),
        Part::Image { source, cache, .. } => Some(with_cache(
            json!({"type": "image", "source": encode_source(source)}),
            cache,
        )),
        Part::File {
            source,
            filename,
            cache,
        } => {
            let mut block = json!({"type": "document", "source": encode_source(source)});
            if let Some(filename) = filename {
                block["title"] = json!(filename);
            }
            Some(with_cache(block, cache))
        }
        Part::Native {
            format: WireFormat::Anthropic,
            value,
        } => Some(value.clone()),
        Part::Native { .. } => None,
    }
}

fn encode_output(item: &Item) -> Value {
    let Item::Output {
        call_id,
        parts,
        plain,
        is_error,
        ..
    } = item
    else {
        return Value::Null;
    };
    let content = if *plain && parts.len() == 1 && parts[0].as_text().is_some() {
        json!(parts[0].as_text().unwrap_or_default())
    } else {
        Value::Array(
            parts
                .iter()
                .filter(|part| !matches!(part, Part::Text { text, .. } if text.is_empty()))
                .filter_map(encode_part)
                .collect(),
        )
    };
    let mut block = json!({"type": "tool_result", "tool_use_id": call_id, "content": content});
    if *is_error {
        block["is_error"] = json!(true);
    }
    block
}

fn system_text(items: &[Item]) -> Vec<Value> {
    let mut texts = Vec::new();
    for item in items {
        if let Item::Message { role, parts, .. } = item {
            if role.is_system() {
                let text = common::joined_text(parts);
                if !text.is_empty() {
                    texts.push(text);
                }
            }
        }
    }
    if texts.is_empty() {
        return Vec::new();
    }
    vec![json!({"type": "text", "text": texts.join("\n\n")})]
}

fn encode_messages(items: &[Item], ex: &Exchange) -> Result<Vec<Value>, ProxyError> {
    let mut messages: Vec<(String, Vec<Value>)> = Vec::new();
    // Consecutive user messages stay separate, as the client sent them; text
    // that follows tool results joins their message (H2).
    let mut fresh_user = false;
    let mut push = |role: &str, block: Value, fresh_user: &mut bool| {
        let joins = match messages.last() {
            Some((last, blocks)) if last == role => {
                role == "assistant"
                    || !*fresh_user
                    || blocks.iter().any(|block| {
                        block.get("type").and_then(Value::as_str) == Some("tool_result")
                    })
            }
            _ => false,
        };
        *fresh_user = false;
        match messages.last_mut() {
            Some((_, blocks)) if joins => blocks.push(block),
            _ => messages.push((role.to_string(), vec![block])),
        }
    };
    for item in items {
        match item {
            Item::Message { role, .. } if role.is_system() => {}
            Item::Message { role, parts, .. } => {
                let role = if *role == Role::Assistant {
                    "assistant"
                } else {
                    "user"
                };
                fresh_user = role == "user";
                for part in parts {
                    if let Some(block) = encode_part(part) {
                        push(role, block, &mut fresh_user);
                    }
                }
                fresh_user = false;
            }
            Item::Reasoning { text, opaque, .. } => {
                if let Some(block @ Some(_)) = opaque
                    .as_ref()
                    .filter(|opaque| opaque.format() == WireFormat::Anthropic)
                    .map(|opaque| envelope::to_anthropic_block(text, Some(opaque)))
                {
                    push("assistant", block.expect("some"), &mut fresh_user);
                }
            }
            Item::Call {
                call_id,
                name,
                namespace,
                kind,
                ..
            } => {
                let input = common::call_input(item)?;
                let name = ex.tools.flat_for(name, namespace.as_deref(), kind);
                push(
                    "assistant",
                    json!({"type": "tool_use", "id": call_id, "name": name, "input": input}),
                    &mut fresh_user,
                );
            }
            Item::Output { .. } => push("user", encode_output(item), &mut fresh_user),
        }
    }
    let mut out = Vec::new();
    for (role, mut blocks) in messages {
        if role == "assistant" {
            // Thinking leads the assistant message; a message with only
            // thinking is not replayed.
            blocks.sort_by_key(|block| {
                !matches!(
                    block.get("type").and_then(Value::as_str),
                    Some("thinking" | "redacted_thinking")
                )
            });
            if blocks.iter().all(|block| {
                matches!(
                    block.get("type").and_then(Value::as_str),
                    Some("thinking" | "redacted_thinking")
                )
            }) {
                continue;
            }
        } else {
            // Tool results lead the user message (H2).
            blocks.sort_by_key(|block| {
                block.get("type").and_then(Value::as_str) != Some("tool_result")
            });
        }
        match out.last_mut() {
            Some(Value::Object(last))
                if role == "assistant"
                    && last.get("role").and_then(Value::as_str) == Some("assistant") =>
            {
                if let Some(Value::Array(existing)) = last.get_mut("content") {
                    existing.extend(blocks);
                }
            }
            _ => out.push(json!({"role": role, "content": blocks})),
        }
    }
    if out
        .first()
        .and_then(|message| message.get("role"))
        .and_then(Value::as_str)
        != Some("user")
        && !out.is_empty()
    {
        out.insert(
            0,
            json!({"role": "user", "content": [{"type": "text", "text": LEADING_USER_TEXT}]}),
        );
    }
    // A final assistant prefill must not end in whitespace (H5).
    if let Some(last) = out.last_mut() {
        if last.get("role").and_then(Value::as_str) == Some("assistant") {
            if let Some(Value::Array(blocks)) = last.get_mut("content") {
                if let Some(text) = blocks
                    .last_mut()
                    .filter(|block| block.get("type").and_then(Value::as_str) == Some("text"))
                    .and_then(|block| block.get_mut("text"))
                {
                    let trimmed = text.as_str().unwrap_or_default().trim_end().to_string();
                    *text = json!(trimmed);
                }
                blocks.retain(|block| {
                    block.get("type").and_then(Value::as_str) != Some("text")
                        || block
                            .get("text")
                            .and_then(Value::as_str)
                            .is_some_and(|text| !text.is_empty())
                });
                if blocks.is_empty() {
                    out.pop();
                }
            }
        }
    }
    if out.is_empty() {
        return Err(invalid("the request has no messages"));
    }
    Ok(out)
}

pub fn encode_request(request: &Request, ex: &Exchange) -> Result<Value, ProxyError> {
    let mut result = json!({
        "model": request.model,
        "messages": encode_messages(&request.items, ex)?,
        "stream": request.stream,
    });
    let system = system_text(&request.items);
    if !system.is_empty() {
        result["system"] = Value::Array(system);
    }
    let mut tools: Vec<Value> = ex
        .tools
        .flat
        .iter()
        .map(|tool| {
            let mut value = json!({"name": tool.name, "input_schema": tool.parameters});
            if let Some(description) = &tool.description {
                value["description"] = json!(description);
            }
            with_cache(value, &tool.cache)
        })
        .collect();
    for tool in &request.tools {
        if let ToolKind::Native {
            format: WireFormat::Anthropic,
            value,
        } = &tool.kind
        {
            tools.push(value.clone());
        }
    }
    let has_tools = !tools.is_empty();
    if has_tools {
        result["tools"] = Value::Array(tools);
    }
    let mut forced = false;
    if has_tools {
        let mut choice = match &request.tool_choice {
            Some(ToolChoice::Required) => {
                forced = true;
                json!({"type": "any"})
            }
            Some(ToolChoice::None) => json!({"type": "none"}),
            Some(ToolChoice::Named {
                name,
                namespace,
                kind,
            }) => {
                forced = true;
                json!({"type": "tool", "name": ex.tools.flat_for(name, namespace.as_deref(), kind)})
            }
            Some(ToolChoice::Auto) => json!({"type": "auto"}),
            None if request.parallel_tool_calls == Some(false) => json!({"type": "auto"}),
            None => Value::Null,
        };
        if request.parallel_tool_calls == Some(false) && choice.is_object() {
            choice["disable_parallel_tool_use"] = json!(true);
        }
        if !choice.is_null() {
            result["tool_choice"] = choice;
        }
    }
    let max_tokens = ex
        .route
        .max_tokens_override
        .or(request.max_output_tokens)
        .filter(|value| *value > 0)
        .unwrap_or(ex.route.default_max_tokens);
    let history_ok = reasoning::anthropic_history_allows_thinking(&request.items);
    let mut thinking = reasoning::apply_anthropic(
        &mut result,
        &request.model,
        request.reasoning.as_ref(),
        max_tokens,
        history_ok,
    )?;
    if thinking && forced {
        reasoning::anthropic_forced_tool(&mut result, &request.model)?;
        thinking = false;
    }
    if !thinking {
        if let Some(temperature) = request.temperature {
            result["temperature"] = json!(temperature);
        }
        if let Some(top_p) = request.top_p {
            result["top_p"] = json!(top_p);
        }
    }
    if !request.stop.is_empty() {
        result["stop_sequences"] = json!(request.stop);
    }
    if let Some(user) = request
        .metadata
        .as_ref()
        .and_then(|metadata| metadata.get("user_id"))
        .filter(|_| ex.route.client == WireFormat::Anthropic)
    {
        result["metadata"] = json!({"user_id": user});
    }
    Ok(result)
}

pub fn stop_from(value: Option<&str>) -> StopReason {
    match value {
        Some("tool_use") => StopReason::ToolUse,
        Some("max_tokens") => StopReason::MaxTokens,
        Some("stop_sequence") => StopReason::StopSequence,
        Some("refusal") => StopReason::Refusal,
        Some("model_context_window_exceeded") => StopReason::ContextWindow,
        Some("pause_turn") => StopReason::PauseTurn,
        _ => StopReason::EndTurn,
    }
}

pub fn stop_to(stop: StopReason) -> &'static str {
    match stop {
        StopReason::EndTurn => "end_turn",
        StopReason::ToolUse => "tool_use",
        StopReason::MaxTokens => "max_tokens",
        StopReason::StopSequence => "stop_sequence",
        StopReason::Refusal => "refusal",
        // Another vendor's content filter is not Anthropic's refusal
        // classifier: the turn simply ended.
        StopReason::ContentFilter => "end_turn",
        StopReason::ContextWindow => "model_context_window_exceeded",
        StopReason::PauseTurn => "pause_turn",
    }
}

pub fn usage_from(usage: &Value) -> Usage {
    let number = |key: &str| usage.get(key).and_then(Value::as_u64).unwrap_or(0);
    let mut cache_write = number("cache_creation_input_tokens");
    if cache_write == 0 {
        if let Some(nested) = usage.get("cache_creation").and_then(Value::as_object) {
            cache_write = nested.values().filter_map(Value::as_u64).sum();
        }
    }
    let cache_read = number("cache_read_input_tokens");
    Usage {
        input: number("input_tokens") + cache_read + cache_write,
        output: number("output_tokens"),
        cache_read,
        cache_write,
        reasoning: 0,
    }
}

pub fn usage_to(usage: &Usage) -> Value {
    let mut value = json!({
        "input_tokens": usage.input.saturating_sub(usage.cache_read + usage.cache_write),
        "output_tokens": usage.output,
    });
    if usage.cache_read > 0 {
        value["cache_read_input_tokens"] = json!(usage.cache_read);
    }
    if usage.cache_write > 0 {
        value["cache_creation_input_tokens"] = json!(usage.cache_write);
    }
    value
}

impl StreamDecoder {
    pub fn new(ex: &Exchange) -> Self {
        Self {
            tools: ex.tools.clone(),
            ..Self::default()
        }
    }
}

pub fn decode_reply(body: Value, ex: &Exchange) -> Result<Reply, ProxyError> {
    if body.get("type").and_then(Value::as_str) == Some("error") {
        let error = super::common_error(500, &body)
            .unwrap_or_else(|| IrError::new(500, "api_error", body.to_string()));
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
    for block in body
        .get("content")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        decode_assistant_block(block, &mut reply.items);
    }
    for item in &mut reply.items {
        if let Item::Call {
            name,
            namespace,
            kind,
            arguments,
            ..
        } = item
        {
            let (restored_name, restored_ns, restored_kind, restored_args) =
                super::tools::restore_call(&ex.tools, name, arguments);
            *name = restored_name;
            *namespace = restored_ns;
            *kind = restored_kind;
            *arguments = restored_args;
        }
    }
    reply.stop = stop_from(body.get("stop_reason").and_then(Value::as_str));
    reply.stop_sequence = body
        .get("stop_sequence")
        .and_then(Value::as_str)
        .map(str::to_string);
    if reply.stop.incomplete_reason().is_some() {
        reply.status = Status::Incomplete;
    }
    if let Some(usage) = body.get("usage") {
        reply.usage = usage_from(usage);
    }
    Ok(reply)
}

fn reply_call_block(item: &Item, ex: &Exchange) -> Value {
    let Item::Call {
        call_id,
        name,
        arguments,
        kind,
        ..
    } = item
    else {
        return Value::Null;
    };
    let arguments = if ex.route.claude_code() {
        common::clean_read_arguments(name, arguments)
    } else {
        arguments.clone()
    };
    let input = match kind {
        CallKind::Custom => json!({ super::tools::CUSTOM_INPUT_FIELD: arguments }),
        _ => serde_json::from_str::<Value>(&arguments)
            .ok()
            .filter(Value::is_object)
            .unwrap_or_else(|| json!({})),
    };
    json!({"type": "tool_use", "id": call_id, "name": name, "input": input})
}

fn reasoning_block(text: &str, opaque: Option<&Opaque>) -> Option<Value> {
    envelope::to_anthropic_block(text, opaque)
        .or_else(|| (!text.is_empty()).then(|| json!({"type": "thinking", "thinking": text})))
}

pub fn encode_reply(reply: &Reply, ex: &Exchange) -> Result<Value, ProxyError> {
    let mut content = Vec::new();
    for item in &reply.items {
        match item {
            Item::Message { parts, .. } => {
                content.extend(parts.iter().filter_map(encode_part));
            }
            Item::Reasoning { text, opaque, .. } => {
                content.extend(reasoning_block(text, opaque.as_ref()));
            }
            Item::Call { .. } => content.push(reply_call_block(item, ex)),
            Item::Output { .. } => {}
        }
    }
    let stop = if reply.has_calls() && reply.stop == StopReason::EndTurn {
        StopReason::ToolUse
    } else {
        reply.stop
    };
    Ok(json!({
        "id": if reply.id.is_empty() { format!("msg_{}", uuid::Uuid::new_v4().simple()) } else { reply.id.clone() },
        "type": "message",
        "role": "assistant",
        "model": if reply.model.is_empty() { ex.client_model.clone() } else { reply.model.clone() },
        "content": content,
        "stop_reason": stop_to(stop),
        "stop_sequence": reply.stop_sequence,
        "usage": usage_to(&reply.usage),
    }))
}

pub fn encode_error(error: &IrError) -> Value {
    let kind = match error.kind.as_str() {
        "invalid_request_error"
        | "authentication_error"
        | "permission_error"
        | "not_found_error"
        | "request_too_large"
        | "rate_limit_error"
        | "api_error"
        | "overloaded_error" => error.kind.clone(),
        _ => IrError::kind_for_status(error.status).to_string(),
    };
    json!({"type": "error", "error": {"type": kind, "message": error.message}})
}

/// Anthropic SSE → IR events.
#[derive(Default)]
pub struct StreamDecoder {
    tools: super::tools::ToolRegistry,
    started: bool,
    blocks: Map<String, Value>,
    /// Anthropic block index → IR item index and accumulated state.
    items: Vec<Option<BlockState>>,
    next_index: usize,
    usage: Usage,
    stop: Option<StopReason>,
    stop_sequence: Option<String>,
    finished: bool,
    produced: bool,
}

struct BlockState {
    index: usize,
    kind: String,
    text: String,
    signature: String,
    call: Option<(String, String)>,
    args: String,
    args_seen: bool,
}

impl StreamDecoder {
    fn finish_with(&mut self, out: &mut Vec<Event>, status: Status) {
        if self.finished {
            return;
        }
        self.finished = true;
        out.push(Event::Finish {
            stop: self.stop.unwrap_or(StopReason::EndTurn),
            status,
            usage: self.usage,
            stop_sequence: self.stop_sequence.take(),
        });
    }

    fn close_block(&mut self, position: usize, out: &mut Vec<Event>) {
        let Some(state) = self.items.get_mut(position).and_then(Option::take) else {
            return;
        };
        let item = match state.kind.as_str() {
            "text" => Item::Message {
                role: Role::Assistant,
                parts: vec![Part::text(state.text)],
                ext: Ext::new(),
            },
            "thinking" | "redacted_thinking" => Item::Reasoning {
                id: None,
                opaque: envelope::from_anthropic(
                    &state.signature,
                    state.kind == "redacted_thinking",
                ),
                text: state.text,
            },
            _ => {
                let (call_id, flat) = state.call.unwrap_or_default();
                let arguments = if state.args.trim().is_empty() {
                    "{}".to_string()
                } else {
                    common::normalize_args(&state.args)
                };
                let (name, namespace, kind, restored) =
                    super::tools::restore_call(&self.tools, &flat, &arguments);
                if !state.args_seen && arguments != "{}" && kind == CallKind::Function {
                    out.push(Event::ArgsDelta {
                        index: state.index,
                        delta: arguments.clone(),
                    });
                }
                Item::Call {
                    call_id,
                    id: None,
                    name,
                    namespace,
                    arguments: restored,
                    kind,
                    signature: None,
                    ext: Ext::new(),
                }
            }
        };
        out.push(Event::ItemDone {
            index: state.index,
            item,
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
        match kind.as_str() {
            "message_start" => {
                let message = data.get("message").cloned().unwrap_or_default();
                if let Some(usage) = message.get("usage") {
                    self.usage = usage_from(usage);
                }
                self.started = true;
                out.push(Event::Start {
                    id: message
                        .get("id")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_string(),
                    model: message
                        .get("model")
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_string(),
                    usage: self.usage,
                });
            }
            "content_block_start" => {
                let position = data.get("index").and_then(Value::as_u64).unwrap_or(0) as usize;
                let block = data.get("content_block").cloned().unwrap_or_default();
                let block_kind = block
                    .get("type")
                    .and_then(Value::as_str)
                    .unwrap_or("text")
                    .to_string();
                let index = self.next_index;
                self.next_index += 1;
                self.produced = true;
                let head = match block_kind.as_str() {
                    "text" => Head::Message {
                        role: Role::Assistant,
                    },
                    "thinking" | "redacted_thinking" => Head::Reasoning { id: None },
                    "tool_use" | "server_tool_use" => {
                        let flat = block
                            .get("name")
                            .and_then(Value::as_str)
                            .unwrap_or_default();
                        let (name, namespace, kind, _) =
                            super::tools::restore_call(&self.tools, flat, "");
                        Head::Call {
                            call_id: block
                                .get("id")
                                .and_then(Value::as_str)
                                .unwrap_or_default()
                                .to_string(),
                            id: None,
                            name,
                            namespace,
                            kind,
                        }
                    }
                    _ => return,
                };
                let mut state = BlockState {
                    index,
                    kind: if block_kind == "server_tool_use" {
                        "tool_use".into()
                    } else {
                        block_kind.clone()
                    },
                    text: String::new(),
                    signature: block
                        .get("signature")
                        .or_else(|| block.get("data"))
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_string(),
                    call: None,
                    args: String::new(),
                    args_seen: false,
                };
                if let Head::Call { call_id, .. } = &head {
                    let flat = block
                        .get("name")
                        .and_then(Value::as_str)
                        .unwrap_or_default();
                    state.call = Some((call_id.clone(), flat.to_string()));
                    // Input may arrive whole in the start event (T11).
                    if let Some(input) = block
                        .get("input")
                        .filter(|input| input.as_object().is_some_and(|map| !map.is_empty()))
                    {
                        state.args = common::canonical_args(input);
                    }
                }
                if let Some(text) = block
                    .get("text")
                    .or_else(|| block.get("thinking"))
                    .and_then(Value::as_str)
                {
                    state.text.push_str(text);
                }
                out.push(Event::ItemStart { index, head });
                if !state.text.is_empty() {
                    out.push(if state.kind == "text" {
                        Event::TextDelta {
                            index,
                            text: state.text.clone(),
                        }
                    } else {
                        Event::ReasoningDelta {
                            index,
                            text: state.text.clone(),
                        }
                    });
                }
                if self.items.len() <= position {
                    self.items.resize_with(position + 1, || None);
                }
                self.items[position] = Some(state);
            }
            "content_block_delta" => {
                let position = data.get("index").and_then(Value::as_u64).unwrap_or(0) as usize;
                let Some(Some(state)) = self.items.get_mut(position) else {
                    return;
                };
                let delta = data.get("delta").cloned().unwrap_or_default();
                match delta.get("type").and_then(Value::as_str) {
                    Some("text_delta") => {
                        let text = delta
                            .get("text")
                            .and_then(Value::as_str)
                            .unwrap_or_default();
                        if !text.is_empty() {
                            state.text.push_str(text);
                            out.push(Event::TextDelta {
                                index: state.index,
                                text: text.into(),
                            });
                        }
                    }
                    Some("thinking_delta") => {
                        let text = delta
                            .get("thinking")
                            .and_then(Value::as_str)
                            .unwrap_or_default();
                        if !text.is_empty() {
                            state.text.push_str(text);
                            out.push(Event::ReasoningDelta {
                                index: state.index,
                                text: text.into(),
                            });
                        }
                    }
                    Some("signature_delta") => {
                        state.signature.push_str(
                            delta
                                .get("signature")
                                .and_then(Value::as_str)
                                .unwrap_or_default(),
                        );
                    }
                    Some("input_json_delta") => {
                        let part = delta
                            .get("partial_json")
                            .and_then(Value::as_str)
                            .unwrap_or_default();
                        if !part.is_empty() {
                            if !state.args_seen && !state.args.is_empty() {
                                // The start event already carried input; the
                                // deltas restate it from scratch.
                                state.args.clear();
                            }
                            state.args.push_str(part);
                            state.args_seen = true;
                            out.push(Event::ArgsDelta {
                                index: state.index,
                                delta: part.into(),
                            });
                        }
                    }
                    _ => {}
                }
            }
            "content_block_stop" => {
                let position = data.get("index").and_then(Value::as_u64).unwrap_or(0) as usize;
                self.close_block(position, out);
            }
            "message_delta" => {
                if let Some(reason) = data.pointer("/delta/stop_reason").and_then(Value::as_str) {
                    let stop = stop_from(Some(reason));
                    if self
                        .stop
                        .is_none_or(|current| stop.rank() >= current.rank())
                    {
                        self.stop = Some(stop);
                    }
                }
                if let Some(sequence) = data.pointer("/delta/stop_sequence").and_then(Value::as_str)
                {
                    self.stop_sequence = Some(sequence.to_string());
                }
                if let Some(usage) = data.get("usage") {
                    self.usage.merge(usage_from(usage));
                    if let Some(output) = usage.get("output_tokens").and_then(Value::as_u64) {
                        self.usage.output = output;
                    }
                }
            }
            "message_stop" => {
                self.flush_open(out);
                let status = if self
                    .stop
                    .is_some_and(|stop| stop.incomplete_reason().is_some())
                {
                    Status::Incomplete
                } else {
                    Status::Completed
                };
                self.finish_with(out, status);
            }
            "error" => {
                let error = data.get("error").cloned().unwrap_or_default();
                let kind = error
                    .get("type")
                    .and_then(Value::as_str)
                    .unwrap_or("api_error");
                let status = match kind {
                    "overloaded_error" => 529,
                    "rate_limit_error" => 429,
                    "invalid_request_error" => 400,
                    _ => 500,
                };
                self.finish_with(
                    out,
                    Status::Failed(IrError {
                        status,
                        kind: kind.to_string(),
                        message: error
                            .get("message")
                            .and_then(Value::as_str)
                            .unwrap_or("upstream stream error")
                            .to_string(),
                        code: None,
                    }),
                );
            }
            _ => {}
        }
    }

    fn finish(&mut self, out: &mut Vec<Event>) {
        if self.finished {
            return;
        }
        self.flush_open(out);
        let status = match self.stop {
            // A stop reason without message_stop still completes (ST2).
            Some(stop) if stop.incomplete_reason().is_some() => Status::Incomplete,
            Some(_) => Status::Completed,
            None if self.produced => Status::Incomplete,
            None => Status::Failed(IrError::new(
                502,
                "api_error",
                "upstream stream ended before any output",
            )),
        };
        if self.stop.is_none() && self.produced {
            self.stop = Some(StopReason::MaxTokens);
        }
        self.finish_with(out, status);
    }

    fn finished(&self) -> bool {
        self.finished
    }
}

impl StreamDecoder {
    fn flush_open(&mut self, out: &mut Vec<Event>) {
        for position in 0..self.items.len() {
            self.close_block(position, out);
        }
        let _ = &self.blocks;
    }
}

/// IR events → Anthropic SSE.
pub struct StreamEncoder {
    claude_code: bool,
    model: String,
    started: bool,
    next_block: usize,
    /// IR index → (Anthropic block index, kind, args emitted, buffered args).
    open: std::collections::HashMap<usize, OpenBlock>,
    stop: Option<StopReason>,
    has_calls: bool,
    done: bool,
}

struct OpenBlock {
    block: Option<usize>,
    kind: &'static str,
    head: Head,
    emitted_args: bool,
    buffer: String,
    buffered: bool,
}

impl StreamEncoder {
    pub fn new(ex: &Exchange) -> Self {
        Self {
            claude_code: ex.route.claude_code(),
            model: ex.client_model.clone(),
            started: false,
            next_block: 0,
            open: Default::default(),
            stop: None,
            has_calls: false,
            done: false,
        }
    }

    fn start(&mut self, id: &str, model: &str, usage: &Usage, out: &mut String) {
        if self.started {
            return;
        }
        self.started = true;
        let id = if id.is_empty() {
            format!("msg_{}", uuid::Uuid::new_v4().simple())
        } else {
            id.to_string()
        };
        let model = if model.is_empty() {
            self.model.clone()
        } else {
            model.to_string()
        };
        let mut start_usage = usage_to(usage);
        start_usage["output_tokens"] = json!(0);
        out.push_str(&sse_named(
            "message_start",
            &json!({"type": "message_start", "message": {
                "id": id, "type": "message", "role": "assistant", "model": model,
                "content": [], "stop_reason": null, "stop_sequence": null, "usage": start_usage
            }}),
        ));
    }

    fn open_block(&mut self, index: usize, out: &mut String) -> Option<usize> {
        let next = self.next_block;
        let block = self.open.get_mut(&index)?;
        if let Some(existing) = block.block {
            return Some(existing);
        }
        let content_block = match &block.head {
            Head::Message { .. } => json!({"type": "text", "text": ""}),
            Head::Reasoning { .. } => json!({"type": "thinking", "thinking": ""}),
            Head::Call { call_id, name, .. } => {
                json!({"type": "tool_use", "id": call_id, "name": name, "input": {}})
            }
        };
        block.block = Some(next);
        self.next_block += 1;
        out.push_str(&sse_named(
            "content_block_start",
            &json!({"type": "content_block_start", "index": next, "content_block": content_block}),
        ));
        Some(next)
    }

    fn delta(&self, block: usize, delta: Value, out: &mut String) {
        out.push_str(&sse_named(
            "content_block_delta",
            &json!({"type": "content_block_delta", "index": block, "delta": delta}),
        ));
    }

    /// Closes open blocks of other kinds before a new block starts.
    fn close_others(&mut self, keep: usize, out: &mut String) {
        let mut others: Vec<usize> = self
            .open
            .iter()
            .filter(|(index, block)| {
                **index != keep && block.block.is_some() && block.kind != "tool"
            })
            .map(|(index, _)| *index)
            .collect();
        others.sort();
        for index in others {
            if let Some(block) = self.open.get(&index).and_then(|block| block.block) {
                out.push_str(&sse_named(
                    "content_block_stop",
                    &json!({"type": "content_block_stop", "index": block}),
                ));
            }
            if let Some(block) = self.open.get_mut(&index) {
                block.block = None;
                block.kind = "closed";
            }
        }
    }
}

impl Encoder for StreamEncoder {
    fn encode(&mut self, event: &Event, out: &mut String) {
        if self.done {
            return;
        }
        match event {
            Event::Start { id, model, usage } => self.start(id, model, usage, out),
            Event::ItemStart { index, head } => {
                self.start("", "", &Usage::default(), out);
                let (kind, buffered) = match head {
                    Head::Message { .. } => ("text", false),
                    Head::Reasoning { .. } => ("thinking", false),
                    Head::Call { name, .. } => {
                        self.has_calls = true;
                        ("tool", self.claude_code && name == "Read")
                    }
                };
                self.open.insert(
                    *index,
                    OpenBlock {
                        block: None,
                        kind,
                        head: head.clone(),
                        emitted_args: false,
                        buffer: String::new(),
                        buffered,
                    },
                );
                if kind == "tool" {
                    self.close_others(*index, out);
                    self.open_block(*index, out);
                }
            }
            Event::TextDelta { index, text } | Event::ReasoningDelta { index, text } => {
                if text.is_empty() {
                    return;
                }
                let is_text = matches!(event, Event::TextDelta { .. });
                if self.open.get(index).and_then(|block| block.block).is_none() {
                    self.close_others(*index, out);
                }
                let Some(block) = self.open_block(*index, out) else {
                    return;
                };
                let delta = if is_text {
                    json!({"type": "text_delta", "text": text})
                } else {
                    json!({"type": "thinking_delta", "thinking": text})
                };
                self.delta(block, delta, out);
            }
            Event::ArgsDelta { index, delta } => {
                let Some(state) = self.open.get_mut(index) else {
                    return;
                };
                if state.buffered {
                    state.buffer.push_str(delta);
                    return;
                }
                if delta.is_empty() {
                    return;
                }
                state.emitted_args = true;
                if let Some(block) = self.open_block(*index, out) {
                    self.delta(
                        block,
                        json!({"type": "input_json_delta", "partial_json": delta}),
                        out,
                    );
                }
            }
            Event::ItemDone { index, item } => {
                let Some(state) = self.open.remove(index) else {
                    return;
                };
                match item {
                    Item::Reasoning { text, opaque, .. } => {
                        let block_value = envelope::to_anthropic_block(text, opaque.as_ref());
                        if let Some(Value::Object(block_value)) = &block_value {
                            if block_value.get("type").and_then(Value::as_str)
                                == Some("redacted_thinking")
                            {
                                if state.block.is_none() {
                                    let block = self.next_block;
                                    self.next_block += 1;
                                    self.close_others(*index, out);
                                    out.push_str(&sse_named("content_block_start", &json!({"type": "content_block_start", "index": block, "content_block": block_value})));
                                    out.push_str(&sse_named(
                                        "content_block_stop",
                                        &json!({"type": "content_block_stop", "index": block}),
                                    ));
                                }
                                return;
                            }
                            if let Some(signature) =
                                block_value.get("signature").and_then(Value::as_str)
                            {
                                self.open.insert(*index, state);
                                if self.open.get(index).and_then(|b| b.block).is_none() {
                                    self.close_others(*index, out);
                                }
                                let block = self.open_block(*index, out);
                                let state = self.open.remove(index).expect("reinserted");
                                if let Some(block) = block {
                                    self.delta(
                                        block,
                                        json!({"type": "signature_delta", "signature": signature}),
                                        out,
                                    );
                                    out.push_str(&sse_named(
                                        "content_block_stop",
                                        &json!({"type": "content_block_stop", "index": block}),
                                    ));
                                }
                                let _ = state;
                                return;
                            }
                        }
                        if let Some(block) = state.block {
                            out.push_str(&sse_named(
                                "content_block_stop",
                                &json!({"type": "content_block_stop", "index": block}),
                            ));
                        }
                    }
                    Item::Call {
                        name, arguments, ..
                    } => {
                        let block = state.block;
                        if state.buffered {
                            let source = if state.buffer.trim().is_empty() {
                                arguments.clone()
                            } else {
                                state.buffer.clone()
                            };
                            let cleaned = common::clean_read_arguments(
                                name,
                                &common::normalize_args(&source),
                            );
                            if let Some(block) = block {
                                if cleaned != "{}" {
                                    self.delta(block, json!({"type": "input_json_delta", "partial_json": cleaned}), out);
                                }
                            }
                        } else if !state.emitted_args && !arguments.is_empty() && arguments != "{}"
                        {
                            if let Some(block) = block {
                                self.delta(
                                    block,
                                    json!({"type": "input_json_delta", "partial_json": arguments}),
                                    out,
                                );
                            }
                        }
                        if let Some(block) = block {
                            out.push_str(&sse_named(
                                "content_block_stop",
                                &json!({"type": "content_block_stop", "index": block}),
                            ));
                        }
                    }
                    _ => {
                        if let Some(block) = state.block {
                            out.push_str(&sse_named(
                                "content_block_stop",
                                &json!({"type": "content_block_stop", "index": block}),
                            ));
                        }
                    }
                }
            }
            Event::Finish {
                stop,
                status,
                usage,
                stop_sequence,
            } => {
                self.start("", "", usage, out);
                let mut indexes: Vec<usize> = self.open.keys().copied().collect();
                indexes.sort();
                for index in indexes {
                    if let Some(block) = self.open.remove(&index).and_then(|state| state.block) {
                        out.push_str(&sse_named(
                            "content_block_stop",
                            &json!({"type": "content_block_stop", "index": block}),
                        ));
                    }
                }
                self.done = true;
                if let Status::Failed(error) = status {
                    out.push_str(&sse_named("error", &encode_error(error)));
                    return;
                }
                let stop = if self.has_calls && *stop == StopReason::EndTurn {
                    StopReason::ToolUse
                } else {
                    *stop
                };
                self.stop = Some(stop);
                let mut usage_value = usage_to(usage);
                if usage.is_empty() {
                    usage_value = json!({"input_tokens": 0, "output_tokens": 0});
                }
                out.push_str(&sse_named(
                    "message_delta",
                    &json!({"type": "message_delta", "delta": {"stop_reason": stop_to(stop), "stop_sequence": stop_sequence}, "usage": usage_value}),
                ));
                out.push_str(&sse_named("message_stop", &json!({"type": "message_stop"})));
            }
        }
    }
}
