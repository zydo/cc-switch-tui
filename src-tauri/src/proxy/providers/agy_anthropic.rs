//! OpenAI Chat (Antigravity client) ↔ Anthropic Messages (upstream).
use crate::proxy::error::ProxyError;
use bytes::Bytes;
use futures::{Stream, StreamExt};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

fn invalid() -> ProxyError {
    ProxyError::TransformError(
        crate::t!(
            "Unsupported or malformed Antigravity chat request",
            "Antigravity 聊天请求格式无效或不受支持"
        )
        .into(),
    )
}

fn content_blocks(value: &Value) -> Result<Vec<Value>, ProxyError> {
    if value.is_null() {
        return Ok(vec![]);
    }
    if let Some(text) = value.as_str() {
        return Ok(if text.is_empty() {
            vec![]
        } else {
            vec![json!({"type":"text","text":text})]
        });
    }
    value
        .as_array()
        .ok_or_else(invalid)?
        .iter()
        .map(|part| match part["type"].as_str() {
            Some("text") => {
                Ok(json!({"type":"text","text":part["text"].as_str().ok_or_else(invalid)?}))
            }
            Some("image_url") => {
                let url = part
                    .pointer("/image_url/url")
                    .and_then(Value::as_str)
                    .ok_or_else(invalid)?;
                let source = if let Some(data) = url.strip_prefix("data:") {
                    let (media, encoded) = data.split_once(";base64,").ok_or_else(invalid)?;
                    json!({"type":"base64","media_type":media,"data":encoded})
                } else {
                    json!({"type":"url","url":url})
                };
                Ok(json!({"type":"image","source":source}))
            }
            _ => Err(invalid()),
        })
        .collect()
}

pub fn request(body: Value) -> Result<Value, ProxyError> {
    let mut system = vec![];
    let mut messages: Vec<Value> = vec![];
    for message in body["messages"].as_array().ok_or_else(invalid)? {
        let role = message["role"].as_str().ok_or_else(invalid)?;
        let mut content = content_blocks(&message["content"])?;
        if matches!(role, "system" | "developer") {
            system.extend(content);
            continue;
        }
        let role = match role {
            "tool" => {
                content = vec![
                    json!({"type":"tool_result","tool_use_id":message["tool_call_id"].as_str().ok_or_else(invalid)?,"content":content}),
                ];
                "user"
            }
            "user" | "assistant" => role,
            _ => return Err(invalid()),
        };
        if let Some(calls) = message.get("tool_calls") {
            if role != "assistant" {
                return Err(invalid());
            }
            for call in calls.as_array().ok_or_else(invalid)? {
                let args: Value = serde_json::from_str(
                    call.pointer("/function/arguments")
                        .and_then(Value::as_str)
                        .ok_or_else(invalid)?,
                )
                .map_err(|_| invalid())?;
                if !args.is_object() {
                    return Err(invalid());
                }
                content.push(json!({"type":"tool_use","id":call["id"].as_str().ok_or_else(invalid)?,"name":call.pointer("/function/name").and_then(Value::as_str).ok_or_else(invalid)?,"input":args}));
            }
        }
        if content.is_empty() {
            continue;
        }
        if let Some(last) = messages.last_mut().filter(|last| last["role"] == role) {
            last["content"]
                .as_array_mut()
                .ok_or_else(invalid)?
                .extend(content);
        } else {
            messages.push(json!({"role":role,"content":content}));
        }
    }
    let mut result = json!({"model":body["model"].as_str().ok_or_else(invalid)?,"messages":messages,"max_tokens":body.get("max_completion_tokens").or_else(||body.get("max_tokens")).and_then(Value::as_u64).filter(|n|*n>0).unwrap_or(8192),"stream":body["stream"].as_bool().unwrap_or(false)});
    if !system.is_empty() {
        result["system"] = json!(system);
    }
    for field in ["temperature", "top_p"] {
        if let Some(value) = body.get(field) {
            result[field] = value.clone();
        }
    }
    if let Some(stop) = body.get("stop").filter(|v| !v.is_null()) {
        result["stop_sequences"] = if stop.is_string() {
            json!([stop])
        } else {
            stop.clone()
        };
    }
    if let Some(tools) = body.get("tools") {
        result["tools"]=Value::Array(tools.as_array().ok_or_else(invalid)?.iter().map(|tool| {
            if tool["type"]!="function" {return Err(invalid());}
            let f=&tool["function"];
            let mut t=json!({"name":f["name"].as_str().ok_or_else(invalid)?,"input_schema":f.get("parameters").cloned().unwrap_or_else(||json!({"type":"object","properties":{}}))});
            if let Some(d)=f.get("description"){t["description"]=d.clone();} Ok(t)
        }).collect::<Result<_,ProxyError>>()?);
    }
    if result.get("tools").is_some() {
        let mut choice = match body.get("tool_choice") {
            Some(Value::String(s)) if s == "required" => json!({"type":"any"}),
            Some(Value::String(s)) if s == "none" => json!({"type":"none"}),
            Some(Value::Object(_)) => {
                json!({"type":"tool","name":body.pointer("/tool_choice/function/name").and_then(Value::as_str).ok_or_else(invalid)?})
            }
            _ => json!({"type":"auto"}),
        };
        if body["parallel_tool_calls"] == false {
            choice["disable_parallel_tool_use"] = json!(true);
        }
        result["tool_choice"] = choice;
    }
    apply_reasoning(&body, &mut result)?;
    Ok(result)
}

/// The client's `reasoning_effort` (set from agy's effort variants) becomes
/// Anthropic thinking under the same rules as Codex. Chat history carries no
/// thinking signature, so a tool-result continuation runs with thinking off.
fn apply_reasoning(body: &Value, result: &mut Value) -> Result<(), ProxyError> {
    use super::transform_codex_anthropic::{
        apply_reasoning_effort, disable_thinking_for_forced_tool, trailing_turn_supports_thinking,
    };
    let model = result["model"].as_str().unwrap_or_default().to_string();
    let max_tokens = result["max_tokens"].as_u64().unwrap_or(8192);
    let history_is_valid = result["messages"]
        .as_array()
        .is_some_and(|messages| trailing_turn_supports_thinking(messages));
    let effort = body.get("reasoning_effort").and_then(Value::as_str);
    let mut thinking =
        apply_reasoning_effort(result, &model, effort, max_tokens, history_is_valid)?;
    let forced = matches!(
        result.pointer("/tool_choice/type").and_then(Value::as_str),
        Some("any" | "tool")
    );
    if thinking && forced {
        disable_thinking_for_forced_tool(result, &model)?;
        thinking = false;
    }
    if thinking {
        // Anthropic rejects sampling parameters while thinking is on.
        if let Some(object) = result.as_object_mut() {
            object.remove("temperature");
            object.remove("top_p");
        }
    }
    Ok(())
}

fn finish_reason(reason: &str) -> &'static str {
    match reason {
        "tool_use" => "tool_calls",
        "max_tokens" => "length",
        _ => "stop",
    }
}
fn usage(value: &Value) -> Value {
    let fresh = value["input_tokens"].as_u64().unwrap_or(0);
    let cached = value["cache_read_input_tokens"].as_u64().unwrap_or(0);
    let written = value["cache_creation_input_tokens"].as_u64().unwrap_or(0);
    let input = fresh.saturating_add(cached).saturating_add(written);
    let output = value["output_tokens"].as_u64().unwrap_or(0);
    json!({"prompt_tokens":input,"completion_tokens":output,"total_tokens":input.saturating_add(output),"prompt_tokens_details":{"cached_tokens":cached},"cache_creation_input_tokens":written})
}
pub fn response(body: Value) -> Result<Value, ProxyError> {
    let mut text = String::new();
    let mut thinking = String::new();
    let mut calls = vec![];
    for block in body["content"].as_array().ok_or_else(invalid)? {
        match block["type"].as_str() {
            Some("text")=>text.push_str(block["text"].as_str().unwrap_or_default()),
            Some("thinking")=>thinking.push_str(block["thinking"].as_str().unwrap_or_default()),
            Some("tool_use")=>calls.push(json!({"id":block["id"],"type":"function","function":{"name":block["name"],"arguments":serde_json::to_string(&block["input"]).map_err(|_|invalid())?}})),
            _=>{},
        }
    }
    let mut message = json!({"role":"assistant","content":text});
    if !calls.is_empty() {
        message["tool_calls"] = json!(calls);
    }
    if !thinking.is_empty() {
        message["reasoning_content"] = json!(thinking);
    }
    Ok(
        json!({"id":body["id"],"object":"chat.completion","created":0,"model":body["model"],"choices":[{"index":0,"message":message,"finish_reason":finish_reason(body["stop_reason"].as_str().unwrap_or("end_turn"))}],"usage":usage(&body["usage"])}),
    )
}

#[derive(Default)]
struct ChatStream {
    id: String,
    model: String,
    tools: BTreeMap<u64, usize>,
    tool_arguments_seen: BTreeSet<u64>,
    usage: Value,
    stopped: bool,
    error_message: Option<String>,
}
impl ChatStream {
    fn chunk(&self, delta: Value, finish: Value) -> Value {
        json!({"id":self.id,"object":"chat.completion.chunk","created":0,"model":self.model,"choices":[{"index":0,"delta":delta,"finish_reason":finish}]})
    }
    fn event(&mut self, event: Value) -> Result<Vec<Value>, std::io::Error> {
        let mut out = vec![];
        match event["type"].as_str() {
            Some("message_start") => {
                self.id = event["message"]["id"]
                    .as_str()
                    .unwrap_or("agy-message")
                    .into();
                self.model = event["message"]["model"]
                    .as_str()
                    .unwrap_or_default()
                    .into();
                self.usage = event["message"]["usage"].clone();
                out.push(self.chunk(json!({"role":"assistant","content":""}), Value::Null));
            }
            Some("content_block_start") => {
                let block = &event["content_block"];
                let index = event["index"].as_u64().unwrap_or(0);
                match block["type"].as_str() {
                    Some("tool_use") => {
                        let n = self.tools.len();
                        self.tools.insert(index, n);
                        let initial = block
                            .get("input")
                            .filter(|v| v.as_object().is_some_and(|m| !m.is_empty()))
                            .map(Value::to_string)
                            .unwrap_or_default();
                        if !initial.is_empty() {
                            self.tool_arguments_seen.insert(index);
                        }
                        out.push(self.chunk(json!({"tool_calls":[{"index":n,"id":block["id"],"type":"function","function":{"name":block["name"],"arguments":initial}}]}),Value::Null));
                    }
                    Some("text") if block["text"].as_str().is_some_and(|t| !t.is_empty()) => {
                        out.push(self.chunk(json!({"content":block["text"]}), Value::Null))
                    }
                    _ => {}
                }
            }
            Some("content_block_delta") => {
                let delta = &event["delta"];
                let payload = match delta["type"].as_str() {
                    Some("text_delta") => Some(json!({"content":delta["text"]})),
                    Some("thinking_delta") => Some(json!({"reasoning_content":delta["thinking"]})),
                    Some("input_json_delta") => {
                        let index = event["index"].as_u64().unwrap_or(0);
                        if delta["partial_json"]
                            .as_str()
                            .is_some_and(|s| !s.is_empty())
                        {
                            self.tool_arguments_seen.insert(index);
                        }
                        let n = self.tools.get(&index).ok_or_else(|| {
                            std::io::Error::other(crate::t!(
                                "Anthropic tool delta without tool start",
                                "Anthropic 工具增量缺少工具开始事件"
                            ))
                        })?;
                        Some(
                            json!({"tool_calls":[{"index":n,"function":{"arguments":delta["partial_json"]}}]}),
                        )
                    }
                    _ => None,
                };
                if let Some(payload) = payload {
                    out.push(self.chunk(payload, Value::Null));
                }
            }
            Some("content_block_stop") => {
                let index = event["index"].as_u64().unwrap_or(0);
                if let Some(n) = self.tools.get(&index).copied() {
                    if self.tool_arguments_seen.insert(index) {
                        out.push(self.chunk(
                            json!({"tool_calls":[{"index":n,"function":{"arguments":"{}"}}]}),
                            Value::Null,
                        ));
                    }
                }
            }
            Some("message_delta") => {
                if let Some(fields) = event["usage"].as_object() {
                    if !self.usage.is_object() {
                        self.usage = json!({});
                    }
                    for (k, v) in fields {
                        self.usage[k] = v.clone();
                    }
                }
                if let Some(reason) = event["delta"]["stop_reason"].as_str() {
                    out.push(self.chunk(json!({}), json!(finish_reason(reason))));
                }
            }
            Some("message_stop") => {
                self.stopped = true;
                out.push(json!({"id":self.id,"object":"chat.completion.chunk","created":0,"model":self.model,"choices":[],"usage":usage(&self.usage)}));
            }
            Some("error") => {
                let error = &event["error"];
                let message = error
                    .get("message")
                    .and_then(Value::as_str)
                    .filter(|message| !message.trim().is_empty())
                    .unwrap_or_else(|| {
                        crate::t!(
                            "Anthropic upstream stream reported an error",
                            "Anthropic 上游流返回错误"
                        )
                    });
                let error_type = error
                    .get("type")
                    .and_then(Value::as_str)
                    .or_else(|| error.get("code").and_then(Value::as_str))
                    .unwrap_or("upstream_error");
                // The client speaks OpenAI chat SSE, so surface the upstream
                // text as an error event instead of aborting without a body.
                self.stopped = true;
                self.error_message = Some(message.to_string());
                out.push(json!({
                    "error": {
                        "message": message,
                        "type": error_type
                    }
                }));
            }
            _ => {}
        }
        Ok(out)
    }
}

#[cfg(test)]
pub fn stream<E: std::error::Error + Send + 'static>(
    input: impl Stream<Item = Result<Bytes, E>> + Send + 'static,
) -> impl Stream<Item = Result<Bytes, std::io::Error>> + Send {
    stream_with_completion(input, None)
}

pub fn stream_with_completion<E: std::error::Error + Send + 'static>(
    input: impl Stream<Item = Result<Bytes, E>> + Send + 'static,
    completion: Option<crate::proxy::response::StreamCompletion>,
) -> impl Stream<Item = Result<Bytes, std::io::Error>> + Send {
    async_stream::try_stream! {
        let mut buffer=String::new();let mut remainder=vec![];let mut state=ChatStream::default();
        tokio::pin!(input);
        while let Some(chunk)=input.next().await {
            let chunk=chunk.map_err(|e|std::io::Error::other(e.to_string()))?;
            crate::proxy::sse::append_utf8_safe(&mut buffer,&mut remainder,&chunk);
            if buffer.len()>8*1024*1024{Err(std::io::Error::other(crate::t!("Anthropic SSE event exceeds limit", "Anthropic SSE 事件超过大小限制")))?;}
            while let Some(block)=crate::proxy::sse::take_sse_block(&mut buffer) {
                let data=block.lines().filter_map(|line|line.strip_prefix("data:").map(str::trim_start)).collect::<Vec<_>>().join("\n");
                if data.is_empty(){continue;}
                let event:Value=serde_json::from_str(&data).map_err(|_|std::io::Error::other(crate::t!("Invalid Anthropic SSE event", "Anthropic SSE 事件无效")))?;
                for chunk in state.event(event)? {yield Bytes::from(format!("data: {chunk}\n\n"));}
                if state.stopped {
                    if let (Some(message), Some(completion)) =
                        (state.error_message.take(), completion.as_ref())
                    {
                        completion.record_error(message);
                    }
                    yield Bytes::from_static(b"data: [DONE]\n\n");
                    return;
                }
            }
        }
        Err(std::io::Error::other(crate::t!("Anthropic stream ended before message_stop", "Anthropic 流在 message_stop 之前结束")))?;
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn reasoning_effort_enables_budgeted_thinking() {
        let body = serde_json::json!({"model": "claude-sonnet-4-5", "reasoning_effort": "high",
            "max_tokens": 32000, "temperature": 0.2,
            "messages": [{"role": "user", "content": "hi"}]});
        let result = super::request(body).unwrap();
        assert_eq!(
            result["thinking"],
            serde_json::json!({"type": "enabled", "budget_tokens": 16000})
        );
        assert!(result.get("temperature").is_none());
    }

    #[test]
    fn tool_continuation_without_signed_thinking_keeps_thinking_off() {
        let body = serde_json::json!({"model": "claude-sonnet-4-5", "reasoning_effort": "high",
        "max_tokens": 32000,
        "tools": [{"type": "function", "function": {"name": "f", "parameters": {"type": "object"}}}],
        "messages": [
            {"role": "user", "content": "hi"},
            {"role": "assistant", "content": null, "reasoning_content": "think",
             "tool_calls": [{"id": "c1", "type": "function", "function": {"name": "f", "arguments": "{}"}}]},
            {"role": "tool", "tool_call_id": "c1", "content": "ok"}
        ]});
        let result = super::request(body).unwrap();
        assert!(
            result.get("thinking").is_none() || result["thinking"]["type"] == "disabled",
            "{result}"
        );
    }

    #[test]
    fn forced_tool_choice_turns_thinking_off() {
        let body = serde_json::json!({"model": "claude-sonnet-4-5", "reasoning_effort": "high",
            "max_tokens": 32000, "tool_choice": "required",
            "tools": [{"type": "function", "function": {"name": "f", "parameters": {"type": "object"}}}],
            "messages": [{"role": "user", "content": "hi"}]});
        let result = super::request(body).unwrap();
        assert_eq!(result["thinking"]["type"], "disabled");
    }

    use super::*;
    #[test]
    fn empty_argument_tools_emit_a_valid_object_at_block_stop() {
        let mut state = ChatStream::default();
        state.event(json!({"type":"content_block_start","index":3,"content_block":{"type":"tool_use","id":"t","name":"ping","input":{}}})).unwrap();
        let events = state
            .event(json!({"type":"content_block_stop","index":3}))
            .unwrap();
        assert_eq!(
            events[0]["choices"][0]["delta"]["tool_calls"][0]["function"]["arguments"],
            "{}"
        );
        assert!(state
            .event(json!({"type":"content_block_stop","index":3}))
            .unwrap()
            .is_empty());
    }

    #[test]
    fn request_preserves_system_images_parallel_tools_and_results() {
        let result=request(json!({"model":"claude","stream":true,"max_tokens":321,
            "messages":[{"role":"system","content":"Rules"},{"role":"user","content":[{"type":"text","text":"Inspect"},{"type":"image_url","image_url":{"url":"data:image/png;base64,YQ=="}}]},
                {"role":"assistant","content":null,"tool_calls":[{"id":"a","type":"function","function":{"name":"read","arguments":"{\"path\":\"a\"}"}},{"id":"b","type":"function","function":{"name":"read","arguments":"{\"path\":\"b\"}"}}]},
                {"role":"tool","tool_call_id":"a","content":"A"},{"role":"tool","tool_call_id":"b","content":"B"}],
            "tools":[{"type":"function","function":{"name":"read","parameters":{"type":"object","properties":{"path":{"type":"string"}}}}}],
            "tool_choice":"required","parallel_tool_calls":false})).unwrap();
        assert_eq!(result["system"][0]["text"], "Rules");
        assert_eq!(
            result["messages"][0]["content"][1]["source"]["data"],
            "YQ=="
        );
        assert_eq!(result["messages"][1]["content"][1]["input"]["path"], "b");
        assert_eq!(
            result["messages"][2]["content"].as_array().unwrap().len(),
            2
        );
        assert_eq!(
            result["tool_choice"],
            json!({"type":"any","disable_parallel_tool_use":true})
        );
        assert_eq!(result["max_tokens"], 321);
    }
    #[test]
    fn malformed_tool_arguments_are_not_silently_discarded() {
        assert!(request(json!({"model":"m","messages":[{"role":"assistant","tool_calls":[{"id":"x","function":{"name":"t","arguments":"bad json"}}]}]})).is_err());
    }
    #[test]
    fn response_preserves_tool_calls_and_cache_accounting() {
        let output=response(json!({"id":"m","model":"c","stop_reason":"tool_use","content":[{"type":"text","text":"Read"},{"type":"tool_use","id":"t","name":"read","input":{"file":"x"}}],"usage":{"input_tokens":10,"cache_read_input_tokens":20,"cache_creation_input_tokens":5,"output_tokens":7}})).unwrap();
        assert_eq!(
            output["choices"][0]["message"]["tool_calls"][0]["function"]["arguments"],
            "{\"file\":\"x\"}"
        );
        assert_eq!(output["choices"][0]["finish_reason"], "tool_calls");
        assert_eq!(output["usage"]["prompt_tokens"], 35);
        assert_eq!(output["usage"]["total_tokens"], 42);
    }
    #[tokio::test]
    async fn streaming_handles_fragmented_utf8_tools_usage_and_truncation() {
        let events = [
            json!({"type":"message_start","message":{"id":"m","model":"c","usage":{"input_tokens":10}}}),
            json!({"type":"content_block_start","index":0,"content_block":{"type":"text","text":""}}),
            json!({"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"你好"}}),
            json!({"type":"content_block_start","index":1,"content_block":{"type":"tool_use","id":"t","name":"read","input":{}}}),
            json!({"type":"content_block_delta","index":1,"delta":{"type":"input_json_delta","partial_json":"{\"file\":\"x\"}"}}),
            json!({"type":"message_delta","delta":{"stop_reason":"tool_use"},"usage":{"output_tokens":7}}),
            json!({"type":"message_stop"}),
        ];
        let wire = events
            .iter()
            .map(|e| format!("event: {}\r\ndata: {e}\r\n\r\n", e["type"]))
            .collect::<String>();
        let input = futures::stream::iter(
            wire.as_bytes()
                .chunks(3)
                .map(|s| Ok::<_, std::io::Error>(Bytes::copy_from_slice(s)))
                .collect::<Vec<_>>(),
        );
        let output = stream(input)
            .collect::<Vec<_>>()
            .await
            .into_iter()
            .collect::<Result<Vec<_>, _>>()
            .unwrap();
        let text =
            String::from_utf8(output.into_iter().flat_map(|b| b.to_vec()).collect()).unwrap();
        assert!(text.contains("你好"));
        assert!(text.contains("tool_calls"));
        assert!(text.contains("partial_json") == false);
        assert!(text.contains("[DONE]"));
        assert!(text.contains("\"prompt_tokens\":10"));
        let truncated = stream(futures::stream::iter(vec![Ok::<_, std::io::Error>(
            Bytes::from(format!("data: {}\n\n", events[0])),
        )]))
        .collect::<Vec<_>>()
        .await;
        assert!(truncated.last().unwrap().is_err());
    }
}
