//! Gemini `generateContent` codec. Gemini is an upstream only: requests from
//! Gemini clients go to Gemini upstreams unconverted.
//!
//! Gemini signs calls and thoughts. The signatures never reach the client;
//! the [`GeminiShadowStore`] keeps each assistant turn's parts as Gemini sent
//! them, keyed by (provider, session), and replays them when the client sends
//! that turn back (D-2).

use std::collections::{HashMap, HashSet};

use serde_json::{json, Map, Value};

use super::common::{self, invalid};
use super::events::{sse_data, Event, Head, Sse};
use super::ir::*;
use super::reasoning;
use super::stream::{Decoder, Encoder};
use super::{Exchange, Route};
use crate::domain::WireFormat;
use crate::proxy::error::ProxyError;
use crate::proxy::providers::gemini_schema::build_gemini_function_declaration;
use crate::proxy::providers::gemini_shadow::{GeminiAssistantTurn, GeminiToolCallMeta};

pub const SYNTHESIZED_ID_PREFIX: &str = "gemini_synth_";

pub fn synthesize_id() -> String {
    format!("{SYNTHESIZED_ID_PREFIX}{}", uuid::Uuid::new_v4().simple())
}

pub fn is_synthesized(id: &str) -> bool {
    id.starts_with(SYNTHESIZED_ID_PREFIX)
}

pub fn decode_request(_body: Value, _route: &Route) -> Result<Request, ProxyError> {
    Err(invalid(
        "Gemini requests are only forwarded to Gemini upstreams",
    ))
}

// ---------------------------------------------------------------- request

fn shadow_turns(ex: &Exchange) -> Vec<GeminiAssistantTurn> {
    match (&ex.route.gemini_shadow, &ex.route.session_id) {
        (Some(store), Some(session)) => store
            .get_session(&ex.route.provider_id, session)
            .map(|snapshot| snapshot.turns)
            .unwrap_or_default(),
        _ => Vec::new(),
    }
}

fn shadow_parts(turn: &GeminiAssistantTurn) -> Option<Vec<Value>> {
    let mut parts = turn
        .assistant_content
        .get("parts")
        .and_then(Value::as_array)
        .cloned()
        .or_else(|| turn.assistant_content.as_array().cloned())?;
    for part in &mut parts {
        if let Some(call) = part.get_mut("functionCall").and_then(Value::as_object_mut) {
            let drop = call
                .get("id")
                .and_then(Value::as_str)
                .is_none_or(|id| id.is_empty() || is_synthesized(id));
            if drop {
                call.remove("id");
            }
        }
    }
    Some(parts)
}

fn short_name(name: &str) -> &str {
    name.rsplit(':').next().unwrap_or(name)
}

/// The shadow turn that recorded an assistant turn: by call id, then by tool
/// name, then by position.
fn match_turn(
    calls: &[(&str, &str)],
    turns: &[GeminiAssistantTurn],
    used: &HashSet<usize>,
    positional: Option<usize>,
) -> Option<usize> {
    let ids: HashSet<&str> = calls
        .iter()
        .map(|(id, _)| *id)
        .filter(|id| !id.is_empty())
        .collect();
    let names: HashSet<&str> = calls
        .iter()
        .flat_map(|(_, name)| [*name, short_name(name)])
        .collect();
    if !ids.is_empty() {
        if let Some(index) = turns.iter().enumerate().position(|(index, turn)| {
            !used.contains(&index)
                && turn
                    .tool_calls
                    .iter()
                    .any(|call| call.id.as_deref().is_some_and(|id| ids.contains(id)))
        }) {
            return Some(index);
        }
    }
    if !names.is_empty() {
        if let Some(index) = turns.iter().enumerate().position(|(index, turn)| {
            !used.contains(&index)
                && turn.tool_calls.iter().any(|call| {
                    names.contains(call.name.as_str()) || names.contains(short_name(&call.name))
                })
        }) {
            return Some(index);
        }
    }
    positional.filter(|index| !used.contains(index))
}

fn media_part(source: &MediaSource, default_mime: &str) -> Result<Value, ProxyError> {
    match source {
        MediaSource::Data { mime, data } => Ok(
            json!({"inlineData": {"mimeType": if mime.is_empty() { default_mime } else { mime }, "data": data}}),
        ),
        MediaSource::Url(url) => {
            Ok(json!({"fileData": {"mimeType": default_mime, "fileUri": url}}))
        }
        MediaSource::FileId(id) => Err(invalid(format!("Gemini cannot read file id {id}"))),
    }
}

fn user_parts(parts: &[Part]) -> Result<Vec<Value>, ProxyError> {
    let mut out = Vec::new();
    for part in parts {
        match part {
            Part::Text { text, .. } | Part::Refusal(text) => out.push(json!({"text": text})),
            Part::Image { source, .. } => out.push(media_part(source, "image/png")?),
            Part::File { source, .. } => out.push(media_part(source, "application/pdf")?),
            Part::Native {
                format: WireFormat::Gemini,
                value,
            } => out.push(value.clone()),
            Part::Native { .. } => {}
        }
    }
    Ok(out)
}

fn output_response(parts: &[Part]) -> Value {
    let texts: Vec<&str> = parts.iter().filter_map(Part::as_text).collect();
    if texts.len() == 1 && parts.len() == 1 {
        return json!({"content": texts[0]});
    }
    if texts.is_empty() {
        return json!({"content": ""});
    }
    json!({"content": texts.join("\n")})
}

/// Groups items into Gemini turns: (role, items).
fn turns(items: &[Item]) -> Vec<(bool, Vec<&Item>)> {
    let mut out: Vec<(bool, Vec<&Item>)> = Vec::new();
    for item in items {
        if matches!(item, Item::Message { role, .. } if role.is_system()) {
            continue;
        }
        let model = item.role() == Role::Assistant;
        match out.last_mut() {
            Some((last, group)) if *last == model => group.push(item),
            _ => out.push((model, vec![item])),
        }
    }
    out
}

pub fn encode_request(request: &Request, ex: &Exchange) -> Result<Value, ProxyError> {
    let mut result = json!({});
    let system: Vec<String> = request
        .items
        .iter()
        .filter_map(|item| match item {
            Item::Message { role, parts, .. } if role.is_system() => {
                Some(common::joined_text(parts))
            }
            _ => None,
        })
        .filter(|text| !text.is_empty())
        .collect();
    if !system.is_empty() {
        result["systemInstruction"] = json!({"parts": [{"text": system.join("\n\n")}]});
    }

    let shadow = shadow_turns(ex);
    let groups = turns(&request.items);
    let assistant_turns = groups.iter().filter(|(model, _)| *model).count();
    let shadow = if shadow.len() > assistant_turns {
        shadow[shadow.len() - assistant_turns..].to_vec()
    } else {
        shadow
    };
    let shadow_start = assistant_turns.saturating_sub(shadow.len());
    let mut names: HashMap<String, String> = HashMap::new();
    let mut signatures: HashMap<String, String> = HashMap::new();
    for turn in &shadow {
        for call in &turn.tool_calls {
            if let Some(id) = &call.id {
                names.insert(id.clone(), call.name.clone());
                if let Some(signature) = &call.thought_signature {
                    signatures.insert(id.clone(), signature.clone());
                }
            }
        }
    }
    for item in &request.items {
        if let Item::Call {
            call_id,
            name,
            namespace,
            kind,
            ..
        } = item
        {
            names
                .entry(call_id.clone())
                .or_insert_with(|| ex.tools.flat_for(name, namespace.as_deref(), kind));
        }
    }

    let mut used = HashSet::new();
    let mut seen_assistant = 0usize;
    let mut contents = Vec::new();
    for (model, group) in groups {
        let parts = if model {
            let calls: Vec<(&str, &str)> = group
                .iter()
                .filter_map(|item| match item {
                    Item::Call { call_id, name, .. } => Some((call_id.as_str(), name.as_str())),
                    _ => None,
                })
                .collect();
            let positional = seen_assistant
                .checked_sub(shadow_start)
                .filter(|index| *index < shadow.len());
            seen_assistant += 1;
            let matched = match_turn(&calls, &shadow, &used, positional);
            match matched.and_then(|index| shadow_parts(&shadow[index]).map(|parts| (index, parts)))
            {
                Some((index, parts)) => {
                    used.insert(index);
                    parts
                }
                None => {
                    let mut parts = Vec::new();
                    for item in &group {
                        match item {
                            Item::Message {
                                parts: message_parts,
                                ..
                            } => {
                                for part in message_parts {
                                    if let Some(text) = part.as_text() {
                                        parts.push(json!({"text": text}));
                                    }
                                }
                            }
                            Item::Call {
                                call_id,
                                name,
                                namespace,
                                kind,
                                signature,
                                ..
                            } => {
                                let args = common::call_input(item)?;
                                let mut call = json!({"name": ex.tools.flat_for(name, namespace.as_deref(), kind), "args": args});
                                if !call_id.is_empty() && !is_synthesized(call_id) {
                                    call["id"] = json!(call_id);
                                }
                                let mut part = json!({"functionCall": call});
                                if let Some(signature) = signature
                                    .clone()
                                    .or_else(|| signatures.get(call_id).cloned())
                                {
                                    part["thoughtSignature"] = json!(signature);
                                }
                                parts.push(part);
                            }
                            _ => {}
                        }
                    }
                    parts
                }
            }
        } else {
            let mut parts = Vec::new();
            for item in &group {
                match item {
                    Item::Message {
                        parts: message_parts,
                        ..
                    } => parts.extend(user_parts(message_parts)?),
                    Item::Output {
                        call_id,
                        parts: output,
                        ..
                    } => {
                        let name = names.get(call_id).cloned().ok_or_else(|| {
                            ProxyError::TransformError(format!(
                                "Unable to resolve Gemini functionResponse.name for tool_use_id `{call_id}`"
                            ))
                        })?;
                        let mut response =
                            json!({"name": name, "response": output_response(output)});
                        if !call_id.is_empty() && !is_synthesized(call_id) {
                            response["id"] = json!(call_id);
                        }
                        parts.push(json!({"functionResponse": response}));
                    }
                    _ => {}
                }
            }
            parts
        };
        contents.push(json!({"role": if model { "model" } else { "user" }, "parts": parts}));
    }
    result["contents"] = Value::Array(contents);

    let mut generation = Map::new();
    if let Some(max) = ex.route.max_tokens_override.or(request.max_output_tokens) {
        generation.insert("maxOutputTokens".into(), json!(max));
    }
    if let Some(temperature) = request.temperature {
        generation.insert("temperature".into(), json!(temperature));
    }
    if let Some(top_p) = request.top_p {
        generation.insert("topP".into(), json!(top_p));
    }
    if !request.stop.is_empty() {
        generation.insert("stopSequences".into(), json!(request.stop));
    }
    if ex.route.caps.reasoning.thinking == crate::domain::ThinkingParam::Native {
        if let Some(reasoning) = &request.reasoning {
            let mut config = Map::new();
            if reasoning.disabled {
                config.insert("thinkingBudget".into(), json!(0));
            } else if let Some(budget) = reasoning.budget_tokens.or_else(|| {
                reasoning
                    .effort
                    .as_deref()
                    .and_then(reasoning::budget_from_effort)
            }) {
                config.insert("thinkingBudget".into(), json!(budget));
                config.insert("includeThoughts".into(), json!(true));
            }
            if !config.is_empty() {
                generation.insert("thinkingConfig".into(), Value::Object(config));
            }
        }
    }
    if !generation.is_empty() {
        result["generationConfig"] = Value::Object(generation);
    }
    let declarations: Vec<Value> = ex
        .tools
        .flat
        .iter()
        .map(|tool| {
            build_gemini_function_declaration(
                &tool.name,
                tool.description.as_deref(),
                tool.parameters.clone(),
            )
        })
        .collect();
    if !declarations.is_empty() {
        result["tools"] = json!([{"functionDeclarations": declarations}]);
    }
    if let Some(choice) = &request.tool_choice {
        let config = match choice {
            ToolChoice::Auto => json!({"mode": "AUTO"}),
            ToolChoice::None => json!({"mode": "NONE"}),
            ToolChoice::Required => json!({"mode": "ANY"}),
            ToolChoice::Named {
                name,
                namespace,
                kind,
            } => {
                json!({"mode": "ANY", "allowedFunctionNames": [ex.tools.flat_for(name, namespace.as_deref(), kind)]})
            }
        };
        result["toolConfig"] = json!({"functionCallingConfig": config});
    }
    Ok(result)
}

// ---------------------------------------------------------------- reply

/// Repairs arguments Gemini put under the wrong key, using the declared
/// schema (`name` for `skill`, values nested under `parameters`, one stray
/// key for one missing required key).
pub fn rectify_args(args: &mut Value, schema: Option<&Value>) -> bool {
    let Some(schema) = schema else {
        return false;
    };
    let Some(properties) = schema
        .get("properties")
        .and_then(Value::as_object)
        .filter(|p| !p.is_empty())
    else {
        return false;
    };
    let expected: Vec<String> = properties.keys().cloned().collect();
    let required: Vec<String> = schema
        .get("required")
        .and_then(Value::as_array)
        .map(|values| {
            values
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        })
        .unwrap_or_default();
    let Some(object) = args.as_object_mut() else {
        return false;
    };
    if object.is_empty() {
        return false;
    }
    let mut changed = false;
    if expected.iter().any(|key| key == "skill") && !object.contains_key("skill") {
        if let Some(value) = object.remove("name") {
            object.insert("skill".into(), value);
            changed = true;
        }
    }
    if !expected.iter().any(|key| key == "parameters") {
        let lifted: Vec<(String, Value)> = object
            .get("parameters")
            .and_then(Value::as_object)
            .map(|parameters| {
                expected
                    .iter()
                    .filter(|key| !object.contains_key(*key))
                    .filter_map(|key| {
                        parameters.get(key).map(|value| {
                            let value = match value {
                                Value::Array(values) if values.len() == 1 => values[0].clone(),
                                other => other.clone(),
                            };
                            (key.clone(), value)
                        })
                    })
                    .collect()
            })
            .unwrap_or_default();
        if !lifted.is_empty() {
            for (key, value) in lifted {
                object.insert(key, value);
            }
            object.remove("parameters");
            changed = true;
        }
    }
    if required.iter().all(|key| object.contains_key(key)) {
        return changed;
    }
    let expected_set: HashSet<&str> = expected.iter().map(String::as_str).collect();
    let unexpected: Vec<String> = object
        .keys()
        .filter(|key| !expected_set.contains(key.as_str()))
        .cloned()
        .collect();
    if unexpected.len() != 1 {
        return changed;
    }
    let target = required
        .iter()
        .find(|key| !object.contains_key(*key))
        .cloned()
        .or_else(|| (expected.len() == 1 && object.len() == 1).then(|| expected[0].clone()));
    let Some(target) = target else {
        return changed;
    };
    if object.contains_key(&target) {
        return changed;
    }
    if let Some(value) = object.remove(&unexpected[0]) {
        object.insert(target, value);
        return true;
    }
    changed
}

fn signature_of(part: &Value) -> Option<String> {
    part.get("thoughtSignature")
        .or_else(|| part.get("thought_signature"))
        .and_then(Value::as_str)
        .map(str::to_string)
}

pub fn usage_from(usage: &Value) -> Usage {
    let number = |key: &str| usage.get(key).and_then(Value::as_u64).unwrap_or(0);
    let prompt = number("promptTokenCount");
    let total = number("totalTokenCount");
    let output = if total > 0 {
        total.saturating_sub(prompt)
    } else {
        number("candidatesTokenCount") + number("thoughtsTokenCount")
    };
    Usage {
        input: prompt,
        output,
        cache_read: number("cachedContentTokenCount"),
        cache_write: 0,
        reasoning: number("thoughtsTokenCount"),
    }
}

fn stop_from(reason: Option<&str>, has_calls: bool, blocked: bool) -> StopReason {
    if blocked {
        return StopReason::Refusal;
    }
    match reason {
        Some("MAX_TOKENS") => StopReason::MaxTokens,
        Some("SAFETY" | "RECITATION" | "SPII" | "BLOCKLIST" | "PROHIBITED_CONTENT") => {
            StopReason::Refusal
        }
        _ if has_calls => StopReason::ToolUse,
        _ => StopReason::EndTurn,
    }
}

/// Gives every call an id and repairs its arguments, in place.
fn prepare_parts(parts: &mut [Value], ex: &Exchange) {
    for part in parts.iter_mut() {
        let Some(call) = part.get_mut("functionCall").and_then(Value::as_object_mut) else {
            continue;
        };
        if call
            .get("id")
            .and_then(Value::as_str)
            .is_none_or(str::is_empty)
        {
            call.insert("id".into(), json!(synthesize_id()));
        }
        let name = call
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_string();
        if let Some(args) = call.get_mut("args") {
            if rectify_args(args, ex.tools.schemas.get(&name)) {
                log::info!("[Claude/Gemini] Rectified tool args for `{name}`");
            }
        }
    }
}

fn call_meta(parts: &[Value]) -> Vec<GeminiToolCallMeta> {
    parts
        .iter()
        .filter_map(|part| {
            let call = part.get("functionCall")?;
            Some(GeminiToolCallMeta::new(
                call.get("id")
                    .and_then(Value::as_str)
                    .filter(|id| !id.is_empty())
                    .map(str::to_string)
                    .or_else(|| Some(synthesize_id())),
                call.get("name").and_then(Value::as_str).unwrap_or_default(),
                call.get("args").cloned().unwrap_or_else(|| json!({})),
                signature_of(part),
            ))
        })
        .collect()
}

fn record(ex: &Exchange, parts: &[Value]) {
    if let (Some(store), Some(session)) = (&ex.route.gemini_shadow, &ex.route.session_id) {
        store.record_assistant_turn(
            ex.route.provider_id.clone(),
            session.clone(),
            json!({"role": "model", "parts": parts}),
            call_meta(parts),
        );
    }
}

fn items_from_parts(parts: &[Value], ex: &Exchange) -> Vec<Item> {
    let mut items = Vec::new();
    let mut thought = String::new();
    let mut text = String::new();
    for part in parts {
        if part.get("thought").and_then(Value::as_bool) == Some(true) {
            thought.push_str(part.get("text").and_then(Value::as_str).unwrap_or_default());
            continue;
        }
        if let Some(value) = part.get("text").and_then(Value::as_str) {
            text.push_str(value);
            continue;
        }
        if let Some(call) = part.get("functionCall") {
            let flat = call.get("name").and_then(Value::as_str).unwrap_or_default();
            let args = call.get("args").cloned().unwrap_or_else(|| json!({}));
            let (name, namespace, kind, arguments) =
                super::tools::restore_call(&ex.tools, flat, &common::canonical_args(&args));
            items.push(Item::Call {
                call_id: call
                    .get("id")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_string(),
                id: None,
                name,
                namespace,
                arguments,
                kind,
                signature: signature_of(part),
                ext: Ext::new(),
            });
        }
    }
    let mut leading = Vec::new();
    if !thought.is_empty() {
        leading.push(Item::Reasoning {
            id: None,
            text: thought,
            opaque: None,
        });
    }
    if !text.is_empty() {
        leading.push(Item::Message {
            role: Role::Assistant,
            parts: vec![Part::text(text)],
            ext: Ext::new(),
        });
    }
    leading.extend(items);
    leading
}

pub fn decode_reply(body: Value, ex: &Exchange) -> Result<Reply, ProxyError> {
    if body.get("error").is_some() {
        let mut reply = Reply::empty("", "");
        reply.status = Status::Failed(
            super::common_error(502, &body)
                .unwrap_or_else(|| IrError::new(502, "api_error", body.to_string())),
        );
        return Ok(reply);
    }
    let mut reply = Reply::empty(
        body.get("responseId")
            .and_then(Value::as_str)
            .unwrap_or_default(),
        body.get("modelVersion")
            .and_then(Value::as_str)
            .unwrap_or_default(),
    );
    if let Some(usage) = body.get("usageMetadata") {
        reply.usage = usage_from(usage);
    }
    if let Some(reason) = body
        .pointer("/promptFeedback/blockReason")
        .and_then(Value::as_str)
    {
        reply.items.push(Item::Message {
            role: Role::Assistant,
            parts: vec![Part::text(format!(
                "Request blocked by Gemini safety filters: {reason}"
            ))],
            ext: Ext::new(),
        });
        reply.stop = StopReason::Refusal;
        return Ok(reply);
    }
    let candidate = body
        .get("candidates")
        .and_then(Value::as_array)
        .and_then(|candidates| candidates.first())
        .ok_or_else(|| ProxyError::TransformError("No candidates in Gemini response".into()))?;
    let mut parts = candidate
        .pointer("/content/parts")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    prepare_parts(&mut parts, ex);
    reply.items = items_from_parts(&parts, ex);
    reply.stop = stop_from(
        candidate.get("finishReason").and_then(Value::as_str),
        reply.has_calls(),
        false,
    );
    if reply.stop.incomplete_reason().is_some() {
        reply.status = Status::Incomplete;
    }
    record(ex, &parts);
    Ok(reply)
}

pub fn encode_reply(_reply: &Reply, _ex: &Exchange) -> Result<Value, ProxyError> {
    Err(invalid(
        "Gemini clients are only served by Gemini upstreams",
    ))
}

pub fn encode_error(error: &IrError) -> Value {
    let status = match error.status {
        400 => "INVALID_ARGUMENT",
        401 => "UNAUTHENTICATED",
        403 => "PERMISSION_DENIED",
        404 => "NOT_FOUND",
        429 => "RESOURCE_EXHAUSTED",
        503 | 529 => "UNAVAILABLE",
        _ => "INTERNAL",
    };
    json!({"error": {"code": error.status, "message": error.message, "status": status}})
}

// ---------------------------------------------------------------- stream

pub struct StreamDecoder {
    ex: Exchange,
    started: bool,
    next: usize,
    text: Option<(usize, String)>,
    thought: Option<(usize, String)>,
    /// Whole parts seen so far, for the shadow (D-2).
    calls: Vec<Value>,
    text_signature: Option<String>,
    thought_signature: Option<String>,
    finish_reason: Option<String>,
    blocked: Option<String>,
    usage: Usage,
    finished: bool,
}

impl StreamDecoder {
    pub fn new(ex: &Exchange) -> Self {
        Self {
            ex: ex.clone(),
            started: false,
            next: 0,
            text: None,
            thought: None,
            calls: Vec::new(),
            text_signature: None,
            thought_signature: None,
            finish_reason: None,
            blocked: None,
            usage: Usage::default(),
            finished: false,
        }
    }

    fn merge_call(&mut self, mut part: Value, position: usize) {
        let incoming_id = part
            .pointer("/functionCall/id")
            .and_then(Value::as_str)
            .filter(|id| !id.is_empty())
            .map(str::to_string);
        let existing = match &incoming_id {
            Some(id) => self
                .calls
                .iter()
                .position(|call| {
                    call.pointer("/functionCall/id").and_then(Value::as_str) == Some(id)
                })
                .or_else(|| {
                    self.calls
                        .get(position)
                        .filter(|call| {
                            call.pointer("/functionCall/id")
                                .and_then(Value::as_str)
                                .is_some_and(is_synthesized)
                        })
                        .map(|_| position)
                }),
            None => self
                .calls
                .get(position)
                .filter(|call| {
                    call.pointer("/functionCall/id")
                        .and_then(Value::as_str)
                        .is_none_or(is_synthesized)
                })
                .map(|_| position),
        };
        if let Some(index) = existing {
            let previous = &self.calls[index];
            if incoming_id.is_none() {
                if let Some(id) = previous.pointer("/functionCall/id").cloned() {
                    part["functionCall"]["id"] = id;
                }
            }
            if signature_of(&part).is_none() {
                if let Some(signature) = signature_of(previous) {
                    part["thoughtSignature"] = json!(signature);
                }
            }
            self.calls[index] = part;
        } else {
            if part
                .pointer("/functionCall/id")
                .and_then(Value::as_str)
                .is_none_or(str::is_empty)
            {
                part["functionCall"]["id"] = json!(synthesize_id());
            }
            self.calls.push(part);
        }
    }

    fn start(&mut self, chunk: &Value, out: &mut Vec<Event>) {
        if self.started {
            return;
        }
        self.started = true;
        out.push(Event::Start {
            id: chunk
                .get("responseId")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string(),
            model: chunk
                .get("modelVersion")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string(),
            usage: chunk
                .get("usageMetadata")
                .map(usage_from)
                .map(|usage| Usage {
                    output: 0,
                    reasoning: 0,
                    ..usage
                })
                .unwrap_or_default(),
        });
    }

    fn delta(
        slot: &mut Option<(usize, String)>,
        next: &mut usize,
        incoming: &str,
        reasoning: bool,
        out: &mut Vec<Event>,
    ) {
        if incoming.is_empty() {
            return;
        }
        if slot.is_none() {
            let index = *next;
            *next += 1;
            out.push(Event::ItemStart {
                index,
                head: if reasoning {
                    Head::Reasoning { id: None }
                } else {
                    Head::Message {
                        role: Role::Assistant,
                    }
                },
            });
            *slot = Some((index, String::new()));
        }
        let (index, accumulated) = slot.as_mut().expect("slot");
        let cumulative = incoming.starts_with(accumulated.as_str()) && !accumulated.is_empty();
        let delta = if cumulative {
            incoming[accumulated.len()..].to_string()
        } else {
            incoming.to_string()
        };
        if delta.is_empty() {
            return;
        }
        accumulated.push_str(&delta);
        out.push(if reasoning {
            Event::ReasoningDelta {
                index: *index,
                text: delta,
            }
        } else {
            Event::TextDelta {
                index: *index,
                text: delta,
            }
        });
    }

    fn finish_with(&mut self, out: &mut Vec<Event>, status: Status) {
        if self.finished {
            return;
        }
        self.finished = true;
        self.start(&Value::Null, out);
        if let Some(blocked) = self.blocked.clone() {
            if self.text.is_none() {
                Self::delta(&mut self.text, &mut self.next, &blocked, false, out);
            }
        }
        let mut shadow_parts = Vec::new();
        if let Some((index, text)) = self.thought.take() {
            let mut part = json!({"text": text, "thought": true});
            if let Some(signature) = &self.thought_signature {
                part["thoughtSignature"] = json!(signature);
            }
            shadow_parts.push(part);
            out.push(Event::ItemDone {
                index,
                item: Item::Reasoning {
                    id: None,
                    text,
                    opaque: None,
                },
            });
        }
        if let Some((index, text)) = self.text.take() {
            if !text.is_empty() || self.text_signature.is_some() {
                let mut part = json!({"text": text});
                if let Some(signature) = &self.text_signature {
                    part["thoughtSignature"] = json!(signature);
                }
                shadow_parts.push(part);
            }
            out.push(Event::ItemDone {
                index,
                item: Item::Message {
                    role: Role::Assistant,
                    parts: vec![Part::text(text)],
                    ext: Ext::new(),
                },
            });
        }
        let mut calls = std::mem::take(&mut self.calls);
        prepare_parts(&mut calls, &self.ex);
        for item in items_from_parts(&calls, &self.ex) {
            if let Item::Call {
                call_id,
                name,
                namespace,
                kind,
                arguments,
                ..
            } = &item
            {
                let index = self.next;
                self.next += 1;
                out.push(Event::ItemStart {
                    index,
                    head: Head::Call {
                        call_id: call_id.clone(),
                        id: None,
                        name: name.clone(),
                        namespace: namespace.clone(),
                        kind: kind.clone(),
                    },
                });
                if arguments != "{}" {
                    out.push(Event::ArgsDelta {
                        index,
                        delta: arguments.clone(),
                    });
                }
                out.push(Event::ItemDone {
                    index,
                    item: item.clone(),
                });
            }
        }
        shadow_parts.extend(calls.iter().cloned());
        let has_calls = !calls.is_empty();
        if !matches!(status, Status::Failed(_)) {
            record(&self.ex, &shadow_parts);
        }
        let stop = stop_from(
            self.finish_reason.as_deref(),
            has_calls,
            self.blocked.is_some(),
        );
        let status = match status {
            Status::Completed if stop.incomplete_reason().is_some() => Status::Incomplete,
            other => other,
        };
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
            self.finish_with(out, Status::Completed);
            return;
        }
        let Some(chunk) = sse.json() else {
            return;
        };
        if chunk.get("error").is_some() {
            let error = super::common_error(502, &chunk)
                .unwrap_or_else(|| IrError::new(502, "api_error", chunk.to_string()));
            self.finished = true;
            out.push(Event::Finish {
                stop: StopReason::EndTurn,
                status: Status::Failed(error),
                usage: self.usage,
                stop_sequence: None,
            });
            return;
        }
        self.start(&chunk, out);
        if let Some(usage) = chunk.get("usageMetadata") {
            self.usage = usage_from(usage);
        }
        if let Some(reason) = chunk
            .pointer("/promptFeedback/blockReason")
            .and_then(Value::as_str)
        {
            self.blocked = Some(format!(
                "Request blocked by Gemini safety filters: {reason}"
            ));
        }
        let Some(candidate) = chunk
            .get("candidates")
            .and_then(Value::as_array)
            .and_then(|c| c.first())
        else {
            return;
        };
        if let Some(reason) = candidate.get("finishReason").and_then(Value::as_str) {
            self.finish_reason = Some(reason.to_string());
        }
        let parts = candidate
            .pointer("/content/parts")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let mut thought = String::new();
        let mut text = String::new();
        let mut call_position = 0;
        for part in parts {
            if part.get("functionCall").is_some() {
                self.merge_call(part, call_position);
                call_position += 1;
                continue;
            }
            let is_thought = part.get("thought").and_then(Value::as_bool) == Some(true);
            if let Some(signature) = signature_of(&part) {
                if is_thought {
                    self.thought_signature = Some(signature);
                } else {
                    self.text_signature = Some(signature);
                }
            }
            if let Some(value) = part.get("text").and_then(Value::as_str) {
                if is_thought {
                    thought.push_str(value);
                } else {
                    text.push_str(value);
                }
            }
        }
        if !thought.is_empty() {
            if let Some((index, done)) = self.text.as_ref().filter(|_| self.thought.is_none()) {
                // Thought after text starts no new block; keep order simple.
                let _ = (index, done);
            }
            Self::delta(&mut self.thought, &mut self.next, &thought, true, out);
        }
        if !text.is_empty() {
            Self::delta(&mut self.text, &mut self.next, &text, false, out);
        }
    }

    fn finish(&mut self, out: &mut Vec<Event>) {
        let produced = self.text.is_some()
            || self.thought.is_some()
            || !self.calls.is_empty()
            || self.blocked.is_some();
        if !produced && !self.finished {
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
        self.finish_with(out, Status::Completed);
    }

    fn finished(&self) -> bool {
        self.finished
    }
}

/// IR events → Gemini SSE (unused by current routes; kept so every format
/// pair is defined).
pub struct StreamEncoder {
    model: String,
    calls: Vec<Value>,
}

impl StreamEncoder {
    pub fn new(ex: &Exchange) -> Self {
        Self {
            model: ex.client_model.clone(),
            calls: Vec::new(),
        }
    }
}

impl Encoder for StreamEncoder {
    fn encode(&mut self, event: &Event, out: &mut String) {
        match event {
            Event::TextDelta { text, .. } => out.push_str(&sse_data(&json!({
                "candidates": [{"content": {"role": "model", "parts": [{"text": text}]}, "index": 0}],
                "modelVersion": self.model
            }))),
            Event::ReasoningDelta { text, .. } => out.push_str(&sse_data(&json!({
                "candidates": [{"content": {"role": "model", "parts": [{"text": text, "thought": true}]}, "index": 0}],
                "modelVersion": self.model
            }))),
            Event::ItemDone { item: item @ Item::Call { name, .. }, .. } => {
                let args = common::call_input(item).unwrap_or_else(|_| json!({}));
                self.calls.push(json!({"functionCall": {"name": name, "args": args}}));
            }
            Event::Finish { stop, usage, .. } => {
                let reason = match stop {
                    StopReason::MaxTokens => "MAX_TOKENS",
                    StopReason::Refusal | StopReason::ContentFilter => "SAFETY",
                    _ => "STOP",
                };
                out.push_str(&sse_data(&json!({
                    "candidates": [{"content": {"role": "model", "parts": std::mem::take(&mut self.calls)}, "finishReason": reason, "index": 0}],
                    "usageMetadata": {"promptTokenCount": usage.input, "candidatesTokenCount": usage.output, "totalTokenCount": usage.input + usage.output, "cachedContentTokenCount": usage.cache_read},
                    "modelVersion": self.model
                })));
            }
            _ => {}
        }
    }
}
