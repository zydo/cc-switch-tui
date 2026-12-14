//! The four wire formats, seen semantically.
//!
//! For each format this builds client requests and upstream replies for a
//! scenario, and reduces whatever crosses the wire (JSON or SSE, request or
//! response) to a format-independent summary. Matrix assertions compare
//! summaries, so one scenario definition covers every format pair.

use serde_json::{json, Value};

use crate::harness::{parse_sse, sse_data, sse_named, ClientReply, Seen};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Anthropic,
    Chat,
    Responses,
    Gemini,
}

pub const SYSTEM: &str = "Answer briefly.";
pub const PROMPT: &str = "What is the weather in Paris?";
pub const REPLY_TEXT: &str = "It is sunny in Paris.";
pub const REASONING: &str = "The user wants the weather.";
pub const TOOL: &str = "get_weather";
pub const TOOL_RESULT: &str = "sunny, 21C";
pub const PNG_B64: &str = "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";
pub const ERROR_MESSAGE: &str = "matrix rate limit reached";
pub const INPUT_TOKENS: u64 = 11;
pub const OUTPUT_TOKENS: u64 = 7;

pub fn tool_args() -> Value {
    json!({"city": "Paris"})
}

fn tool_schema() -> Value {
    json!({"type": "object", "properties": {"city": {"type": "string"}}, "required": ["city"]})
}

/// What the client asks for.
#[derive(Clone, Copy, Debug, Default)]
pub struct Ask {
    pub stream: bool,
    pub tools: bool,
    /// History already holds a tool call and its result.
    pub tool_history: bool,
    pub image: bool,
    pub reasoning: bool,
    /// Tool name to declare and call; empty means [`TOOL`].
    pub tool: &'static str,
}

impl Ask {
    pub fn tool(&self) -> &'static str {
        if self.tool.is_empty() {
            TOOL
        } else {
            self.tool
        }
    }
}

/// What the upstream answers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    Text,
    ToolCall,
    /// Two calls of the same tool in one reply (Paris, then Tokyo).
    ParallelToolCalls,
    ReasoningThenText,
    /// Reasoning, then one tool call: the turn a client later replays.
    ReasoningThenToolCall,
}

impl Answer {
    fn reasons(self) -> bool {
        matches!(
            self,
            Answer::ReasoningThenText | Answer::ReasoningThenToolCall
        )
    }
}

/// Opaque reasoning carriers each upstream format emits with its reasoning.
pub const ANTHROPIC_SIGNATURE: &str = "sig-matrix";
pub const RESPONSES_ENCRYPTED: &str = "enc-matrix";
pub const GEMINI_SIGNATURE: &str = "gsig-matrix";

/// The carrier an upstream of `format` must get back to continue its own
/// reasoning; Chat has none and gets the reasoning text instead.
pub fn own_reasoning_token(format: Format) -> Option<&'static str> {
    match format {
        Format::Anthropic => Some(ANTHROPIC_SIGNATURE),
        Format::Responses => Some(RESPONSES_ENCRYPTED),
        Format::Gemini => Some(GEMINI_SIGNATURE),
        Format::Chat => None,
    }
}

pub fn tool_args_2() -> Value {
    json!({"city": "Tokyo"})
}

/// (call id, args) of the calls an answer makes.
fn calls_of(answer: Answer) -> Vec<(&'static str, Value)> {
    match answer {
        Answer::ToolCall | Answer::ReasoningThenToolCall => vec![("call_up_1", tool_args())],
        Answer::ParallelToolCalls => vec![("call_up_1", tool_args()), ("call_up_2", tool_args_2())],
        _ => vec![],
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stop {
    End,
    Tool,
    Other,
}

/// A response as a client would understand it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Reply {
    pub text: String,
    pub reasoning: String,
    pub tool_calls: Vec<(String, Value)>,
    pub stop: Option<Stop>,
    pub input_tokens: Option<u64>,
    pub output_tokens: Option<u64>,
}

/// A request as an upstream would understand it.
#[derive(Clone, Debug, Default)]
pub struct Request {
    pub model: Option<String>,
    pub stream: bool,
    pub system: String,
    /// Plain text of every user turn, in order.
    pub user_texts: Vec<String>,
    pub tools: Vec<String>,
    /// (call id, tool name, args) of tool calls in history.
    pub history_calls: Vec<(String, String, Value)>,
    /// (call id, output text) of tool results in history.
    pub history_results: Vec<(String, String)>,
    pub images: usize,
    pub reasoning_requested: bool,
    /// Reasoning text replayed on assistant turns.
    pub history_reasoning: String,
    /// Opaque reasoning carriers replayed (signature / encrypted content).
    pub history_reasoning_tokens: Vec<String>,
}

// ---------------------------------------------------------------------------
// Client requests

pub fn client_request(format: Format, model: &str, ask: Ask) -> Value {
    match format {
        Format::Anthropic => anthropic_request(model, ask),
        Format::Chat => chat_request(model, ask),
        Format::Responses => responses_request(model, ask),
        Format::Gemini => gemini_request(ask),
    }
}

fn anthropic_request(model: &str, ask: Ask) -> Value {
    let mut user = vec![json!({"type": "text", "text": PROMPT})];
    if ask.image {
        user.push(json!({"type": "image", "source": {"type": "base64", "media_type": "image/png", "data": PNG_B64}}));
    }
    let mut messages = vec![json!({"role": "user", "content": user})];
    if ask.tool_history {
        messages.push(json!({"role": "assistant", "content": [
            {"type": "tool_use", "id": "toolu_matrix_1", "name": ask.tool(), "input": tool_args()}
        ]}));
        messages.push(json!({"role": "user", "content": [
            {"type": "tool_result", "tool_use_id": "toolu_matrix_1", "content": TOOL_RESULT}
        ]}));
    }
    let mut body = json!({
        "model": model,
        "max_tokens": 2048,
        "system": [{"type": "text", "text": SYSTEM}],
        "messages": messages,
        "stream": ask.stream,
    });
    if ask.tools || ask.tool_history {
        body["tools"] = json!([{"name": ask.tool(), "description": "Weather lookup", "input_schema": tool_schema()}]);
    }
    if ask.reasoning {
        body["thinking"] = json!({"type": "enabled", "budget_tokens": 1024});
    }
    body
}

fn chat_request(model: &str, ask: Ask) -> Value {
    let user = if ask.image {
        json!([
            {"type": "text", "text": PROMPT},
            {"type": "image_url", "image_url": {"url": format!("data:image/png;base64,{PNG_B64}")}}
        ])
    } else {
        json!(PROMPT)
    };
    let mut messages = vec![
        json!({"role": "system", "content": SYSTEM}),
        json!({"role": "user", "content": user}),
    ];
    if ask.tool_history {
        messages.push(
            json!({"role": "assistant", "content": null, "tool_calls": [{
                "id": "call_matrix_1", "type": "function",
                "function": {"name": ask.tool(), "arguments": tool_args().to_string()}
            }]}),
        );
    }
    if ask.tool_history {
        messages
            .push(json!({"role": "tool", "tool_call_id": "call_matrix_1", "content": TOOL_RESULT}));
    }
    let mut body =
        json!({"model": model, "messages": messages, "stream": ask.stream, "max_tokens": 2048});
    if ask.stream {
        body["stream_options"] = json!({"include_usage": true});
    }
    if ask.tools || ask.tool_history {
        body["tools"] = json!([{"type": "function", "function": {
            "name": ask.tool(), "description": "Weather lookup", "parameters": tool_schema()
        }}]);
    }
    if ask.reasoning {
        body["reasoning_effort"] = json!("medium");
    }
    body
}

fn responses_request(model: &str, ask: Ask) -> Value {
    let mut content = vec![json!({"type": "input_text", "text": PROMPT})];
    if ask.image {
        content.push(
            json!({"type": "input_image", "image_url": format!("data:image/png;base64,{PNG_B64}")}),
        );
    }
    let mut input = vec![json!({"type": "message", "role": "user", "content": content})];
    if ask.tool_history {
        input.push(json!({"type": "function_call", "call_id": "call_matrix_1", "name": ask.tool(), "arguments": tool_args().to_string()}));
        input.push(json!({"type": "function_call_output", "call_id": "call_matrix_1", "output": TOOL_RESULT}));
    }
    let mut body =
        json!({"model": model, "instructions": SYSTEM, "input": input, "stream": ask.stream});
    if ask.tools || ask.tool_history {
        body["tools"] = json!([{"type": "function", "name": ask.tool(), "description": "Weather lookup", "parameters": tool_schema()}]);
    }
    if ask.reasoning {
        body["reasoning"] = json!({"effort": "medium", "summary": "auto"});
    }
    body
}

fn gemini_request(ask: Ask) -> Value {
    let mut parts = vec![json!({"text": PROMPT})];
    if ask.image {
        parts.push(json!({"inlineData": {"mimeType": "image/png", "data": PNG_B64}}));
    }
    let mut contents = vec![json!({"role": "user", "parts": parts})];
    if ask.tool_history {
        contents.push(json!({"role": "model", "parts": [{"functionCall": {"name": ask.tool(), "args": tool_args()}}]}));
        contents.push(json!({"role": "user", "parts": [{"functionResponse": {"name": ask.tool(), "response": {"result": TOOL_RESULT}}}]}));
    }
    let mut body = json!({
        "contents": contents,
        "systemInstruction": {"parts": [{"text": SYSTEM}]},
        "generationConfig": {"maxOutputTokens": 2048},
    });
    if ask.tools || ask.tool_history {
        body["tools"] = json!([{"functionDeclarations": [{"name": ask.tool(), "description": "Weather lookup", "parameters": tool_schema()}]}]);
    }
    if ask.reasoning {
        body["generationConfig"]["thinkingConfig"] =
            json!({"includeThoughts": true, "thinkingBudget": 1024});
    }
    body
}

// ---------------------------------------------------------------------------
// Upstream replies: (non-streaming JSON, SSE)

pub fn upstream_reply(format: Format, model: &str, answer: Answer, tool: &str) -> (Value, String) {
    match format {
        Format::Anthropic => anthropic_reply(model, answer, tool),
        Format::Chat => chat_reply(model, answer, tool),
        Format::Responses => responses_reply(model, answer, tool),
        Format::Gemini => gemini_reply(model, answer, tool),
    }
}

fn anthropic_reply(model: &str, answer: Answer, tool: &str) -> (Value, String) {
    let mut content = Vec::new();
    let mut events = vec![json!({"type": "message_start", "message": {
        "id": "msg_matrix", "type": "message", "role": "assistant", "model": model,
        "content": [], "stop_reason": null, "usage": {"input_tokens": INPUT_TOKENS, "output_tokens": 0}
    }})];
    let mut index = 0;
    if answer.reasons() {
        content.push(
            json!({"type": "thinking", "thinking": REASONING, "signature": ANTHROPIC_SIGNATURE}),
        );
        events.push(json!({"type": "content_block_start", "index": index, "content_block": {"type": "thinking", "thinking": ""}}));
        events.push(json!({"type": "content_block_delta", "index": index, "delta": {"type": "thinking_delta", "thinking": REASONING}}));
        events.push(json!({"type": "content_block_delta", "index": index, "delta": {"type": "signature_delta", "signature": ANTHROPIC_SIGNATURE}}));
        events.push(json!({"type": "content_block_stop", "index": index}));
        index += 1;
    }
    let calls = calls_of(answer);
    let stop = if !calls.is_empty() {
        for (id, args) in &calls {
            let id = id.replace("call_", "toolu_");
            content.push(json!({"type": "tool_use", "id": id, "name": tool, "input": args}));
            events.push(json!({"type": "content_block_start", "index": index, "content_block": {"type": "tool_use", "id": id, "name": tool, "input": {}}}));
            let text = args.to_string();
            let (a, b) = text.split_at(text.len() / 2);
            events.push(json!({"type": "content_block_delta", "index": index, "delta": {"type": "input_json_delta", "partial_json": a}}));
            events.push(json!({"type": "content_block_delta", "index": index, "delta": {"type": "input_json_delta", "partial_json": b}}));
            events.push(json!({"type": "content_block_stop", "index": index}));
            index += 1;
        }
        "tool_use"
    } else {
        content.push(json!({"type": "text", "text": REPLY_TEXT}));
        events.push(json!({"type": "content_block_start", "index": index, "content_block": {"type": "text", "text": ""}}));
        let (a, b) = REPLY_TEXT.split_at(6);
        events.push(json!({"type": "content_block_delta", "index": index, "delta": {"type": "text_delta", "text": a}}));
        events.push(json!({"type": "content_block_delta", "index": index, "delta": {"type": "text_delta", "text": b}}));
        events.push(json!({"type": "content_block_stop", "index": index}));
        "end_turn"
    };
    events.push(json!({"type": "message_delta", "delta": {"stop_reason": stop, "stop_sequence": null}, "usage": {"output_tokens": OUTPUT_TOKENS}}));
    events.push(json!({"type": "message_stop"}));
    let body = json!({
        "id": "msg_matrix", "type": "message", "role": "assistant", "model": model,
        "content": content, "stop_reason": stop, "stop_sequence": null,
        "usage": {"input_tokens": INPUT_TOKENS, "output_tokens": OUTPUT_TOKENS}
    });
    (body, sse_named(&events))
}

fn chat_reply(model: &str, answer: Answer, tool: &str) -> (Value, String) {
    let chunk = |delta: Value, finish: Value| {
        json!({"id": "chatcmpl-matrix", "object": "chat.completion.chunk", "created": 1, "model": model,
               "choices": [{"index": 0, "delta": delta, "finish_reason": finish}]})
    };
    let mut message = json!({"role": "assistant", "content": null});
    let mut chunks = vec![chunk(
        json!({"role": "assistant", "content": ""}),
        Value::Null,
    )];
    if answer.reasons() {
        message["reasoning_content"] = json!(REASONING);
        chunks.push(chunk(json!({"reasoning_content": REASONING}), Value::Null));
    }
    let calls = calls_of(answer);
    let finish = if !calls.is_empty() {
        message["tool_calls"] = json!(calls
            .iter()
            .map(|(id, args)| json!({"id": id, "type": "function",
            "function": {"name": tool, "arguments": args.to_string()}}))
            .collect::<Vec<_>>());
        for (index, (id, args)) in calls.iter().enumerate() {
            chunks.push(chunk(
                json!({"tool_calls": [{"index": index, "id": id, "type": "function",
                "function": {"name": tool, "arguments": ""}}]}),
                Value::Null,
            ));
            let text = args.to_string();
            let (a, b) = text.split_at(text.len() / 2);
            for part in [a, b] {
                chunks.push(chunk(
                    json!({"tool_calls": [{"index": index, "function": {"arguments": part}}]}),
                    Value::Null,
                ));
            }
        }
        "tool_calls"
    } else {
        message["content"] = json!(REPLY_TEXT);
        let (a, b) = REPLY_TEXT.split_at(6);
        chunks.push(chunk(json!({"content": a}), Value::Null));
        chunks.push(chunk(json!({"content": b}), Value::Null));
        "stop"
    };
    chunks.push(chunk(json!({}), json!(finish)));
    let usage = json!({"prompt_tokens": INPUT_TOKENS, "completion_tokens": OUTPUT_TOKENS,
                       "total_tokens": INPUT_TOKENS + OUTPUT_TOKENS});
    chunks.push(
        json!({"id": "chatcmpl-matrix", "object": "chat.completion.chunk", "created": 1,
                       "model": model, "choices": [], "usage": usage}),
    );
    let body = json!({
        "id": "chatcmpl-matrix", "object": "chat.completion", "created": 1, "model": model,
        "choices": [{"index": 0, "message": message, "finish_reason": finish}],
        "usage": usage,
    });
    (body, sse_data(&chunks, true))
}

fn responses_reply(model: &str, answer: Answer, tool: &str) -> (Value, String) {
    let mut output = Vec::new();
    let mut events = Vec::new();
    let mut seq = 0;
    let mut push = |events: &mut Vec<Value>, mut event: Value| {
        event["sequence_number"] = json!(seq);
        seq += 1;
        events.push(event);
    };
    let base = |status: &str, output: Value| {
        json!({"id": "resp_matrix", "object": "response", "created_at": 1, "status": status,
               "model": model, "output": output})
    };
    push(
        &mut events,
        json!({"type": "response.created", "response": base("in_progress", json!([]))}),
    );
    let mut index = 0;
    if answer.reasons() {
        let item = json!({"type": "reasoning", "id": "rs_matrix",
            "summary": [{"type": "summary_text", "text": REASONING}],
            "encrypted_content": RESPONSES_ENCRYPTED});
        push(
            &mut events,
            json!({"type": "response.output_item.added", "output_index": index,
            "item": {"type": "reasoning", "id": "rs_matrix", "summary": []}}),
        );
        push(
            &mut events,
            json!({"type": "response.reasoning_summary_part.added", "item_id": "rs_matrix",
            "output_index": index, "summary_index": 0, "part": {"type": "summary_text", "text": ""}}),
        );
        push(
            &mut events,
            json!({"type": "response.reasoning_summary_text.delta", "item_id": "rs_matrix",
            "output_index": index, "summary_index": 0, "delta": REASONING}),
        );
        push(
            &mut events,
            json!({"type": "response.reasoning_summary_text.done", "item_id": "rs_matrix",
            "output_index": index, "summary_index": 0, "text": REASONING}),
        );
        push(
            &mut events,
            json!({"type": "response.reasoning_summary_part.done", "item_id": "rs_matrix",
            "output_index": index, "summary_index": 0, "part": {"type": "summary_text", "text": REASONING}}),
        );
        push(
            &mut events,
            json!({"type": "response.output_item.done", "output_index": index, "item": item}),
        );
        output.push(item);
        index += 1;
    }
    let calls = calls_of(answer);
    if !calls.is_empty() {
        for (id, args) in &calls {
            let item_id = id.replace("call_", "fc_");
            let item = json!({"type": "function_call", "id": item_id, "call_id": id, "name": tool,
                              "arguments": args.to_string(), "status": "completed"});
            push(
                &mut events,
                json!({"type": "response.output_item.added", "output_index": index,
                "item": {"type": "function_call", "id": item_id, "call_id": id, "name": tool,
                         "arguments": "", "status": "in_progress"}}),
            );
            let text = args.to_string();
            let (a, b) = text.split_at(text.len() / 2);
            for part in [a, b] {
                push(
                    &mut events,
                    json!({"type": "response.function_call_arguments.delta", "item_id": item_id,
                    "output_index": index, "delta": part}),
                );
            }
            push(
                &mut events,
                json!({"type": "response.function_call_arguments.done", "item_id": item_id,
                "output_index": index, "arguments": args.to_string()}),
            );
            push(
                &mut events,
                json!({"type": "response.output_item.done", "output_index": index, "item": item}),
            );
            output.push(item);
            index += 1;
        }
    } else {
        let part = json!({"type": "output_text", "text": REPLY_TEXT, "annotations": []});
        let item = json!({"type": "message", "id": "msg_matrix", "role": "assistant", "status": "completed", "content": [part]});
        push(
            &mut events,
            json!({"type": "response.output_item.added", "output_index": index,
            "item": {"type": "message", "id": "msg_matrix", "role": "assistant", "status": "in_progress", "content": []}}),
        );
        push(
            &mut events,
            json!({"type": "response.content_part.added", "item_id": "msg_matrix", "output_index": index,
            "content_index": 0, "part": {"type": "output_text", "text": "", "annotations": []}}),
        );
        let (a, b) = REPLY_TEXT.split_at(6);
        for delta in [a, b] {
            push(
                &mut events,
                json!({"type": "response.output_text.delta", "item_id": "msg_matrix",
                "output_index": index, "content_index": 0, "delta": delta}),
            );
        }
        push(
            &mut events,
            json!({"type": "response.output_text.done", "item_id": "msg_matrix",
            "output_index": index, "content_index": 0, "text": REPLY_TEXT}),
        );
        push(
            &mut events,
            json!({"type": "response.content_part.done", "item_id": "msg_matrix",
            "output_index": index, "content_index": 0, "part": part}),
        );
        push(
            &mut events,
            json!({"type": "response.output_item.done", "output_index": index, "item": item}),
        );
        output.push(item);
    }
    let mut done = base("completed", json!(output));
    done["usage"] = json!({"input_tokens": INPUT_TOKENS, "output_tokens": OUTPUT_TOKENS,
                           "total_tokens": INPUT_TOKENS + OUTPUT_TOKENS});
    push(
        &mut events,
        json!({"type": "response.completed", "response": done.clone()}),
    );
    (done, sse_named(&events))
}

fn gemini_reply(model: &str, answer: Answer, tool: &str) -> (Value, String) {
    let usage = json!({"promptTokenCount": INPUT_TOKENS, "candidatesTokenCount": OUTPUT_TOKENS,
                       "totalTokenCount": INPUT_TOKENS + OUTPUT_TOKENS});
    let chunk = |parts: Value, finish: Option<&str>, usage: Option<&Value>| {
        let mut candidate = json!({"index": 0, "content": {"role": "model", "parts": parts}});
        if let Some(finish) = finish {
            candidate["finishReason"] = json!(finish);
        }
        let mut body = json!({"candidates": [candidate], "modelVersion": model});
        if let Some(usage) = usage {
            body["usageMetadata"] = usage.clone();
        }
        body
    };
    let mut parts = Vec::new();
    let mut chunks = Vec::new();
    if answer.reasons() {
        parts.push(json!({"text": REASONING, "thought": true}));
        chunks.push(chunk(
            json!([{"text": REASONING, "thought": true}]),
            None,
            None,
        ));
    }
    let calls = calls_of(answer);
    if !calls.is_empty() {
        let calls: Vec<Value> = calls
            .iter()
            .enumerate()
            .map(|(index, (_, args))| {
                let mut part = json!({"functionCall": {"name": tool, "args": args}});
                // Gemini signs the first call of a thinking turn.
                if answer.reasons() && index == 0 {
                    part["thoughtSignature"] = json!(GEMINI_SIGNATURE);
                }
                part
            })
            .collect();
        parts.extend(calls.iter().cloned());
        chunks.push(chunk(json!(calls), Some("STOP"), Some(&usage)));
    } else {
        parts.push(json!({"text": REPLY_TEXT}));
        let (a, b) = REPLY_TEXT.split_at(6);
        chunks.push(chunk(json!([{"text": a}]), None, None));
        chunks.push(chunk(json!([{"text": b}]), Some("STOP"), Some(&usage)));
    }
    (
        chunk(json!(parts), Some("STOP"), Some(&usage)),
        sse_data(&chunks, false),
    )
}

/// Error body in each format's own shape, for HTTP 429.
pub fn upstream_error(format: Format) -> Value {
    match format {
        Format::Anthropic => {
            json!({"type": "error", "error": {"type": "rate_limit_error", "message": ERROR_MESSAGE}})
        }
        Format::Chat | Format::Responses => {
            json!({"error": {"message": ERROR_MESSAGE, "type": "rate_limit_exceeded", "code": "rate_limit_exceeded"}})
        }
        Format::Gemini => {
            json!({"error": {"code": 429, "message": ERROR_MESSAGE, "status": "RESOURCE_EXHAUSTED"}})
        }
    }
}

// ---------------------------------------------------------------------------
// Summaries of what crossed the wire

fn s(value: &Value) -> &str {
    value.as_str().unwrap_or_default()
}

fn args_value(value: &Value) -> Value {
    match value {
        Value::String(text) => serde_json::from_str(text).unwrap_or(Value::String(text.clone())),
        other => other.clone(),
    }
}

/// Reduce a client-facing response (JSON or SSE) in `format`.
pub fn client_reply(format: Format, reply: &ClientReply) -> Reply {
    let streamed = reply.content_type().contains("text/event-stream")
        || reply.body.trim_start().starts_with("event:")
        || reply.body.trim_start().starts_with("data:");
    if streamed {
        let events: Vec<Value> = parse_sse(&reply.body)
            .into_iter()
            .map(|(_, data)| data)
            .filter(|data| !data.is_null())
            .collect();
        match format {
            Format::Anthropic => anthropic_events(&events),
            Format::Chat => chat_events(&events),
            Format::Responses => responses_events(&events),
            Format::Gemini => gemini_events(&events),
        }
    } else {
        let body = reply.json();
        match format {
            Format::Anthropic => anthropic_body(&body),
            Format::Chat => chat_body(&body),
            Format::Responses => responses_body(&body),
            Format::Gemini => gemini_events(std::slice::from_ref(&body)),
        }
    }
}

fn anthropic_stop(value: &Value) -> Option<Stop> {
    value.as_str().map(|stop| match stop {
        "end_turn" | "stop_sequence" => Stop::End,
        "tool_use" => Stop::Tool,
        _ => Stop::Other,
    })
}

fn anthropic_body(body: &Value) -> Reply {
    let mut reply = Reply::default();
    for block in body["content"].as_array().into_iter().flatten() {
        match s(&block["type"]) {
            "text" => reply.text.push_str(s(&block["text"])),
            "thinking" => reply.reasoning.push_str(s(&block["thinking"])),
            "tool_use" => reply
                .tool_calls
                .push((s(&block["name"]).into(), block["input"].clone())),
            _ => {}
        }
    }
    reply.stop = anthropic_stop(&body["stop_reason"]);
    reply.input_tokens = body["usage"]["input_tokens"].as_u64();
    reply.output_tokens = body["usage"]["output_tokens"].as_u64();
    reply
}

fn anthropic_events(events: &[Value]) -> Reply {
    let mut reply = Reply::default();
    let mut tools: Vec<(u64, String, String)> = Vec::new();
    for event in events {
        match s(&event["type"]) {
            "message_start" => {
                reply.input_tokens = event["message"]["usage"]["input_tokens"].as_u64();
            }
            "content_block_start" if event["content_block"]["type"] == "tool_use" => tools.push((
                event["index"].as_u64().unwrap_or_default(),
                s(&event["content_block"]["name"]).into(),
                String::new(),
            )),
            "content_block_delta" => {
                let delta = &event["delta"];
                match s(&delta["type"]) {
                    "text_delta" => reply.text.push_str(s(&delta["text"])),
                    "thinking_delta" => reply.reasoning.push_str(s(&delta["thinking"])),
                    "input_json_delta" => {
                        let index = event["index"].as_u64().unwrap_or_default();
                        if let Some(tool) = tools.iter_mut().find(|tool| tool.0 == index) {
                            tool.2.push_str(s(&delta["partial_json"]));
                        }
                    }
                    _ => {}
                }
            }
            "message_delta" => {
                reply.stop = anthropic_stop(&event["delta"]["stop_reason"]);
                if let Some(input) = event["usage"]["input_tokens"].as_u64() {
                    reply.input_tokens = Some(input);
                }
                reply.output_tokens = event["usage"]["output_tokens"].as_u64();
            }
            _ => {}
        }
    }
    reply.tool_calls = tools
        .into_iter()
        .map(|(_, name, args)| (name, args_value(&Value::String(args))))
        .collect();
    reply
}

fn chat_stop(value: &Value) -> Option<Stop> {
    value.as_str().map(|stop| match stop {
        "stop" => Stop::End,
        "tool_calls" | "function_call" => Stop::Tool,
        _ => Stop::Other,
    })
}

fn chat_body(body: &Value) -> Reply {
    let choice = &body["choices"][0];
    let message = &choice["message"];
    let mut reply = Reply {
        text: s(&message["content"]).into(),
        reasoning: s(&message["reasoning_content"]).into(),
        stop: chat_stop(&choice["finish_reason"]),
        input_tokens: body["usage"]["prompt_tokens"].as_u64(),
        output_tokens: body["usage"]["completion_tokens"].as_u64(),
        ..Reply::default()
    };
    for call in message["tool_calls"].as_array().into_iter().flatten() {
        reply.tool_calls.push((
            s(&call["function"]["name"]).into(),
            args_value(&call["function"]["arguments"]),
        ));
    }
    reply
}

fn chat_events(events: &[Value]) -> Reply {
    let mut reply = Reply::default();
    let mut tools: Vec<(u64, String, String)> = Vec::new();
    for event in events {
        if let Some(usage) = event.get("usage").filter(|usage| !usage.is_null()) {
            reply.input_tokens = usage["prompt_tokens"].as_u64();
            reply.output_tokens = usage["completion_tokens"].as_u64();
        }
        let Some(choice) = event["choices"].get(0) else {
            continue;
        };
        let delta = &choice["delta"];
        reply.text.push_str(s(&delta["content"]));
        reply.reasoning.push_str(s(&delta["reasoning_content"]));
        reply.reasoning.push_str(s(&delta["reasoning"]));
        for call in delta["tool_calls"].as_array().into_iter().flatten() {
            let index = call["index"].as_u64().unwrap_or_default();
            if let Some(tool) = tools.iter_mut().find(|tool| tool.0 == index) {
                tool.2.push_str(s(&call["function"]["arguments"]));
            } else {
                tools.push((
                    index,
                    s(&call["function"]["name"]).into(),
                    s(&call["function"]["arguments"]).into(),
                ));
            }
        }
        if let Some(stop) = chat_stop(&choice["finish_reason"]) {
            reply.stop = Some(stop);
        }
    }
    reply.tool_calls = tools
        .into_iter()
        .map(|(_, name, args)| (name, args_value(&Value::String(args))))
        .collect();
    reply
}

fn responses_body(body: &Value) -> Reply {
    let mut reply = Reply {
        input_tokens: body["usage"]["input_tokens"].as_u64(),
        output_tokens: body["usage"]["output_tokens"].as_u64(),
        ..Reply::default()
    };
    for item in body["output"].as_array().into_iter().flatten() {
        match s(&item["type"]) {
            "message" => {
                for part in item["content"].as_array().into_iter().flatten() {
                    reply.text.push_str(s(&part["text"]));
                }
            }
            "reasoning" => {
                for part in item["summary"].as_array().into_iter().flatten() {
                    reply.reasoning.push_str(s(&part["text"]));
                }
                for part in item["content"].as_array().into_iter().flatten() {
                    reply.reasoning.push_str(s(&part["text"]));
                }
            }
            "function_call" => reply
                .tool_calls
                .push((s(&item["name"]).into(), args_value(&item["arguments"]))),
            _ => {}
        }
    }
    reply.stop = match s(&body["status"]) {
        "completed" if !reply.tool_calls.is_empty() => Some(Stop::Tool),
        "completed" => Some(Stop::End),
        "" => None,
        _ => Some(Stop::Other),
    };
    reply
}

fn responses_events(events: &[Value]) -> Reply {
    let completed = events
        .iter()
        .rev()
        .find(|event| event["type"] == "response.completed")
        .map(|event| event["response"].clone());
    let mut streamed = Reply::default();
    let mut calls: Vec<(String, String, String)> = Vec::new();
    for event in events {
        match s(&event["type"]) {
            "response.output_text.delta" => streamed.text.push_str(s(&event["delta"])),
            "response.reasoning_summary_text.delta" | "response.reasoning_text.delta" => {
                streamed.reasoning.push_str(s(&event["delta"]))
            }
            "response.output_item.added" if event["item"]["type"] == "function_call" => {
                calls.push((
                    s(&event["item"]["id"]).into(),
                    s(&event["item"]["name"]).into(),
                    String::new(),
                ))
            }
            "response.function_call_arguments.delta" => {
                let id = s(&event["item_id"]);
                if let Some(call) = calls.iter_mut().find(|call| call.0 == id) {
                    call.2.push_str(s(&event["delta"]));
                } else if let Some(call) = calls.last_mut() {
                    call.2.push_str(s(&event["delta"]));
                }
            }
            _ => {}
        }
    }
    streamed.tool_calls = calls
        .into_iter()
        .map(|(_, name, args)| (name, args_value(&Value::String(args))))
        .collect();
    // Streamed deltas are what a client renders; the terminal event supplies
    // status and usage, and must agree with the deltas.
    if let Some(done) = completed {
        let terminal = responses_body(&done);
        if streamed.text.is_empty() {
            streamed.text = terminal.text.clone();
        }
        if streamed.tool_calls.is_empty() {
            streamed.tool_calls = terminal.tool_calls.clone();
        }
        if streamed.reasoning.is_empty() {
            streamed.reasoning = terminal.reasoning.clone();
        }
        streamed.stop = terminal.stop;
        streamed.input_tokens = terminal.input_tokens;
        streamed.output_tokens = terminal.output_tokens;
        if streamed.stop == Some(Stop::End) && !streamed.tool_calls.is_empty() {
            streamed.stop = Some(Stop::Tool);
        }
    }
    streamed
}

fn gemini_events(events: &[Value]) -> Reply {
    let mut reply = Reply::default();
    for event in events {
        let candidate = &event["candidates"][0];
        for part in candidate["content"]["parts"]
            .as_array()
            .into_iter()
            .flatten()
        {
            if let Some(call) = part.get("functionCall") {
                reply
                    .tool_calls
                    .push((s(&call["name"]).into(), call["args"].clone()));
            } else if part["thought"] == true {
                reply.reasoning.push_str(s(&part["text"]));
            } else {
                reply.text.push_str(s(&part["text"]));
            }
        }
        if let Some(finish) = candidate["finishReason"].as_str() {
            reply.stop = Some(match finish {
                "STOP" if !reply.tool_calls.is_empty() => Stop::Tool,
                "STOP" => Stop::End,
                _ => Stop::Other,
            });
        }
        if let Some(usage) = event.get("usageMetadata") {
            reply.input_tokens = usage["promptTokenCount"].as_u64();
            reply.output_tokens = usage["candidatesTokenCount"].as_u64();
        }
    }
    if reply.stop == Some(Stop::End) && !reply.tool_calls.is_empty() {
        reply.stop = Some(Stop::Tool);
    }
    reply
}

/// Reduce a request the upstream received in `format`.
pub fn upstream_request(format: Format, seen: &Seen) -> Request {
    let body = &seen.body;
    match format {
        Format::Anthropic => anthropic_seen(body),
        Format::Chat => chat_seen(body),
        Format::Responses => responses_seen(body),
        Format::Gemini => gemini_seen(seen),
    }
}

fn text_of(content: &Value) -> (String, usize) {
    match content {
        Value::String(text) => (text.clone(), 0),
        Value::Array(parts) => {
            let mut text = String::new();
            let mut images = 0;
            for part in parts {
                match s(&part["type"]) {
                    "text" | "input_text" | "output_text" => text.push_str(s(&part["text"])),
                    "image" | "image_url" | "input_image" => images += 1,
                    _ => {}
                }
            }
            (text, images)
        }
        _ => (String::new(), 0),
    }
}

fn anthropic_seen(body: &Value) -> Request {
    let mut request = Request {
        model: body["model"].as_str().map(str::to_string),
        stream: body["stream"] == true,
        system: match &body["system"] {
            Value::String(text) => text.clone(),
            other => text_of(other).0,
        },
        tools: names(&body["tools"], "/name"),
        reasoning_requested: body
            .get("thinking")
            .is_some_and(|thinking| thinking["type"] != "disabled"),
        ..Request::default()
    };
    for message in body["messages"].as_array().into_iter().flatten() {
        let content = &message["content"];
        for block in content.as_array().into_iter().flatten() {
            match s(&block["type"]) {
                "thinking" | "redacted_thinking" => {
                    request.history_reasoning.push_str(s(&block["thinking"]));
                    for key in ["signature", "data"] {
                        if let Some(token) = block[key].as_str() {
                            request.history_reasoning_tokens.push(token.into());
                        }
                    }
                }
                "tool_use" => request.history_calls.push((
                    s(&block["id"]).into(),
                    s(&block["name"]).into(),
                    block["input"].clone(),
                )),
                "tool_result" => request.history_results.push((
                    s(&block["tool_use_id"]).into(),
                    match &block["content"] {
                        Value::String(text) => text.clone(),
                        other => text_of(other).0,
                    },
                )),
                _ => {}
            }
        }
        if message["role"] == "user" {
            let (text, images) = text_of(content);
            request.images += images;
            if !text.is_empty() {
                request.user_texts.push(text);
            }
        }
    }
    request
}

fn chat_seen(body: &Value) -> Request {
    let mut request = Request {
        model: body["model"].as_str().map(str::to_string),
        stream: body["stream"] == true,
        tools: names(&body["tools"], "/function/name"),
        reasoning_requested: body.get("reasoning_effort").is_some()
            || body.get("reasoning").is_some()
            || body.get("thinking").is_some(),
        ..Request::default()
    };
    for message in body["messages"].as_array().into_iter().flatten() {
        let (text, images) = text_of(&message["content"]);
        match s(&message["role"]) {
            "system" | "developer" => request.system.push_str(&text),
            "user" => {
                request.images += images;
                if !text.is_empty() {
                    request.user_texts.push(text);
                }
            }
            "tool" => request
                .history_results
                .push((s(&message["tool_call_id"]).into(), text)),
            "assistant" => {
                request
                    .history_reasoning
                    .push_str(s(&message["reasoning_content"]));
                request.history_reasoning.push_str(s(&message["reasoning"]));
                for call in message["tool_calls"].as_array().into_iter().flatten() {
                    request.history_calls.push((
                        s(&call["id"]).into(),
                        s(&call["function"]["name"]).into(),
                        args_value(&call["function"]["arguments"]),
                    ));
                }
            }
            _ => {}
        }
    }
    request
}

fn responses_seen(body: &Value) -> Request {
    let mut request = Request {
        model: body["model"].as_str().map(str::to_string),
        stream: body["stream"] == true,
        system: s(&body["instructions"]).into(),
        tools: names(&body["tools"], "/name"),
        reasoning_requested: body.get("reasoning").is_some_and(|value| !value.is_null()),
        ..Request::default()
    };
    match &body["input"] {
        Value::String(text) => request.user_texts.push(text.clone()),
        Value::Array(items) => {
            for item in items {
                let kind = s(&item["type"]);
                match kind {
                    "reasoning" => {
                        for part in item["summary"].as_array().into_iter().flatten() {
                            request.history_reasoning.push_str(s(&part["text"]));
                        }
                        for part in item["content"].as_array().into_iter().flatten() {
                            request.history_reasoning.push_str(s(&part["text"]));
                        }
                        if let Some(token) = item["encrypted_content"].as_str() {
                            request.history_reasoning_tokens.push(token.into());
                        }
                    }
                    "function_call" => request.history_calls.push((
                        s(&item["call_id"]).into(),
                        s(&item["name"]).into(),
                        args_value(&item["arguments"]),
                    )),
                    "function_call_output" => request.history_results.push((
                        s(&item["call_id"]).into(),
                        match &item["output"] {
                            Value::String(text) => text.clone(),
                            other => text_of(other).0,
                        },
                    )),
                    "message" | "" => {
                        let (text, images) = text_of(&item["content"]);
                        match s(&item["role"]) {
                            "user" => {
                                request.images += images;
                                if !text.is_empty() {
                                    request.user_texts.push(text);
                                }
                            }
                            "system" | "developer" => request.system.push_str(&text),
                            _ => {}
                        }
                    }
                    _ => {}
                }
            }
        }
        _ => {}
    }
    request
}

fn gemini_seen(seen: &Seen) -> Request {
    let body = &seen.body;
    let model = seen
        .path
        .rsplit_once("/models/")
        .map(|(_, rest)| rest.split(':').next().unwrap_or_default().to_string());
    let mut request = Request {
        model,
        stream: seen.path.contains("streamGenerateContent"),
        system: body["systemInstruction"]["parts"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|part| s(&part["text"]).to_string())
            .collect(),
        reasoning_requested: body["generationConfig"].get("thinkingConfig").is_some(),
        ..Request::default()
    };
    for tool in body["tools"].as_array().into_iter().flatten() {
        request
            .tools
            .extend(names(&tool["functionDeclarations"], "/name"));
    }
    for content in body["contents"].as_array().into_iter().flatten() {
        let mut text = String::new();
        for part in content["parts"].as_array().into_iter().flatten() {
            if let Some(token) = part["thoughtSignature"].as_str() {
                request.history_reasoning_tokens.push(token.into());
            }
            if part["thought"] == true {
                request.history_reasoning.push_str(s(&part["text"]));
                continue;
            }
            if let Some(call) = part.get("functionCall") {
                request.history_calls.push((
                    s(&call["id"]).into(),
                    s(&call["name"]).into(),
                    call["args"].clone(),
                ));
            } else if let Some(response) = part.get("functionResponse") {
                let output = &response["response"];
                let output = output
                    .get("result")
                    .or_else(|| output.get("output"))
                    .or_else(|| output.get("content"))
                    .unwrap_or(output);
                request.history_results.push((
                    s(&response["name"]).into(),
                    match output {
                        Value::String(text) => text.clone(),
                        other => other.to_string(),
                    },
                ));
            } else if part.get("inlineData").is_some() || part.get("fileData").is_some() {
                request.images += 1;
            } else {
                text.push_str(s(&part["text"]));
            }
        }
        if content["role"] == "user" && !text.is_empty() {
            request.user_texts.push(text);
        }
    }
    request
}

fn names(list: &Value, pointer: &str) -> Vec<String> {
    list.as_array()
        .into_iter()
        .flatten()
        .filter_map(|item| item.pointer(pointer).and_then(Value::as_str))
        .map(str::to_string)
        .collect()
}

/// Error message as a client of `format` would read it.
pub fn client_error_message(format: Format, reply: &ClientReply) -> String {
    let body: Value =
        serde_json::from_str(&reply.body).unwrap_or(Value::String(reply.body.clone()));
    let message = match format {
        Format::Anthropic => body["error"]["message"].clone(),
        Format::Chat | Format::Responses | Format::Gemini => body["error"]["message"].clone(),
    };
    match message {
        Value::String(text) => text,
        _ => reply.body.clone(),
    }
}

// ---------------------------------------------------------------------------
// Follow-up turns: replay what the client received, as that client would

/// The next request after `first_reply` answered `first_request` with a tool
/// call: the client appends the assistant turn exactly as it received it
/// (reassembled from SSE when streamed) and the tool's result.
pub fn followup(format: Format, first_request: &Value, first_reply: &ClientReply) -> Value {
    let streamed = first_reply.content_type().contains("text/event-stream");
    let events: Vec<Value> = if streamed {
        parse_sse(&first_reply.body)
            .into_iter()
            .map(|(_, data)| data)
            .filter(|data| !data.is_null())
            .collect()
    } else {
        Vec::new()
    };
    let mut body = first_request.clone();
    body["stream"] = json!(false);
    match format {
        Format::Anthropic => {
            let content = if streamed {
                anthropic_blocks_from_events(&events)
            } else {
                first_reply.json()["content"]
                    .as_array()
                    .cloned()
                    .unwrap_or_default()
            };
            let call_id = content
                .iter()
                .find(|block| block["type"] == "tool_use")
                .map(|block| s(&block["id"]).to_string())
                .expect("first turn made a tool call");
            let messages = body["messages"].as_array_mut().unwrap();
            messages.push(json!({"role": "assistant", "content": content}));
            messages.push(json!({"role": "user", "content": [
                {"type": "tool_result", "tool_use_id": call_id, "content": TOOL_RESULT}
            ]}));
        }
        Format::Responses => {
            let items: Vec<Value> = if streamed {
                events
                    .iter()
                    .filter(|event| event["type"] == "response.output_item.done")
                    .map(|event| event["item"].clone())
                    .collect()
            } else {
                first_reply.json()["output"]
                    .as_array()
                    .cloned()
                    .unwrap_or_default()
            };
            let call_id = items
                .iter()
                .find(|item| item["type"] == "function_call")
                .map(|item| s(&item["call_id"]).to_string())
                .expect("first turn made a tool call");
            let input = body["input"].as_array_mut().unwrap();
            input.extend(items);
            input.push(
                json!({"type": "function_call_output", "call_id": call_id, "output": TOOL_RESULT}),
            );
        }
        Format::Chat => {
            let message = if streamed {
                chat_message_from_events(&events)
            } else {
                first_reply.json()["choices"][0]["message"].clone()
            };
            let call_id = s(&message["tool_calls"][0]["id"]).to_string();
            assert!(
                !call_id.is_empty(),
                "first turn made a tool call: {message}"
            );
            let messages = body["messages"].as_array_mut().unwrap();
            messages.push(message);
            messages.push(json!({"role": "tool", "tool_call_id": call_id, "content": TOOL_RESULT}));
        }
        Format::Gemini => {
            let parts: Vec<Value> = if streamed {
                events
                    .iter()
                    .flat_map(|event| {
                        event["candidates"][0]["content"]["parts"]
                            .as_array()
                            .cloned()
                            .unwrap_or_default()
                    })
                    .collect()
            } else {
                first_reply.json()["candidates"][0]["content"]["parts"]
                    .as_array()
                    .cloned()
                    .unwrap_or_default()
            };
            let name = parts
                .iter()
                .find_map(|part| part["functionCall"]["name"].as_str())
                .expect("first turn made a tool call")
                .to_string();
            let contents = body["contents"].as_array_mut().unwrap();
            contents.push(json!({"role": "model", "parts": parts}));
            contents.push(json!({"role": "user", "parts": [
                {"functionResponse": {"name": name, "response": {"result": TOOL_RESULT}}}
            ]}));
        }
    }
    body
}

fn anthropic_blocks_from_events(events: &[Value]) -> Vec<Value> {
    let mut blocks: Vec<(u64, Value, String)> = Vec::new();
    for event in events {
        let index = event["index"].as_u64().unwrap_or_default();
        match s(&event["type"]) {
            "content_block_start" => {
                blocks.push((index, event["content_block"].clone(), String::new()))
            }
            "content_block_delta" => {
                let Some((_, block, json_text)) = blocks.iter_mut().find(|b| b.0 == index) else {
                    continue;
                };
                let delta = &event["delta"];
                match s(&delta["type"]) {
                    "text_delta" => {
                        let text = format!("{}{}", s(&block["text"]), s(&delta["text"]));
                        block["text"] = json!(text);
                    }
                    "thinking_delta" => {
                        let text = format!("{}{}", s(&block["thinking"]), s(&delta["thinking"]));
                        block["thinking"] = json!(text);
                    }
                    "signature_delta" => block["signature"] = delta["signature"].clone(),
                    "input_json_delta" => json_text.push_str(s(&delta["partial_json"])),
                    _ => {}
                }
            }
            _ => {}
        }
    }
    blocks
        .into_iter()
        .map(|(_, mut block, json_text)| {
            if block["type"] == "tool_use" && !json_text.is_empty() {
                block["input"] = serde_json::from_str(&json_text).unwrap_or(json!({}));
            }
            block
        })
        .collect()
}

fn chat_message_from_events(events: &[Value]) -> Value {
    let mut content = String::new();
    let mut reasoning = String::new();
    let mut calls: Vec<(u64, String, String, String)> = Vec::new();
    for event in events {
        let Some(choice) = event["choices"].get(0) else {
            continue;
        };
        let delta = &choice["delta"];
        content.push_str(s(&delta["content"]));
        reasoning.push_str(s(&delta["reasoning_content"]));
        for call in delta["tool_calls"].as_array().into_iter().flatten() {
            let index = call["index"].as_u64().unwrap_or_default();
            if let Some(existing) = calls.iter_mut().find(|c| c.0 == index) {
                existing.3.push_str(s(&call["function"]["arguments"]));
            } else {
                calls.push((
                    index,
                    s(&call["id"]).into(),
                    s(&call["function"]["name"]).into(),
                    s(&call["function"]["arguments"]).into(),
                ));
            }
        }
    }
    let mut message = json!({
        "role": "assistant",
        "content": if content.is_empty() { Value::Null } else { json!(content) },
        "tool_calls": calls.iter().map(|(_, id, name, args)| json!({
            "id": id, "type": "function", "function": {"name": name, "arguments": args}
        })).collect::<Vec<_>>(),
    });
    if !reasoning.is_empty() {
        message["reasoning_content"] = json!(reasoning);
    }
    message
}
