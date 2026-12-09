//! The conversion hub.
//!
//! Formats and dialects are nodes; a conversion is a pair of edges through the
//! IR: client format → IR → upstream format for the request, and back for the
//! reply or stream. Same-format traffic never enters the hub. An [`Exchange`]
//! is the per-request context both directions share (the client's tool
//! declarations, the route's capabilities, the session).

pub mod anthropic;
pub mod chat;
pub mod common;
#[cfg(test)]
mod edges;
pub mod envelope;
pub mod events;
pub mod gemini;
pub mod ir;
pub mod reasoning;
pub mod resolve;
pub mod responses;
#[cfg(test)]
mod round_trip;
pub mod scope;
pub mod stream;
pub mod tools;

use std::sync::Arc;

use bytes::Bytes;
use serde_json::Value;

use crate::app_config::AppType;
use crate::domain::{Dialect, DialectCaps, WireFormat};
use crate::proxy::error::ProxyError;
use crate::proxy::providers::gemini_shadow::GeminiShadowStore;

use events::Aggregator;
use ir::{IrError, Reply, Request};
use tools::ToolRegistry;

/// What the caller knows about the route before the request is converted.
#[derive(Clone)]
pub struct Route {
    pub app: AppType,
    pub client: WireFormat,
    pub upstream: WireFormat,
    pub dialect: Dialect,
    pub caps: DialectCaps,
    pub provider_id: String,
    /// The client's own conversation id, when it sent one.
    pub session_id: Option<String>,
    /// Output ceiling when the client sends none.
    pub default_max_tokens: u64,
    /// Provider override of the output ceiling.
    pub max_tokens_override: Option<u64>,
    /// Effort levels the model's catalog entry lists (`EffortValues::Catalog`).
    pub effort_levels: Option<Vec<String>>,
    pub gemini_shadow: Option<Arc<GeminiShadowStore>>,
    /// `prompt_cache_key` the route sends to Chat upstreams.
    pub prompt_cache_key: Option<String>,
}

impl Route {
    pub fn new(app: AppType, client: WireFormat, upstream: WireFormat) -> Self {
        Self {
            app,
            client,
            upstream,
            dialect: Dialect::Standard,
            caps: Dialect::Standard.caps(upstream),
            provider_id: String::new(),
            session_id: None,
            default_max_tokens: 8192,
            max_tokens_override: None,
            effort_levels: None,
            gemini_shadow: None,
            prompt_cache_key: None,
        }
    }

    /// The provider reasoning envelopes are bound to; `None` (no provider id,
    /// as in the conversion tests) leaves envelopes unbound.
    pub fn scoped_provider(&self) -> Option<&str> {
        (!self.provider_id.is_empty()).then_some(self.provider_id.as_str())
    }

    /// Claude Code is the client (its quirks apply to replies).
    pub fn claude_code(&self) -> bool {
        self.app == AppType::Claude
    }
}

/// Per-request state shared by the request and reply edges.
#[derive(Clone)]
pub struct Exchange {
    pub route: Route,
    pub tools: ToolRegistry,
    /// Model the client asked for.
    pub client_model: String,
}

impl std::fmt::Debug for Exchange {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("Exchange")
            .field("client", &self.route.client)
            .field("upstream", &self.route.upstream)
            .field("provider", &self.route.provider_id)
            .finish_non_exhaustive()
    }
}

impl Exchange {
    pub fn client(&self) -> WireFormat {
        self.route.client
    }

    pub fn upstream(&self) -> WireFormat {
        self.route.upstream
    }
}

fn decode_request(format: WireFormat, body: Value, route: &Route) -> Result<Request, ProxyError> {
    match format {
        WireFormat::Anthropic => anthropic::decode_request(body, route),
        WireFormat::OpenAiChat => chat::decode_request(body, route),
        WireFormat::OpenAiResponses => responses::decode_request(body, route),
        WireFormat::Gemini => gemini::decode_request(body, route),
    }
}

fn encode_request(request: &Request, ex: &Exchange) -> Result<Value, ProxyError> {
    match ex.upstream() {
        WireFormat::Anthropic => anthropic::encode_request(request, ex),
        WireFormat::OpenAiChat => chat::encode_request(request, ex),
        WireFormat::OpenAiResponses => responses::encode_request(request, ex),
        WireFormat::Gemini => gemini::encode_request(request, ex),
    }
}

/// Decodes a reply body of `format`.
pub fn decode_reply(format: WireFormat, body: Value, ex: &Exchange) -> Result<Reply, ProxyError> {
    match format {
        WireFormat::Anthropic => anthropic::decode_reply(body, ex),
        WireFormat::OpenAiChat => chat::decode_reply(body, ex),
        WireFormat::OpenAiResponses => responses::decode_reply(body, ex),
        WireFormat::Gemini => gemini::decode_reply(body, ex),
    }
}

/// Encodes a reply for the client.
pub fn encode_reply(reply: &Reply, ex: &Exchange) -> Result<Value, ProxyError> {
    match ex.client() {
        WireFormat::Anthropic => anthropic::encode_reply(reply, ex),
        WireFormat::OpenAiChat => chat::encode_reply(reply, ex),
        WireFormat::OpenAiResponses => responses::encode_reply(reply, ex),
        WireFormat::Gemini => gemini::encode_reply(reply, ex),
    }
}

/// Reads an error body of `format` (or any recognizable shape).
pub fn decode_error(format: WireFormat, status: u16, body: &[u8]) -> IrError {
    let value: Option<Value> = serde_json::from_slice(body).ok();
    let mut error = match (&value, format) {
        (Some(value), _) => common_error(status, value),
        (None, _) => None,
    }
    .unwrap_or_else(|| {
        let text = String::from_utf8_lossy(body).trim().to_string();
        IrError::new(
            status,
            IrError::kind_for_status(status),
            if text.is_empty() {
                format!("upstream returned HTTP {status}")
            } else {
                text
            },
        )
    });
    if error.status == 0 {
        error.status = status;
    }
    error
}

fn common_error(status: u16, value: &Value) -> Option<IrError> {
    // OpenAI and Anthropic shapes, Gemini `error.status`, MiniMax
    // `base_resp`, FastAPI-style `detail`.
    if let Some(error) = value.get("error") {
        let message = error
            .get("message")
            .and_then(Value::as_str)
            .map(str::to_string)
            .or_else(|| error.as_str().map(str::to_string))
            .unwrap_or_else(|| error.to_string());
        let kind = error
            .get("type")
            .and_then(Value::as_str)
            .or_else(|| error.get("status").and_then(Value::as_str))
            .map(|kind| kind.to_ascii_lowercase())
            .unwrap_or_else(|| IrError::kind_for_status(status).to_string());
        let code = error.get("code").and_then(|code| match code {
            Value::String(text) => Some(text.clone()),
            Value::Number(number) => Some(number.to_string()),
            _ => None,
        });
        return Some(IrError {
            status,
            kind,
            message,
            code,
        });
    }
    if let Some(base) = value.get("base_resp") {
        let code = base.get("status_code").and_then(Value::as_i64).unwrap_or(0);
        if code != 0 {
            let message = base
                .get("status_msg")
                .and_then(Value::as_str)
                .unwrap_or("upstream error")
                .to_string();
            return Some(IrError {
                status: if status < 400 { 502 } else { status },
                kind: "api_error".into(),
                message,
                code: Some(code.to_string()),
            });
        }
    }
    if let Some(detail) = value.get("detail") {
        let message = detail
            .as_str()
            .map(str::to_string)
            .unwrap_or_else(|| detail.to_string());
        return Some(IrError::new(
            status,
            IrError::kind_for_status(status),
            message,
        ));
    }
    if let Some(message) = value.get("message").and_then(Value::as_str) {
        if status >= 400 {
            return Some(IrError::new(
                status,
                IrError::kind_for_status(status),
                message,
            ));
        }
    }
    None
}

/// An error in the client's format.
pub fn encode_error(format: WireFormat, error: &IrError) -> Value {
    match format {
        WireFormat::Anthropic => anthropic::encode_error(error),
        WireFormat::Gemini => gemini::encode_error(error),
        WireFormat::OpenAiChat | WireFormat::OpenAiResponses => serde_json::json!({
            "error": {
                "message": error.message,
                "type": error.kind,
                "code": error.code,
                "param": null,
            }
        }),
    }
}

/// Converts a client request for the upstream. Returns the upstream body and
/// the exchange the reply edges need.
pub fn convert_request(route: Route, mut body: Value) -> Result<(Value, Exchange), ProxyError> {
    if let Some(provider_id) = route.scoped_provider() {
        // Only this provider's own reasoning envelopes may reach it.
        scope::admit(&mut body, provider_id);
    }
    let client_model = body
        .get("model")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_string();
    let mut request = decode_request(route.client, body, &route)?;
    let mut tools = ToolRegistry::from_tools(&request.tools)?;
    tools.add_declared(&responses::declared_tools(&request))?;
    common::validate_calls(&request.items)?;
    common::drop_empty_text(&mut request.items);
    if route.upstream != WireFormat::OpenAiResponses {
        // Responses upstreams pair results themselves; every other format
        // rejects unpaired tool history.
        common::prune_tool_history(&mut request.items)?;
    }
    let ex = Exchange {
        client_model,
        tools,
        route,
    };
    let body = encode_request(&request, &ex)?;
    Ok((body, ex))
}

impl Exchange {
    /// Converts an upstream JSON reply for the client.
    pub fn convert_reply(&self, body: Value) -> Result<Value, ProxyError> {
        let reply = decode_reply(self.upstream(), body, self)?;
        if let ir::Status::Failed(error) = &reply.status {
            return Err(ProxyError::UpstreamError {
                status: error.status.max(400),
                body: Some(encode_error(self.client(), error).to_string()),
            });
        }
        self.encode_client_reply(&reply)
    }

    /// Encodes a reply for the client, binding its envelopes to the provider.
    fn encode_client_reply(&self, reply: &Reply) -> Result<Value, ProxyError> {
        let value = encode_reply(reply, self)?;
        Ok(match self.scope_tag() {
            Some(tag) => scope::bind_value(value, &tag),
            None => value,
        })
    }

    fn scope_tag(&self) -> Option<String> {
        self.route.scoped_provider().map(scope::tag)
    }

    /// Converts an upstream error body for the client.
    pub fn convert_error(&self, status: u16, body: &[u8]) -> Value {
        encode_error(self.client(), &decode_error(self.upstream(), status, body))
    }

    /// Aggregates an upstream SSE body into the client's JSON reply (ST6).
    pub fn aggregate(&self, body: &[u8]) -> Result<Value, ProxyError> {
        let mut decoder = stream::decoder(self);
        let mut parser = events::SseParser::default();
        let mut aggregator = Aggregator::default();
        let mut sink = Vec::new();
        for sse in parser.feed(body).into_iter().chain(parser.finish()) {
            decoder.feed(&sse, &mut sink);
        }
        decoder.finish(&mut sink);
        for event in sink {
            aggregator.push(event);
        }
        let reply = aggregator.finish();
        if let ir::Status::Failed(error) = &reply.status {
            return Err(ProxyError::UpstreamError {
                status: error.status.max(400),
                body: Some(encode_error(self.client(), error).to_string()),
            });
        }
        self.encode_client_reply(&reply)
    }

    /// Converts an upstream byte stream into the client's SSE stream.
    pub fn convert_stream<S, E>(
        self,
        upstream: S,
    ) -> impl futures::Stream<Item = Result<Bytes, std::io::Error>> + Send
    where
        S: futures::Stream<Item = Result<Bytes, E>> + Send + Unpin + 'static,
        E: std::fmt::Display + Send + 'static,
    {
        use futures::StreamExt;
        let tag = self.scope_tag();
        stream::convert(self, upstream).map(move |chunk| match (&tag, chunk) {
            (Some(tag), Ok(bytes)) => Ok(scope::bind(bytes, tag)),
            (_, chunk) => chunk,
        })
    }

    /// Re-encodes a converted client reply as the client's SSE stream, for a
    /// streaming client served from a buffered upstream body.
    pub fn reply_as_sse(&self, client_reply: &Value) -> Result<String, ProxyError> {
        let reply = decode_reply(self.client(), client_reply.clone(), self)?;
        let mut encoder = stream::encoder(self);
        let mut text = String::new();
        for event in events::replay(&reply) {
            encoder.encode(&event, &mut text);
        }
        Ok(text)
    }
}
