//! Decoder and encoder branches the conversion corpus does not reach: vendor
//! reasoning fields, Codex-only call kinds, failed and incomplete replies,
//! media sources and dialect layout rules.

use serde_json::{json, Value};

use super::ir::{CallKind, Item, Part, Status, StopReason};
use super::{convert_request, decode_reply, tools::ToolRegistry, Exchange, Route};
use crate::{app_config::AppType, domain::WireFormat};

fn exchange(app: AppType, client: WireFormat, upstream: WireFormat) -> Exchange {
    Exchange {
        route: Route::new(app, client, upstream),
        tools: ToolRegistry::default(),
        client_model: "model".into(),
    }
}

fn chat_reply(message: Value) -> super::ir::Reply {
    let ex = exchange(AppType::Agy, WireFormat::OpenAiChat, WireFormat::OpenAiChat);
    decode_reply(
        WireFormat::OpenAiChat,
        json!({
            "id": "c1", "model": "m", "object": "chat.completion",
            "choices": [{"index": 0, "message": message, "finish_reason": "stop"}],
        }),
        &ex,
    )
    .expect("chat reply")
}

fn reasoning_of(reply: &super::ir::Reply) -> Vec<String> {
    reply
        .items
        .iter()
        .filter_map(|item| match item {
            Item::Reasoning { text, .. } => Some(text.clone()),
            _ => None,
        })
        .collect()
}

fn text_of(reply: &super::ir::Reply) -> String {
    reply
        .items
        .iter()
        .flat_map(|item| match item {
            Item::Message { parts, .. } => parts.clone(),
            _ => Vec::new(),
        })
        .filter_map(|part| match part {
            Part::Text { text, .. } => Some(text),
            _ => None,
        })
        .collect()
}

#[test]
fn chat_replies_read_every_vendor_reasoning_field() {
    let object = chat_reply(json!({
        "role": "assistant", "content": "answer",
        "reasoning": {"summary": "from an object"},
    }));
    assert_eq!(reasoning_of(&object), ["from an object"]);
    assert_eq!(text_of(&object), "answer");

    let details = chat_reply(json!({
        "role": "assistant", "content": "answer",
        "reasoning_details": [
            {"type": "reasoning.text", "text": "first"},
            {"type": "reasoning.summary", "parts": [{"content": "second"}, "third"]},
            {"type": "reasoning.encrypted"},
        ],
    }));
    assert_eq!(reasoning_of(&details), ["first\n\nsecond\n\nthird"]);

    let think =
        chat_reply(json!({"role": "assistant", "content": "  <think> hidden </think>  shown"}));
    assert_eq!(reasoning_of(&think), ["hidden"]);
    assert_eq!(text_of(&think), "shown");
    // Separate parts stay separate; a refusal is kept as one.
    let parts = chat_reply(json!({
        "role": "assistant",
        "content": [
            {"type": "text", "text": "a"},
            {"type": "refusal", "refusal": "no"},
            {"type": "other"},
        ],
    }));
    assert_eq!(text_of(&parts), "a");
    assert!(parts.items.iter().any(|item| matches!(
        item,
        Item::Message { parts, .. } if parts.contains(&Part::Refusal("no".into()))
    )));
    assert_eq!(super::chat::split_think("no tags"), None);
    assert_eq!(super::chat::split_think("<think>unclosed"), None);
}

#[test]
fn chat_streams_read_reasoning_details_and_content_parts() {
    let ex = exchange(AppType::Agy, WireFormat::OpenAiChat, WireFormat::OpenAiChat);
    let chunk = |delta: Value, finish: Value| {
        format!(
            "data: {}\n\n",
            json!({"id": "c1", "model": "m", "choices": [{"index": 0, "delta": delta, "finish_reason": finish}]})
        )
    };
    let sse = [
        chunk(
            json!({"role": "assistant", "reasoning_details": [{"text": "think"}]}),
            Value::Null,
        ),
        chunk(
            json!({"content": [{"type": "text", "text": "an"}, {"type": "text", "text": "swer"}]}),
            Value::Null,
        ),
        chunk(json!({}), json!("stop")),
        "data: [DONE]\n\n".to_string(),
    ]
    .concat();
    let reply = ex.aggregate(sse.as_bytes()).expect("aggregate");
    let reply = decode_reply(WireFormat::OpenAiChat, reply, &ex).expect("decode");
    assert_eq!(reasoning_of(&reply), ["think"]);
    assert_eq!(text_of(&reply), "answer");
}

#[test]
fn responses_replies_read_codex_calls_and_end_states() {
    let ex = exchange(
        AppType::Codex,
        WireFormat::OpenAiResponses,
        WireFormat::OpenAiResponses,
    );
    let decode =
        |body: Value| decode_reply(WireFormat::OpenAiResponses, body, &ex).expect("decode");

    let calls = decode(json!({
        "id": "r1", "model": "m", "status": "completed",
        "output": [
            {"type": "custom_tool_call", "call_id": "c1", "id": "ct1", "name": "apply_patch", "input": "*** Begin Patch"},
            {"type": "tool_search_call", "call_id": "c2", "id": "ts1", "arguments": {"query": "files"}},
        ],
    }));
    let kinds: Vec<_> = calls
        .items
        .iter()
        .filter_map(|item| match item {
            Item::Call {
                kind, arguments, ..
            } => Some((kind.clone(), arguments.clone())),
            _ => None,
        })
        .collect();
    assert_eq!(
        kinds,
        [
            (CallKind::Custom, "*** Begin Patch".to_string()),
            (CallKind::ToolSearch, r#"{"query":"files"}"#.to_string()),
        ]
    );
    assert_eq!(calls.stop, StopReason::ToolUse);

    let failed = decode(json!({
        "id": "r2", "model": "m", "status": "failed", "output": [],
        "error": {"type": "server_error", "message": "boom", "code": "E1"},
    }));
    match failed.status {
        Status::Failed(error) => {
            assert_eq!(
                (error.kind.as_str(), error.message.as_str()),
                ("server_error", "boom")
            );
            assert_eq!(error.code.as_deref(), Some("E1"));
        }
        other => panic!("{other:?}"),
    }
    let filtered = decode(json!({
        "id": "r3", "model": "m", "status": "incomplete", "output": [],
        "incomplete_details": {"reason": "content_filter"},
    }));
    assert_eq!(
        (filtered.stop, filtered.status),
        (StopReason::ContentFilter, Status::Incomplete)
    );
    let long = decode(json!({
        "id": "r4", "model": "m", "status": "incomplete", "output": [],
        "incomplete_details": {"reason": "max_output_tokens"},
    }));
    assert_eq!(long.stop, StopReason::MaxTokens);
    // A failed reply becomes an upstream error for the client.
    assert!(ex
        .convert_reply(json!({"id": "r5", "status": "failed", "output": []}))
        .is_err());
}

#[test]
fn chat_requests_keep_native_tools_and_dialects_hoist_system_text() {
    let route = Route::new(AppType::Agy, WireFormat::OpenAiChat, WireFormat::OpenAiChat);
    let request = super::chat::decode_request(
        json!({
            "model": "m",
            "messages": [{"role": "user", "content": "hi"}],
            "tools": [{"type": "web_search"}],
        }),
        &route,
    )
    .expect("decode");
    assert_eq!(request.tools[0].name, "web_search");
    assert!(matches!(
        request.tools[0].kind,
        super::ir::ToolKind::Native {
            format: WireFormat::OpenAiChat,
            ..
        }
    ));

    let mut route = Route::new(
        AppType::Codex,
        WireFormat::OpenAiResponses,
        WireFormat::OpenAiChat,
    );
    route.caps.leading_system_only = true;
    let (body, _) = convert_request(
        route,
        json!({
            "model": "m",
            "instructions": "be brief",
            "input": [
                {"role": "user", "content": "hi"},
                {"role": "developer", "content": "mid-conversation rule"},
                {"role": "assistant", "content": [{"type": "output_text", "text": "ok"}]},
                {"role": "user", "content": "again"},
            ],
        }),
    )
    .expect("convert");
    let roles: Vec<_> = body["messages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|message| message["role"].as_str().unwrap().to_string())
        .collect();
    assert_eq!(roles[0], "system");
    assert_eq!(
        roles.iter().filter(|role| *role == "system").count(),
        1,
        "{body:#}"
    );
    let system = body["messages"][0]["content"].as_str().unwrap();
    assert!(system.contains("be brief") && system.contains("mid-conversation rule"));
}

#[test]
fn trailing_reasoning_joins_the_last_assistant_message() {
    let mut route = Route::new(
        AppType::Codex,
        WireFormat::OpenAiResponses,
        WireFormat::OpenAiChat,
    );
    route.caps.replay_reasoning_content = true;
    let (body, _) = convert_request(
        route,
        json!({
            "model": "m",
            "input": [
                {"role": "user", "content": "hi"},
                {"type": "reasoning", "summary": [{"type": "summary_text", "text": "before"}]},
                {"role": "assistant", "content": [{"type": "output_text", "text": "ok"}]},
                {"type": "reasoning", "summary": [{"type": "summary_text", "text": "after"}]},
                {"role": "user", "content": "again"},
            ],
        }),
    )
    .expect("convert");
    let assistant = body["messages"]
        .as_array()
        .unwrap()
        .iter()
        .find(|message| message["role"] == "assistant")
        .expect("assistant");
    let reasoning = assistant["reasoning_content"].as_str().unwrap_or_default();
    assert!(reasoning.contains("after"), "{body:#}");
}

#[test]
fn anthropic_media_sources_reach_other_formats() {
    let route = Route::new(
        AppType::Claude,
        WireFormat::Anthropic,
        WireFormat::OpenAiResponses,
    );
    let (body, _) = convert_request(
        route,
        json!({
            "model": "m", "max_tokens": 100,
            "messages": [{"role": "user", "content": [
                {"type": "image", "source": {"type": "url", "url": "https://example.com/a.png"}},
                {"type": "image", "source": {"type": "url", "url": "", "media_type": "image/png", "data": "AAAA"}},
                {"type": "document", "source": {"type": "file", "file_id": "file_1"}},
                {"type": "document", "source": {"type": "text", "data": "plain words"}},
                {"type": "text", "text": "look"},
            ]}],
        }),
    )
    .expect("convert");
    let text = body.to_string();
    assert!(text.contains("https://example.com/a.png"), "{body:#}");
    assert!(text.contains("data:image/png;base64,AAAA"), "{body:#}");
    assert!(text.contains("file_1"), "{body:#}");
}
