//! Route matrix: every (app wire format × upstream format/dialect) pair the
//! proxy serves, driven end to end over HTTP against a mock upstream.
//!
//! Each pair runs the same scenarios (plain text, tool call, tool-result
//! history, reasoning, image input, upstream error; streaming and not). Inputs
//! and expectations are written once per format in `proto.rs`, so the matrix
//! checks meaning rather than byte layout and survives routing refactors.
#![allow(clippy::await_holding_lock)]

#[path = "support.rs"]
mod support;

#[path = "route_matrix/harness.rs"]
mod harness;
#[path = "route_matrix/proto.rs"]
mod proto;
#[path = "route_matrix/spec.rs"]
mod spec;

use cc_switch_lib::domain::Dialect;
use cc_switch_lib::test_hooks::{self, OAuthKind};
use cc_switch_lib::AppType;
use serde_json::Value;

use harness::{ClientReply, Proxy, ProxyOptions, Reply as Script, Seen, Upstream};
use proto::{Answer, Ask, Format, Stop};
use spec::{Spec, Upstream as Up};

/// One route through the proxy.
#[derive(Clone, Copy, Debug)]
pub struct Route {
    /// App key (`AppType` is not `Copy`).
    pub app_key: &'static str,
    pub client: Format,
    pub upstream: Up,
}

impl Route {
    const fn new(app_key: &'static str, client: Format, upstream: Up) -> Self {
        Self {
            app_key,
            client,
            upstream,
        }
    }

    fn app(&self) -> AppType {
        self.app_key.parse().expect("app key")
    }

    /// No route drops the upstream's reasoning from the reply: Gemini
    /// `thought` parts reach Claude Code as thinking blocks (R9).
    fn drops_reasoning(&self) -> bool {
        false
    }

    /// Whether a client's request for reasoning (Anthropic `thinking`,
    /// Responses `reasoning`, Chat `reasoning_effort`, Gemini `thinkingConfig`)
    /// reaches the upstream. Forwarded within one format, from Responses or
    /// Chat to Anthropic, from Chat to Responses subscriptions, and from
    /// Claude to the ChatGPT and xAI subscriptions, whose dialects declare
    /// native effort. Not
    /// forwarded from Claude to another format for this unknown model (only
    /// GPT-5 and o-series names get `reasoning_effort`; others may reject it),
    /// nor from Responses to Chat, which needs the provider's
    /// `codex_chat_reasoning` capability.
    fn forwards_reasoning_request(&self) -> bool {
        let upstream = self.upstream_format();
        self.client == upstream
            || (self.client, upstream) == (Format::Responses, Format::Anthropic)
            || (self.client, upstream) == (Format::Chat, Format::Anthropic)
            || (self.client, upstream) == (Format::Chat, Format::Responses)
            // The subscription dialects declare native effort (D-3).
            || (self.client == Format::Anthropic
                && matches!(self.upstream, Up::CodexOAuth | Up::XaiOAuth))
    }

    /// ChatGPT's Codex backend only streams; every other upstream is asked
    /// for whatever the client asked for.
    fn upstream_streams(&self, client_stream: bool) -> bool {
        client_stream || self.upstream == Up::CodexOAuth
    }

    fn upstream_format(&self) -> Format {
        match self.upstream {
            Up::Anthropic => Format::Anthropic,
            Up::OpenAiChat | Up::Copilot => Format::Chat,
            Up::OpenAiResponses | Up::CodexOAuth | Up::XaiOAuth => Format::Responses,
            Up::Gemini => Format::Gemini,
        }
    }

    /// Model name the client sends. Claude Code sends its own model id and the
    /// provider maps it; the other clients already name the upstream model.
    fn client_model(&self) -> &'static str {
        match self.app() {
            AppType::Claude => "claude-sonnet-4-5",
            _ => MODEL,
        }
    }

    fn client_path(&self, stream: bool) -> String {
        let gemini = |prefix: &str| {
            if stream {
                format!("{prefix}/v1beta/models/{MODEL}:streamGenerateContent?alt=sse")
            } else {
                format!("{prefix}/v1beta/models/{MODEL}:generateContent")
            }
        };
        match (self.app(), self.client) {
            (AppType::Claude, _) => "/v1/messages".into(),
            (AppType::Codex, _) => "/v1/responses".into(),
            (AppType::GrokBuild, _) => "/grokbuild/v1/responses".into(),
            (AppType::Gemini, _) => gemini(""),
            (AppType::Agy, Format::Gemini) => gemini("/agy"),
            (AppType::Agy, _) => "/agy/v1/chat/completions".into(),
            (app, _) => panic!("no client path for {app:?}"),
        }
    }

    /// What the real client sends: its key and, for Claude Code and Codex,
    /// the session id the proxy keys per-conversation state on.
    fn client_headers(&self) -> Vec<(&'static str, &'static str)> {
        let mut headers = match self.client {
            Format::Anthropic => vec![
                ("anthropic-version", "2023-06-01"),
                ("x-api-key", CLIENT_KEY),
            ],
            Format::Gemini => vec![("x-goog-api-key", CLIENT_KEY)],
            _ => vec![("authorization", "Bearer client-placeholder-key")],
        };
        match self.app_key {
            "claude" => headers.push(("x-claude-code-session-id", "matrix-claude-session")),
            "codex" => headers.push(("session_id", "matrix-codex-session-0000000001")),
            _ => {}
        }
        headers
    }

    /// The client and the upstream speak the same format, so the proxy passes
    /// the client's reasoning through without knowing who produced it.
    fn same_format(&self) -> bool {
        self.client == self.upstream_format()
    }
}

const MODEL: &str = "upstream-model";
/// 64 characters: the longest tool name Anthropic and OpenAI accept, the
/// shape Claude Code gives MCP tools.
const LONG_TOOL: &str = "mcp__matrix-weather-service__get_current_conditions_for_city_xyy";
const CLIENT_KEY: &str = "client-placeholder-key";
const SUBSCRIPTION_TOKEN: &str = "matrix-subscription-token";
const CODEX_WORKSPACE: &str = "matrix-workspace";

/// Point a subscription's hardcoded origin at the mock and stub its token.
fn wire_subscription(upstream: Up, base: &str) {
    let (origin, kind) = match upstream {
        Up::CodexOAuth => (spec::CODEX_OAUTH_ORIGIN, OAuthKind::Codex),
        Up::XaiOAuth => (spec::XAI_ORIGIN, OAuthKind::Xai),
        Up::Copilot => (spec::COPILOT_ORIGIN, OAuthKind::Copilot),
        _ => return,
    };
    test_hooks::set_upstream_rewrite(origin, base);
    let workspace = (kind == OAuthKind::Codex).then_some(CODEX_WORKSPACE);
    test_hooks::set_oauth_token(kind, SUBSCRIPTION_TOKEN, workspace);
}

fn expected_key(spec: &Spec) -> &str {
    match spec.upstream {
        Up::CodexOAuth | Up::XaiOAuth | Up::Copilot => SUBSCRIPTION_TOKEN,
        _ => &spec.api_key,
    }
}

/// Result of one round trip.
struct Trip {
    reply: ClientReply,
    /// `proxy_request_logs` rows written for this request.
    logs: Vec<Vec<String>>,
    seen: Vec<Seen>,
    spec: Spec,
}

impl Trip {
    fn client(&self, route: &Route) -> proto::Reply {
        proto::client_reply(route.client, &self.reply)
    }

    fn upstream(&self, route: &Route) -> proto::Request {
        assert_eq!(
            self.seen.len(),
            1,
            "expected one upstream request: {:#?}",
            self.seen
        );
        proto::upstream_request(route.upstream_format(), &self.seen[0])
    }
}

async fn trip(route: Route, ask: Ask, script: impl FnOnce(&Upstream, Format)) -> Trip {
    let body = proto::client_request(route.client, route.client_model(), ask);
    trip_with_body(route, ask.stream, body, script).await
}

async fn trip_with_body(
    route: Route,
    stream: bool,
    body: Value,
    script: impl FnOnce(&Upstream, Format),
) -> Trip {
    trip_with_model(route, MODEL, stream, body, script).await
}

async fn trip_with_model(
    route: Route,
    model: &str,
    stream: bool,
    body: Value,
    script: impl FnOnce(&Upstream, Format),
) -> Trip {
    let upstream = Upstream::start().await;
    let spec = Spec::new("primary", route.upstream, &upstream.base("primary")).model(model);
    let proxy = Proxy::start(route.app(), vec![spec::provider(route.app(), &spec)]).await;
    wire_subscription(route.upstream, &upstream.base("primary"));
    script(&upstream, route.upstream_format());
    let reply = proxy
        .post(&route.client_path(stream), &route.client_headers(), &body)
        .await;
    let seen = upstream.seen();
    let logs = proxy.request_logs(1).await;
    proxy.stop().await;
    Trip {
        reply,
        logs,
        seen,
        spec,
    }
}

/// Two turns through one proxy: the first answers with reasoning and a tool
/// call, the client replays that turn as it received it with the tool's
/// result, and the second is answered with text.
struct Conversation {
    second: ClientReply,
    /// Upstream requests in order; the last one is the follow-up.
    seen: Vec<harness::Seen>,
}

impl Conversation {
    fn followup(&self, route: &Route) -> proto::Request {
        let last = self.seen.last().expect("an upstream request");
        proto::upstream_request(route.upstream_format(), last)
    }
}

async fn converse(route: Route, stream: bool, failover: bool) -> Conversation {
    converse_with_model(route, MODEL, stream, failover).await
}

async fn converse_with_model(
    route: Route,
    model: &str,
    stream: bool,
    failover: bool,
) -> Conversation {
    converse_with_dialect(route, model, None, stream, failover).await
}

async fn converse_with_dialect(
    route: Route,
    model: &str,
    dialect: Option<Dialect>,
    stream: bool,
    failover: bool,
) -> Conversation {
    let upstream = Upstream::start().await;
    let spec = |id: &str| {
        Spec::new(id, route.upstream, &upstream.base(id))
            .model(model)
            .dialect(dialect)
    };
    let mut providers = vec![spec("primary")];
    if failover {
        providers.push(spec("secondary"));
    }
    let proxy = Proxy::start_with(
        route.app(),
        providers
            .iter()
            .map(|spec| spec::provider(route.app(), spec))
            .collect(),
        ProxyOptions {
            failover,
            listen_all: false,
        },
    )
    .await;
    wire_subscription(route.upstream, &upstream.base("primary"));
    let format = route.upstream_format();
    let (json, sse) =
        proto::upstream_reply(format, model, Answer::ReasoningThenToolCall, proto::TOOL);
    upstream.reply(Script::ByStream(json, sse));
    if failover {
        upstream.reply(Script::Text(503, "primary unavailable".into()));
    }
    let (json, sse) = proto::upstream_reply(format, model, Answer::Text, proto::TOOL);
    upstream.reply(Script::ByStream(json, sse));

    let ask = Ask {
        stream,
        tools: true,
        reasoning: true,
        ..Ask::default()
    };
    let request = proto::client_request(route.client, route.client_model(), ask);
    let first = proxy
        .post(
            &route.client_path(stream),
            &route.client_headers(),
            &request,
        )
        .await;
    first.ok();
    let next = proto::followup(route.client, &request, &first);
    let second = proxy
        .post(&route.client_path(false), &route.client_headers(), &next)
        .await;
    let seen = upstream.seen();
    proxy.stop().await;
    Conversation { second, seen }
}

async fn answered(route: Route, ask: Ask, answer: Answer) -> Trip {
    trip(route, ask, |upstream, format| {
        let (json, sse) = proto::upstream_reply(format, MODEL, answer, ask.tool());
        upstream.reply(Script::ByStream(json, sse));
    })
    .await
}

fn assert_upstream_stream(route: &Route, ask: Ask, request: &proto::Request) {
    assert_eq!(
        request.stream,
        route.upstream_streams(ask.stream),
        "{route:?}: upstream stream flag for client stream={}",
        ask.stream
    );
}

fn assert_streamed(route: &Route, ask: Ask, reply: &ClientReply) {
    let streamed = reply.content_type().contains("text/event-stream");
    assert_eq!(
        streamed,
        ask.stream,
        "{route:?}: client asked stream={} but got content-type {:?}: {}",
        ask.stream,
        reply.content_type(),
        reply.body
    );
}

/// Credentials and routing every successful trip must satisfy.
fn assert_upstream_basics(route: &Route, trip: &Trip, request: &proto::Request) {
    let seen = &trip.seen[0];
    assert_eq!(
        seen.method,
        axum::http::Method::POST,
        "{route:?}: upstream method"
    );
    let key = expected_key(&trip.spec);
    let presented = [
        seen.header("authorization"),
        seen.header("x-api-key"),
        seen.header("x-goog-api-key"),
    ];
    assert!(
        presented.iter().flatten().any(|value| value.ends_with(key)),
        "{route:?}: upstream did not receive the provider credential; headers {:?}",
        seen.headers
    );
    assert!(
        !presented
            .iter()
            .flatten()
            .any(|value| value.contains(CLIENT_KEY)),
        "{route:?}: the client placeholder key leaked upstream"
    );
    assert!(
        seen.path.starts_with("/primary"),
        "{route:?}: upstream path {} is outside the provider base",
        seen.path
    );
    assert_eq!(
        request.model.as_deref(),
        Some(trip.spec.model.as_str()),
        "{route:?}: upstream model"
    );
    assert!(
        request.system.contains(proto::SYSTEM),
        "{route:?}: system prompt lost: {:?}",
        request.system
    );
    assert!(
        request
            .user_texts
            .iter()
            .any(|text| text.contains(proto::PROMPT)),
        "{route:?}: user prompt lost: {:?}",
        request.user_texts
    );
    harness::assert_no_secret(&trip.reply, key);
}

/// The proxy must record one request with the upstream's token usage.
fn assert_logged(route: &Route, trip: &Trip, status: u16, tokens: bool) {
    use harness::log_column as col;
    if route.app_key == "agy" && (200..300).contains(&status) {
        // By design Antigravity usage comes from importing its own session
        // logs; the proxy records a successful request only when it carries a
        // native session id (`labels.cascade_id`), which the matrix requests do
        // not. Failures never reach those logs, so they are always recorded.
        assert!(
            trip.logs.is_empty(),
            "{route:?}: unidentified request was logged {:?}",
            trip.logs
        );
        return;
    }
    assert_eq!(
        trip.logs.len(),
        1,
        "{route:?}: request log rows {:?}",
        trip.logs
    );
    let row = &trip.logs[0];
    assert_eq!(
        row[col::PROVIDER_ID],
        "primary",
        "{route:?}: logged provider"
    );
    assert_eq!(row[col::APP_TYPE], route.app_key, "{route:?}: logged app");
    assert_eq!(
        row[col::STATUS_CODE],
        status.to_string(),
        "{route:?}: logged status"
    );
    if tokens {
        assert_eq!(
            (
                row[col::INPUT_TOKENS].as_str(),
                row[col::OUTPUT_TOKENS].as_str()
            ),
            (
                proto::INPUT_TOKENS.to_string().as_str(),
                proto::OUTPUT_TOKENS.to_string().as_str()
            ),
            "{route:?}: logged token usage; row {row:?}"
        );
    }
}

/// What the upstream gets back of the reasoning it produced one turn earlier.
///
/// Within one format the client replays it natively. Across formats it comes
/// back through an envelope (Anthropic and Responses clients carry the other
/// side's item in their own opaque field), through state the proxy keeps
/// (Gemini thought signatures, Codex-to-Chat reasoning text), or not at all:
/// - Claude to Chat replays reasoning only for vendors that require it
///   (`claude_chat_replays_reasoning_for_reasoning_vendor`).
/// - Claude to Gemini restores the model turn from the proxy's per-provider,
///   per-session shadow store, which keeps Gemini's parts as they came,
///   thoughts included, whether the reply was streamed or not (D-2).
/// - Chat clients (Antigravity) replay only `reasoning_content` text, which
///   carries no signature, so Anthropic and Responses upstreams get nothing.
fn expected_reasoning(route: &Route, _stream: bool) -> (&'static str, Vec<&'static str>) {
    let upstream = route.upstream_format();
    let own = proto::own_reasoning_token(upstream)
        .into_iter()
        .collect::<Vec<_>>();
    match (route.client, upstream) {
        _ if route.same_format() => (proto::REASONING, own),
        (Format::Anthropic, Format::Responses) | (Format::Responses, Format::Anthropic) => {
            (proto::REASONING, own)
        }
        (Format::Responses, Format::Chat) => (proto::REASONING, own),
        (Format::Anthropic, Format::Gemini) => (proto::REASONING, own),
        _ => ("", vec![]),
    }
}

fn expect_reasoning_history(route: &Route, stream: bool, request: &proto::Request) {
    let (text, tokens) = expected_reasoning(route, stream);
    assert_eq!(
        request.history_reasoning, text,
        "{route:?}: replayed reasoning text"
    );
    assert_eq!(
        request.history_reasoning_tokens, tokens,
        "{route:?}: replayed reasoning token"
    );
}

/// After a failover the next provider gets none of the previous provider's
/// opaque reasoning that the proxy put in a client's history (envelopes, saved
/// Gemini signatures). Plain reasoning text is portable and still replayed.
/// On same-format routes the native reasoning the previous provider produced
/// is removed with its blocks or items (Anthropic thinking, Responses
/// `encrypted_content`); Gemini signatures are bound to the model, not the
/// account, and Chat reasoning text carries no signature, so both stay.
fn expect_failover_reasoning(route: &Route, request: &proto::Request) {
    let (text, tokens) = if route.same_format()
        && matches!(
            route.upstream_format(),
            Format::Anthropic | Format::Responses
        ) {
        ("", vec![])
    } else if route.same_format() {
        expected_reasoning(route, false)
    } else if (route.client, route.upstream_format()) == (Format::Responses, Format::Chat) {
        (proto::REASONING, vec![])
    } else {
        ("", vec![])
    };
    assert_eq!(
        request.history_reasoning, text,
        "{route:?}: reasoning text after failover"
    );
    assert_eq!(
        request.history_reasoning_tokens, tokens,
        "{route:?}: another provider's reasoning token after failover"
    );
}

fn assert_usage(route: &Route, ask: Ask, reply: &proto::Reply) {
    // A streaming Chat client only receives usage when it opts in, which the
    // matrix request does; every other format always reports it.
    let _ = ask;
    assert_eq!(
        (reply.input_tokens, reply.output_tokens),
        (Some(proto::INPUT_TOKENS), Some(proto::OUTPUT_TOKENS)),
        "{route:?}: token usage"
    );
}

pub mod scenarios {
    use super::*;

    pub async fn text(route: Route, stream: bool) {
        let ask = Ask {
            stream,
            ..Ask::default()
        };
        let trip = answered(route, ask, Answer::Text).await;
        trip.reply.ok();
        assert_streamed(&route, ask, &trip.reply);
        let request = trip.upstream(&route);
        assert_upstream_basics(&route, &trip, &request);
        assert_upstream_stream(&route, ask, &request);
        let reply = trip.client(&route);
        assert_eq!(
            reply.text,
            proto::REPLY_TEXT,
            "{route:?}: {}",
            trip.reply.body
        );
        assert!(reply.tool_calls.is_empty(), "{route:?}: {reply:?}");
        assert_eq!(
            reply.stop,
            Some(Stop::End),
            "{route:?}: {}",
            trip.reply.body
        );
        assert_usage(&route, ask, &reply);
        assert_logged(&route, &trip, 200, true);
    }

    /// The upstream body arrives in small pieces that split events and
    /// lines across reads; the client still gets the whole answer.
    pub async fn split_body(route: Route) {
        let ask = Ask {
            stream: true,
            ..Ask::default()
        };
        let trip = trip(route, ask, |upstream, format| {
            let (json, sse) = proto::upstream_reply(format, MODEL, Answer::Text, ask.tool());
            let (content_type, body) = if route.upstream_streams(true) {
                ("text/event-stream", sse)
            } else {
                ("application/json", json.to_string())
            };
            let chunks = body.as_bytes().chunks(7).map(<[u8]>::to_vec).collect();
            upstream.reply(Script::Chunks(content_type.into(), chunks));
        })
        .await;
        trip.reply.ok();
        let reply = trip.client(&route);
        assert_eq!(
            reply.text,
            proto::REPLY_TEXT,
            "{route:?}: {}",
            trip.reply.body
        );
        assert_eq!(reply.stop, Some(Stop::End), "{route:?}");
    }

    pub async fn tool_call(route: Route, stream: bool) {
        tool_calls(route, stream, proto::TOOL, Answer::ToolCall).await
    }

    pub async fn parallel_tool_calls(route: Route, stream: bool) {
        tool_calls(route, stream, proto::TOOL, Answer::ParallelToolCalls).await
    }

    /// A tool name at the 64-character limit must reach the upstream without
    /// growing past it and come back to the client unchanged.
    pub async fn long_tool_name(route: Route, stream: bool) {
        tool_calls(route, stream, LONG_TOOL, Answer::ToolCall).await
    }

    async fn tool_calls(route: Route, stream: bool, tool: &'static str, answer: Answer) {
        let ask = Ask {
            stream,
            tools: true,
            tool,
            ..Ask::default()
        };
        let trip = answered(route, ask, answer).await;
        trip.reply.ok();
        assert_streamed(&route, ask, &trip.reply);
        let request = trip.upstream(&route);
        assert_upstream_basics(&route, &trip, &request);
        assert_upstream_stream(&route, ask, &request);
        assert_eq!(
            request.tools.len(),
            1,
            "{route:?}: tools {:?}",
            request.tools
        );
        if matches!(route.upstream_format(), Format::Chat | Format::Responses) {
            assert!(
                request.tools.iter().all(|name| name.len() <= 64),
                "{route:?}: upstream tool name grew past 64 characters: {:?}",
                request.tools
            );
        }
        let mut expected = vec![(tool.to_string(), proto::tool_args())];
        if answer == Answer::ParallelToolCalls {
            expected.push((tool.to_string(), proto::tool_args_2()));
        }
        let reply = trip.client(&route);
        assert_eq!(reply.tool_calls, expected, "{route:?}: {}", trip.reply.body);
        assert_eq!(
            reply.stop,
            Some(Stop::Tool),
            "{route:?}: {}",
            trip.reply.body
        );
    }

    pub async fn tool_history(route: Route) {
        let ask = Ask {
            tool_history: true,
            ..Ask::default()
        };
        let trip = answered(route, ask, Answer::Text).await;
        trip.reply.ok();
        let request = trip.upstream(&route);
        assert_upstream_basics(&route, &trip, &request);
        assert_eq!(request.history_calls.len(), 1, "{route:?}: {request:?}");
        let (call_id, name, args) = &request.history_calls[0];
        assert_eq!(name, proto::TOOL, "{route:?}");
        assert_eq!(args, &proto::tool_args(), "{route:?}");
        assert_eq!(request.history_results.len(), 1, "{route:?}: {request:?}");
        let (result_ref, output) = &request.history_results[0];
        assert!(output.contains(proto::TOOL_RESULT), "{route:?}: {output}");
        if route.upstream_format() == Format::Gemini {
            assert_eq!(
                result_ref,
                proto::TOOL,
                "{route:?}: Gemini links results by name"
            );
        } else {
            assert!(!call_id.is_empty(), "{route:?}: tool call id dropped");
            assert_eq!(
                result_ref, call_id,
                "{route:?}: tool result is not linked to its call"
            );
        }
        assert_eq!(trip.client(&route).text, proto::REPLY_TEXT, "{route:?}");
    }

    /// The reasoning a client received in one turn reaches the same upstream
    /// in the next, in the form that upstream needs to continue it.
    pub async fn reasoning_history(route: Route, stream: bool) {
        let conversation = converse(route, stream, false).await;
        conversation.second.ok();
        assert_eq!(
            conversation.seen.len(),
            2,
            "{route:?}: {:#?}",
            conversation.seen
        );
        let request = conversation.followup(&route);
        assert_eq!(request.history_calls.len(), 1, "{route:?}: {request:?}");
        assert_eq!(request.history_results.len(), 1, "{route:?}: {request:?}");
        super::expect_reasoning_history(&route, stream, &request);
    }

    /// Reasoning produced by one provider is never replayed to the provider
    /// that takes over after a failover.
    pub async fn failover_reasoning(route: Route) {
        let conversation = converse(route, false, true).await;
        let paths: Vec<&str> = conversation
            .seen
            .iter()
            .map(|seen| seen.path.as_str())
            .collect();
        assert_eq!(paths.len(), 3, "{route:?}: {paths:?}");
        assert!(paths[2].starts_with("/secondary"), "{route:?}: {paths:?}");
        conversation.second.ok();
        let request = conversation.followup(&route);
        super::expect_failover_reasoning(&route, &request);
    }

    pub async fn reasoning(route: Route, stream: bool) {
        let ask = Ask {
            stream,
            reasoning: true,
            ..Ask::default()
        };
        let trip = answered(route, ask, Answer::ReasoningThenText).await;
        trip.reply.ok();
        assert_streamed(&route, ask, &trip.reply);
        let request = trip.upstream(&route);
        assert_upstream_basics(&route, &trip, &request);
        assert_eq!(
            request.reasoning_requested,
            route.forwards_reasoning_request(),
            "{route:?}: reasoning request forwarding"
        );
        let reply = trip.client(&route);
        assert_eq!(
            reply.text,
            proto::REPLY_TEXT,
            "{route:?}: {}",
            trip.reply.body
        );
        let expected = if route.drops_reasoning() {
            ""
        } else {
            proto::REASONING
        };
        assert_eq!(reply.reasoning, expected, "{route:?}: {}", trip.reply.body);
    }

    pub async fn image(route: Route) {
        let ask = Ask {
            image: true,
            ..Ask::default()
        };
        let trip = answered(route, ask, Answer::Text).await;
        trip.reply.ok();
        let request = trip.upstream(&route);
        assert_upstream_basics(&route, &trip, &request);
        assert_eq!(request.images, 1, "{route:?}: image input");
    }

    pub async fn upstream_error(route: Route, stream: bool) {
        let ask = Ask {
            stream,
            ..Ask::default()
        };
        let trip = trip(route, ask, |upstream, format| {
            upstream.reply(Script::Json(429, proto::upstream_error(format)));
        })
        .await;
        assert_eq!(trip.reply.status, 429, "{route:?}: {}", trip.reply.body);
        let message = proto::client_error_message(route.client, &trip.reply);
        assert!(
            message.contains(proto::ERROR_MESSAGE),
            "{route:?}: upstream error message lost: {}",
            trip.reply.body
        );
        harness::assert_no_secret(&trip.reply, expected_key(&trip.spec));
        assert_logged(&route, &trip, 429, false);
    }

    /// Codex declares MCP tools as a private Responses `namespace` group.
    /// Upstreams that understand it get it verbatim; every other upstream gets
    /// flat function tools, and the client must get the call back under its
    /// original namespace and bare name.
    pub async fn mcp_namespace(route: Route, stream: bool) {
        const NAMESPACE: &str = "mcp__weather__";
        const CHILD: &str = "get_forecast";
        assert_eq!(
            route.client,
            Format::Responses,
            "{route:?}: namespaces are a Responses feature"
        );
        let ask = Ask {
            stream,
            ..Ask::default()
        };
        let mut body = proto::client_request(route.client, route.client_model(), ask);
        body["tools"] = serde_json::json!([{
            "type": "namespace",
            "name": NAMESPACE,
            "description": "Weather MCP server",
            "tools": [{"type": "function", "name": CHILD, "description": "Forecast",
                       "parameters": {"type": "object", "properties": {"city": {"type": "string"}}}}]
        }]);
        let format = route.upstream_format();
        let trip = trip_with_body(route, stream, body, |upstream, _| {
            upstream.reply(Script::From(std::sync::Arc::new(move |seen: &Seen| {
                let verbatim = seen.body["tools"]
                    .as_array()
                    .is_some_and(|tools| tools.iter().any(|tool| tool["type"] == "namespace"));
                let name = if verbatim {
                    CHILD.to_string()
                } else {
                    let tools = proto::upstream_request(format, seen).tools;
                    assert_eq!(tools.len(), 1, "flattened tools: {tools:?}");
                    tools[0].clone()
                };
                let (json, sse) = proto::upstream_reply(format, MODEL, Answer::ToolCall, &name);
                if !verbatim {
                    return Script::ByStream(json, sse);
                }
                // A namespace-aware upstream answers with the namespace attached.
                let tag = |text: String| {
                    text.replace(
                        &format!("\"name\":\"{CHILD}\""),
                        &format!("\"name\":\"{CHILD}\",\"namespace\":\"{NAMESPACE}\""),
                    )
                };
                Script::ByStream(
                    serde_json::from_str(&tag(json.to_string())).unwrap(),
                    tag(sse),
                )
            })));
        })
        .await;
        trip.reply.ok();
        assert_streamed(&route, ask, &trip.reply);
        let request = trip.upstream(&route);
        assert_upstream_basics(&route, &trip, &request);
        let raw = &trip.seen[0].body["tools"];
        let verbatim = raw
            .as_array()
            .is_some_and(|tools| tools.iter().any(|tool| tool["type"] == "namespace"));
        if !verbatim {
            assert!(
                request
                    .tools
                    .iter()
                    .all(|name| name.len() <= 64 && name.contains(CHILD)),
                "{route:?}: flattened MCP tool {:?}",
                request.tools
            );
        }
        // Every function_call the client sees, as (namespace, name).
        let items: Vec<Value> = if trip.reply.content_type().contains("text/event-stream") {
            harness::parse_sse(&trip.reply.body)
                .into_iter()
                .filter_map(|(_, data)| {
                    (data["type"] == "response.output_item.done").then(|| data["item"].clone())
                })
                .collect()
        } else {
            trip.reply.json()["output"]
                .as_array()
                .cloned()
                .unwrap_or_default()
        };
        let calls: Vec<(String, String)> = items
            .iter()
            .filter(|item| item["type"] == "function_call")
            .map(|item| {
                (
                    item["namespace"].as_str().unwrap_or_default().to_string(),
                    item["name"].as_str().unwrap_or_default().to_string(),
                )
            })
            .collect();
        assert_eq!(
            calls,
            vec![(NAMESPACE.to_string(), CHILD.to_string())],
            "{route:?}: client must see the call under its namespace; {}",
            trip.reply.body
        );
    }

    /// The first provider fails; the queued second one answers.
    pub async fn failover(route: Route) {
        let upstream = Upstream::start().await;
        let first = Spec::new("primary", route.upstream, &upstream.base("primary")).model(MODEL);
        let second =
            Spec::new("secondary", route.upstream, &upstream.base("secondary")).model(MODEL);
        let proxy = Proxy::start_with(
            route.app(),
            vec![
                spec::provider(route.app(), &first),
                spec::provider(route.app(), &second),
            ],
            ProxyOptions {
                failover: true,
                listen_all: false,
            },
        )
        .await;
        upstream.reply(Script::Text(503, "primary unavailable".into()));
        let (json, sse) =
            proto::upstream_reply(route.upstream_format(), MODEL, Answer::Text, proto::TOOL);
        upstream.reply(Script::ByStream(json, sse));
        let body = proto::client_request(route.client, route.client_model(), Ask::default());
        let reply = proxy
            .post(&route.client_path(false), &route.client_headers(), &body)
            .await;
        let seen = upstream.seen();
        proxy.stop().await;
        reply.ok();
        let paths: Vec<&str> = seen.iter().map(|seen| seen.path.as_str()).collect();
        assert_eq!(paths.len(), 2, "{route:?}: {paths:?}");
        assert!(paths[0].starts_with("/primary"), "{route:?}: {paths:?}");
        assert!(paths[1].starts_with("/secondary"), "{route:?}: {paths:?}");
        assert!(
            seen[1]
                .header("authorization")
                .or(seen[1].header("x-api-key"))
                .or(seen[1].header("x-goog-api-key"))
                .is_some_and(|value| value.ends_with(&second.api_key)),
            "{route:?}: failover must use the second provider's key"
        );
        let reply = proto::client_reply(route.client, &reply);
        assert_eq!(reply.text, proto::REPLY_TEXT, "{route:?}");
    }
}

/// Generate the scenario tests for one route.
macro_rules! route {
    ($name:ident, $app:expr, $client:expr, $upstream:expr) => {
        mod $name {
            use super::*;
            const ROUTE: Route = Route::new($app, $client, $upstream);

            #[tokio::test]
            async fn text() {
                scenarios::text(ROUTE, false).await
            }
            #[tokio::test]
            async fn text_stream() {
                scenarios::text(ROUTE, true).await
            }
            #[tokio::test]
            async fn split_body() {
                scenarios::split_body(ROUTE).await
            }
            #[tokio::test]
            async fn tool_call() {
                scenarios::tool_call(ROUTE, false).await
            }
            #[tokio::test]
            async fn tool_call_stream() {
                scenarios::tool_call(ROUTE, true).await
            }
            #[tokio::test]
            async fn parallel_tool_calls() {
                scenarios::parallel_tool_calls(ROUTE, false).await
            }
            #[tokio::test]
            async fn parallel_tool_calls_stream() {
                scenarios::parallel_tool_calls(ROUTE, true).await
            }
            #[tokio::test]
            async fn long_tool_name() {
                scenarios::long_tool_name(ROUTE, false).await
            }
            #[tokio::test]
            async fn long_tool_name_stream() {
                scenarios::long_tool_name(ROUTE, true).await
            }
            #[tokio::test]
            async fn tool_history() {
                scenarios::tool_history(ROUTE).await
            }
            #[tokio::test]
            async fn reasoning() {
                scenarios::reasoning(ROUTE, false).await
            }
            #[tokio::test]
            async fn reasoning_stream() {
                scenarios::reasoning(ROUTE, true).await
            }
            #[tokio::test]
            async fn reasoning_history() {
                scenarios::reasoning_history(ROUTE, false).await
            }
            #[tokio::test]
            async fn reasoning_history_stream() {
                scenarios::reasoning_history(ROUTE, true).await
            }
            #[tokio::test]
            async fn image() {
                scenarios::image(ROUTE).await
            }
            #[tokio::test]
            async fn upstream_error() {
                scenarios::upstream_error(ROUTE, false).await
            }
            #[tokio::test]
            async fn upstream_error_stream() {
                scenarios::upstream_error(ROUTE, true).await
            }
        }
    };
}

// Claude Code: Anthropic Messages client.
route!(
    claude_to_anthropic,
    "claude",
    Format::Anthropic,
    Up::Anthropic
);
route!(claude_to_chat, "claude", Format::Anthropic, Up::OpenAiChat);
route!(
    claude_to_responses,
    "claude",
    Format::Anthropic,
    Up::OpenAiResponses
);
route!(claude_to_gemini, "claude", Format::Anthropic, Up::Gemini);
route!(
    claude_to_codex_oauth,
    "claude",
    Format::Anthropic,
    Up::CodexOAuth
);
route!(
    claude_to_xai_oauth,
    "claude",
    Format::Anthropic,
    Up::XaiOAuth
);
route!(claude_to_copilot, "claude", Format::Anthropic, Up::Copilot);

// Codex: OpenAI Responses client.
route!(
    codex_to_responses,
    "codex",
    Format::Responses,
    Up::OpenAiResponses
);
route!(codex_to_chat, "codex", Format::Responses, Up::OpenAiChat);
route!(
    codex_to_anthropic,
    "codex",
    Format::Responses,
    Up::Anthropic
);
route!(codex_to_xai_oauth, "codex", Format::Responses, Up::XaiOAuth);

// Grok Build: OpenAI Responses client.
route!(
    grok_to_responses,
    "grokbuild",
    Format::Responses,
    Up::OpenAiResponses
);
route!(grok_to_chat, "grokbuild", Format::Responses, Up::OpenAiChat);
route!(
    grok_to_anthropic,
    "grokbuild",
    Format::Responses,
    Up::Anthropic
);
route!(
    grok_to_codex_oauth,
    "grokbuild",
    Format::Responses,
    Up::CodexOAuth
);
route!(
    grok_to_xai_oauth,
    "grokbuild",
    Format::Responses,
    Up::XaiOAuth
);

// Gemini CLI: Gemini client.
route!(gemini_to_gemini, "gemini", Format::Gemini, Up::Gemini);

// Antigravity: OpenAI Chat client for gateways, Gemini client for Gemini.
route!(agy_to_chat, "agy", Format::Chat, Up::OpenAiChat);
route!(agy_to_anthropic, "agy", Format::Chat, Up::Anthropic);
route!(agy_to_gemini, "agy", Format::Gemini, Up::Gemini);
route!(agy_to_codex_oauth, "agy", Format::Chat, Up::CodexOAuth);
route!(agy_to_xai_oauth, "agy", Format::Chat, Up::XaiOAuth);

/// Thinking-capable Chat vendors (DeepSeek, Kimi, MiMo, ...) reject a tool
/// turn whose reasoning is missing, so Claude to Chat replays it for them.
#[tokio::test]
async fn claude_chat_replays_reasoning_for_reasoning_vendor() {
    let route = Route::new("claude", Format::Anthropic, Up::OpenAiChat);
    let conversation =
        converse_with_dialect(route, "deepseek-v4", Some(Dialect::DeepSeek), false, false).await;
    conversation.second.ok();
    let request = conversation.followup(&route);
    assert_eq!(request.history_reasoning, proto::REASONING, "{request:?}");
}

mod mcp_namespace {
    use super::*;

    macro_rules! namespace_route {
        ($name:ident, $stream_name:ident, $app:expr, $upstream:expr) => {
            #[tokio::test]
            async fn $name() {
                scenarios::mcp_namespace(Route::new($app, Format::Responses, $upstream), false)
                    .await
            }
            #[tokio::test]
            async fn $stream_name() {
                scenarios::mcp_namespace(Route::new($app, Format::Responses, $upstream), true).await
            }
        };
    }

    namespace_route!(
        codex_to_responses,
        codex_to_responses_stream,
        "codex",
        Up::OpenAiResponses
    );
    namespace_route!(codex_to_chat, codex_to_chat_stream, "codex", Up::OpenAiChat);
    namespace_route!(
        codex_to_anthropic,
        codex_to_anthropic_stream,
        "codex",
        Up::Anthropic
    );
    namespace_route!(
        codex_to_xai_oauth,
        codex_to_xai_oauth_stream,
        "codex",
        Up::XaiOAuth
    );
    namespace_route!(
        grok_to_responses,
        grok_to_responses_stream,
        "grokbuild",
        Up::OpenAiResponses
    );
    namespace_route!(
        grok_to_chat,
        grok_to_chat_stream,
        "grokbuild",
        Up::OpenAiChat
    );
    namespace_route!(
        grok_to_anthropic,
        grok_to_anthropic_stream,
        "grokbuild",
        Up::Anthropic
    );
    namespace_route!(
        grok_to_codex_oauth,
        grok_to_codex_oauth_stream,
        "grokbuild",
        Up::CodexOAuth
    );
    namespace_route!(
        grok_to_xai_oauth,
        grok_to_xai_oauth_stream,
        "grokbuild",
        Up::XaiOAuth
    );
}

mod failover_reasoning {
    use super::*;

    #[tokio::test]
    async fn claude_anthropic() {
        scenarios::failover_reasoning(Route::new("claude", Format::Anthropic, Up::Anthropic)).await
    }
    #[tokio::test]
    async fn claude_responses() {
        scenarios::failover_reasoning(Route::new("claude", Format::Anthropic, Up::OpenAiResponses))
            .await
    }
    #[tokio::test]
    async fn claude_gemini() {
        scenarios::failover_reasoning(Route::new("claude", Format::Anthropic, Up::Gemini)).await
    }
    #[tokio::test]
    async fn claude_chat() {
        scenarios::failover_reasoning(Route::new("claude", Format::Anthropic, Up::OpenAiChat)).await
    }
    #[tokio::test]
    async fn codex_responses() {
        scenarios::failover_reasoning(Route::new("codex", Format::Responses, Up::OpenAiResponses))
            .await
    }
    #[tokio::test]
    async fn codex_anthropic() {
        scenarios::failover_reasoning(Route::new("codex", Format::Responses, Up::Anthropic)).await
    }
    #[tokio::test]
    async fn codex_chat() {
        scenarios::failover_reasoning(Route::new("codex", Format::Responses, Up::OpenAiChat)).await
    }
    #[tokio::test]
    async fn gemini() {
        scenarios::failover_reasoning(Route::new("gemini", Format::Gemini, Up::Gemini)).await
    }
    #[tokio::test]
    async fn agy_anthropic() {
        scenarios::failover_reasoning(Route::new("agy", Format::Chat, Up::Anthropic)).await
    }
    #[tokio::test]
    async fn agy_gemini() {
        scenarios::failover_reasoning(Route::new("agy", Format::Gemini, Up::Gemini)).await
    }
}

mod failover {
    use super::*;

    #[tokio::test]
    async fn claude() {
        scenarios::failover(Route::new("claude", Format::Anthropic, Up::OpenAiChat)).await
    }
    #[tokio::test]
    async fn codex() {
        scenarios::failover(Route::new("codex", Format::Responses, Up::OpenAiChat)).await
    }
    #[tokio::test]
    async fn grok() {
        scenarios::failover(Route::new(
            "grokbuild",
            Format::Responses,
            Up::OpenAiResponses,
        ))
        .await
    }
    #[tokio::test]
    async fn gemini() {
        scenarios::failover(Route::new("gemini", Format::Gemini, Up::Gemini)).await
    }
    #[tokio::test]
    async fn agy() {
        scenarios::failover(Route::new("agy", Format::Chat, Up::Anthropic)).await
    }
}

/// Apps the proxy does not take over reach a subscription card at its
/// address, `/p/<app>/<id>/v1/responses`: the request goes to that card's
/// subscription with its token, whatever the app's current provider is.
/// Other apps, other keys and web pages are refused.
#[tokio::test]
async fn a_card_address_serves_that_cards_subscription() {
    const KEY: (&str, &str) = ("authorization", "Bearer cc-switch-tui");
    for upstream_kind in [Up::CodexOAuth, Up::XaiOAuth] {
        let upstream = Upstream::start().await;
        let spec = Spec::new("primary", upstream_kind, &upstream.base("primary")).model(MODEL);
        let proxy = Proxy::start(
            AppType::OpenCode,
            vec![spec::provider(AppType::Claude, &spec)],
        )
        .await;
        wire_subscription(upstream_kind, &upstream.base("primary"));
        let (json, sse) =
            proto::upstream_reply(Format::Responses, MODEL, Answer::Text, proto::TOOL);
        upstream.reply(Script::ByStream(json, sse));
        let body = proto::client_request(Format::Responses, MODEL, Ask::default());
        let reply = proxy
            .post("/p/opencode/primary/v1/responses", &[KEY], &body)
            .await;
        reply.ok();
        let seen = upstream.seen();
        assert_eq!(seen.len(), 1, "{upstream_kind:?}: {seen:#?}");
        let auth = seen[0].header("authorization").unwrap_or_default();
        assert!(
            auth.ends_with(SUBSCRIPTION_TOKEN),
            "{upstream_kind:?}: upstream got {auth}"
        );
        for (path, headers, status) in [
            ("/p/opencode/no-such-card/v1/responses", vec![KEY], 404),
            (
                "/p/opencode/primary/v1/responses",
                vec![("authorization", "Bearer other")],
                404,
            ),
            ("/p/claude/primary/v1/responses", vec![KEY], 404),
            (
                "/p/opencode/primary/v1/responses",
                vec![KEY, ("origin", "https://example.com")],
                403,
            ),
        ] {
            let refused = proxy.post(path, &headers, &body).await;
            assert_eq!(refused.status, status, "{path} {headers:?}");
        }
        assert_eq!(
            upstream.seen().len(),
            1,
            "a refused request reached upstream"
        );
        proxy.stop().await;
    }
}

/// The card key is public, so a card address answers only this machine,
/// even when the proxy listens on every interface.
#[tokio::test]
async fn a_card_address_refuses_other_machines() {
    // This machine's own non-loopback address, reached like a LAN peer.
    let Some(lan) = std::net::UdpSocket::bind("0.0.0.0:0")
        .and_then(|socket| {
            socket.connect("192.0.2.1:9")?;
            socket.local_addr()
        })
        .ok()
        .map(|addr| addr.ip())
        .filter(|ip| !ip.is_loopback() && !ip.is_unspecified())
    else {
        eprintln!("no non-loopback interface; skipping");
        return;
    };
    let upstream = Upstream::start().await;
    let spec = Spec::new("primary", Up::CodexOAuth, &upstream.base("primary")).model(MODEL);
    let proxy = Proxy::start_with(
        AppType::OpenCode,
        vec![spec::provider(AppType::Claude, &spec)],
        ProxyOptions {
            failover: false,
            listen_all: true,
        },
    )
    .await;
    wire_subscription(Up::CodexOAuth, &upstream.base("primary"));
    let port = proxy.origin.rsplit(':').next().unwrap().to_string();
    let body = proto::client_request(Format::Responses, MODEL, Ask::default());
    let reply = reqwest::Client::new()
        .post(format!(
            "http://{lan}:{port}/p/opencode/primary/v1/responses"
        ))
        .header("authorization", "Bearer cc-switch-tui")
        .json(&body)
        .send()
        .await
        .expect("send request from the LAN address");
    assert_eq!(reply.status().as_u16(), 403);
    assert!(
        upstream.seen().is_empty(),
        "a refused request reached upstream"
    );
    proxy.stop().await;
}

/// The proxy adds stored keys and sign-ins to whatever reaches it, so a web
/// page may not use it: a request with `Origin`, or one from this machine
/// that names another host (DNS rebinding), is refused before it goes
/// upstream. Agents send neither.
#[tokio::test]
async fn web_pages_cannot_use_the_proxy() {
    let upstream = Upstream::start().await;
    let spec = Spec::new("primary", Up::OpenAiResponses, &upstream.base("primary")).model(MODEL);
    let proxy = Proxy::start(AppType::Codex, vec![spec::provider(AppType::Codex, &spec)]).await;
    let body = proto::client_request(Format::Responses, MODEL, Ask::default());
    for headers in [
        vec![("origin", "https://example.com")],
        vec![("origin", "null")],
        vec![("host", "rebind.example.com")],
    ] {
        let refused = proxy.post("/v1/responses", &headers, &body).await;
        assert_eq!(refused.status, 403, "{headers:?}: {}", refused.body);
    }
    assert!(
        upstream.seen().is_empty(),
        "a refused request reached upstream"
    );
    let (json, sse) = proto::upstream_reply(Format::Responses, MODEL, Answer::Text, proto::TOOL);
    upstream.reply(Script::ByStream(json, sse));
    proxy
        .post("/v1/responses", &[("host", "localhost")], &body)
        .await
        .ok();
    assert_eq!(upstream.seen().len(), 1);
    proxy.stop().await;
}

/// A provider whose URL names the proxy itself would loop every request
/// back in; the proxy refuses it instead of forwarding.
#[tokio::test]
async fn a_provider_pointing_at_the_proxy_is_refused() {
    let upstream = Upstream::start().await;
    let spec = Spec::new("primary", Up::OpenAiResponses, &upstream.base("primary")).model(MODEL);
    let proxy = Proxy::start(AppType::Codex, vec![spec::provider(AppType::Codex, &spec)]).await;
    let looped = Spec::new(
        "primary",
        Up::OpenAiResponses,
        &format!("{}/v1", proxy.origin),
    )
    .model(MODEL);
    let mut provider = spec::provider(AppType::Codex, &looped);
    provider.sort_index = Some(0);
    proxy
        .db
        .save_provider(AppType::Codex.as_str(), &provider)
        .expect("point the provider at the proxy");
    let body = proto::client_request(Format::Responses, MODEL, Ask::default());
    let reply = tokio::time::timeout(
        std::time::Duration::from_secs(20),
        proxy.post("/v1/responses", &[], &body),
    )
    .await
    .expect("the proxy answers instead of looping");
    assert_eq!(reply.status, 400, "{}", reply.body);
    assert!(reply.body.contains("own proxy"), "{}", reply.body);
    proxy.stop().await;
}

#[tokio::test]
async fn native_history_stays_isolated_after_switching() {
    for stream in [false, true] {
        for route in [
            Route::new("claude", Format::Anthropic, Up::Anthropic),
            Route::new("codex", Format::Responses, Up::OpenAiResponses),
        ] {
            let upstream = Upstream::start().await;
            let providers = ["primary", "secondary"]
                .into_iter()
                .map(|id| {
                    spec::provider(
                        route.app(),
                        &Spec::new(id, route.upstream, &upstream.base(id)).model(MODEL),
                    )
                })
                .collect();
            let proxy = Proxy::start(route.app(), providers).await;
            let format = route.upstream_format();
            for answer in [
                Answer::ReasoningThenToolCall,
                Answer::Text,
                Answer::Text,
                Answer::Text,
            ] {
                let (json, sse) = proto::upstream_reply(format, MODEL, answer, proto::TOOL);
                upstream.reply(Script::ByStream(json, sse));
            }
            let request = proto::client_request(
                route.client,
                route.client_model(),
                Ask {
                    stream,
                    tools: true,
                    reasoning: true,
                    ..Ask::default()
                },
            );
            let first = proxy
                .post(
                    &route.client_path(stream),
                    &route.client_headers(),
                    &request,
                )
                .await;
            first.ok();
            let mut next = proto::followup(route.client, &request, &first);
            proxy
                .db
                .set_current_provider(route.app_key, "secondary")
                .unwrap();
            let second = proxy
                .post(&route.client_path(false), &route.client_headers(), &next)
                .await;
            second.ok();
            if route.app_key == "claude" {
                let items = next["messages"].as_array_mut().unwrap();
                items.push(
                    serde_json::json!({"role":"assistant", "content":second.json()["content"]}),
                );
                items.push(serde_json::json!({"role":"user","content":"Next question"}));
            } else {
                let items = next["input"].as_array_mut().unwrap();
                items.extend(second.json()["output"].as_array().unwrap().iter().cloned());
                items.push(serde_json::json!({"role":"user","content":"Next question"}));
            }
            proxy
                .post(&route.client_path(false), &route.client_headers(), &next)
                .await
                .ok();
            proxy
                .db
                .set_current_provider(route.app_key, "primary")
                .unwrap();
            proxy
                .post(&route.client_path(false), &route.client_headers(), &next)
                .await
                .ok();
            let seen = upstream.seen();
            assert_eq!(seen.len(), 4);
            for (turn, request) in seen[1..].iter().enumerate() {
                let path = if turn < 2 { "/secondary" } else { "/primary" };
                assert!(request.path.starts_with(path));
                let summary = proto::upstream_request(format, request);
                assert!(
                    summary.history_reasoning_tokens.is_empty(),
                    "{route:?} turn {}: {summary:?}",
                    turn + 2
                );
            }
            proxy.stop().await;
        }
    }
}
