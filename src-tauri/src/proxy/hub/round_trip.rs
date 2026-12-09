//! Round-trip properties of each codec, checked over every request and reply
//! in the conversion corpus (`tests/ir_cases`).
//!
//! For a format F with both edges, decoding a body of F and encoding it back
//! as F reaches a fixed point after one pass. A reply pass also keeps the IR;
//! a request pass may not, since encoding a request normalises it for the
//! upstream (schemas completed, unsupported controls dropped for the default
//! capabilities, system text hoisted), which is checked by the corpus.
//! Gemini has no client edge (no client speaks it), so only its reply decoder
//! is covered, by the corpus itself.

use std::path::Path;

use serde_json::Value;

use super::{
    decode_reply, decode_request, encode_reply, encode_request, events, stream,
    tools::ToolRegistry, Exchange, Route,
};
use crate::{app_config::AppType, domain::WireFormat};

struct Case {
    name: String,
    app: AppType,
    upstream: String,
    value: Value,
}

fn corpus() -> Vec<Case> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/ir_cases");
    let mut cases = Vec::new();
    for group in std::fs::read_dir(&root).expect("read corpus") {
        let group = group.expect("corpus entry").path();
        if !group.is_dir() {
            continue;
        }
        for file in std::fs::read_dir(&group).expect("read corpus group") {
            let path = file.expect("corpus file").path();
            if path.extension().and_then(|ext| ext.to_str()) != Some("json") {
                continue;
            }
            let value: Value =
                serde_json::from_str(&std::fs::read_to_string(&path).expect("read case"))
                    .expect("parse case");
            let app = match value["app"].as_str().unwrap_or_default() {
                "claude" => AppType::Claude,
                "codex" => AppType::Codex,
                "grokbuild" => AppType::GrokBuild,
                "agy" => AppType::Agy,
                other => panic!("{}: unknown app {other}", path.display()),
            };
            cases.push(Case {
                name: path.display().to_string(),
                app,
                upstream: value["upstream"].as_str().unwrap_or_default().to_string(),
                value,
            });
        }
    }
    assert!(cases.len() > 100, "corpus not found at {}", root.display());
    cases
}

fn client_format(app: &AppType) -> WireFormat {
    match app {
        AppType::Claude => WireFormat::Anthropic,
        AppType::Agy => WireFormat::OpenAiChat,
        _ => WireFormat::OpenAiResponses,
    }
}

fn upstream_format(upstream: &str) -> WireFormat {
    match upstream {
        "anthropic" => WireFormat::Anthropic,
        "openai_chat" => WireFormat::OpenAiChat,
        "gemini" => WireFormat::Gemini,
        _ => WireFormat::OpenAiResponses,
    }
}

fn exchange(app: AppType, format: WireFormat, tools: ToolRegistry) -> Exchange {
    Exchange {
        route: Route::new(app, format, format),
        tools,
        client_model: String::new(),
    }
}

#[test]
fn requests_reach_a_fixed_point() {
    let mut failures = Vec::new();
    for case in corpus() {
        let format = client_format(&case.app);
        let route = Route::new(case.app.clone(), format, format);
        let Ok(first) = decode_request(format, case.value["request"].clone(), &route) else {
            continue; // Rejected requests are checked by the corpus.
        };
        let Ok(tools) = ToolRegistry::from_tools(&first.tools) else {
            continue;
        };
        let ex = exchange(case.app.clone(), format, tools);
        let Ok(once) = encode_request(&first, &ex) else {
            continue; // Requests the encoder refuses are checked by the corpus.
        };
        let second = decode_request(format, once.clone(), &route).expect("decode again");
        let twice = encode_request(&second, &ex).expect("encode again");
        if once != twice {
            failures.push(format!(
                "{}: no fixed point\n{once:#}\n{twice:#}",
                case.name
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

#[test]
fn replies_reach_a_fixed_point_and_keep_their_ir() {
    let mut failures = Vec::new();
    for case in corpus() {
        let format = upstream_format(&case.upstream);
        if format == WireFormat::Gemini {
            continue;
        }
        let ex = exchange(case.app.clone(), format, ToolRegistry::default());
        let reply = &case.value["upstream_reply"];
        let first = if let Some(json) = reply.get("json") {
            match decode_reply(format, json.clone(), &ex) {
                Ok(reply) => reply,
                Err(_) => continue,
            }
        } else if let Some(sse) = reply.get("sse").and_then(Value::as_str) {
            let mut decoder = stream::decoder(&ex);
            let mut parser = events::SseParser::default();
            let mut sink = Vec::new();
            for event in parser
                .feed(sse.as_bytes())
                .into_iter()
                .chain(parser.finish())
            {
                decoder.feed(&event, &mut sink);
            }
            decoder.finish(&mut sink);
            let mut aggregator = events::Aggregator::default();
            for event in sink {
                aggregator.push(event);
            }
            aggregator.finish()
        } else {
            continue;
        };
        if !matches!(
            first.status,
            super::ir::Status::Completed | super::ir::Status::Incomplete
        ) {
            continue;
        }
        let once = encode_reply(&first, &ex).expect("encode");
        let second = decode_reply(format, once.clone(), &ex).expect("decode again");
        let twice = encode_reply(&second, &ex).expect("encode again");
        // The encoder names what the source left unnamed (reply and message
        // ids, `created`); everything else must survive.
        if without_message_ids(&first.items) != without_message_ids(&second.items)
            || first.stop != second.stop
            || first.usage != second.usage
        {
            failures.push(format!(
                "{}: IR changed\n{first:#?}\n{second:#?}",
                case.name
            ));
        } else if once != twice {
            failures.push(format!(
                "{}: no fixed point\n{once:#}\n{twice:#}",
                case.name
            ));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n\n"));
}

fn without_message_ids(items: &[super::ir::Item]) -> Vec<super::ir::Item> {
    items
        .iter()
        .cloned()
        .map(|mut item| {
            if let super::ir::Item::Message { ext, .. } = &mut item {
                ext.remove("id");
            }
            item
        })
        .collect()
}
