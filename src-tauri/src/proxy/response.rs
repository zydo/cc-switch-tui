use axum::{body::Body, http, response::Response};
use bytes::Bytes;
use futures::stream::StreamExt;
use serde_json::Value;
use std::{
    sync::{Arc, Mutex},
    time::Duration,
};

mod error_summary;
#[cfg(test)]
mod tests;

use self::error_summary::{summarize_upstream_body_bytes, summarize_upstream_json_value};
use super::{
    error::ProxyError,
    forwarder::LiveResponse,
    metrics::estimate_tokens_from_bytes,
    providers::codex_chat_history::{record_responses_sse_stream, CodexChatHistoryStore},
};

const HOP_BY_HOP_RESPONSE_HEADERS: &[&str] = &[
    "connection",
    "keep-alive",
    "proxy-authenticate",
    "proxy-authorization",
    "proxy-connection",
    "te",
    "trailer",
    "trailers",
    "transfer-encoding",
    "upgrade",
];

pub struct PreparedResponse {
    pub response: Response,
    pub stream_completion: Option<StreamCompletion>,
    pub estimated_output_tokens: u64,
    pub upstream_error_summary: Option<String>,
    pub body_bytes: Option<Bytes>,
}

impl PreparedResponse {
    fn buffered(
        response: Response,
        estimated_output_tokens: u64,
        upstream_error_summary: Option<String>,
        body_bytes: Bytes,
    ) -> Self {
        Self {
            response,
            stream_completion: None,
            estimated_output_tokens,
            upstream_error_summary,
            body_bytes: Some(body_bytes),
        }
    }

    fn streaming(response: Response, stream_completion: StreamCompletion) -> Self {
        Self {
            response,
            stream_completion: Some(stream_completion),
            estimated_output_tokens: 0,
            upstream_error_summary: None,
            body_bytes: None,
        }
    }
}

#[derive(Clone, Default)]
pub struct StreamCompletion {
    inner: Arc<Mutex<Option<Result<(), String>>>>,
}

impl StreamCompletion {
    pub fn record_success(&self) {
        let mut outcome = self.inner.lock().expect("lock stream completion");
        if outcome.is_none() {
            *outcome = Some(Ok(()));
        }
    }

    pub fn record_error(&self, message: String) {
        let mut outcome = self.inner.lock().expect("lock stream completion");
        if outcome.is_none() {
            *outcome = Some(Err(message));
        }
    }

    pub fn outcome(&self) -> Option<Result<(), String>> {
        self.inner.lock().expect("lock stream completion").clone()
    }
}

pub fn is_sse_response(response: &LiveResponse) -> bool {
    is_sse_headers(response.headers())
}

pub fn is_sse_headers(headers: &reqwest::header::HeaderMap) -> bool {
    headers
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(|ct| ct.contains("text/event-stream"))
        .unwrap_or(false)
}

pub(crate) fn response_too_large(limit: usize) -> ProxyError {
    ProxyError::RequestFailed(format!("buffered response exceeds {limit} bytes"))
}

#[derive(Debug)]
pub(crate) enum LimitedBodyError {
    Transport(reqwest::Error),
    TooLarge(usize),
}

/// Stop reading once `limit` bytes are in hand. A later chunk is not appended,
/// and the rest of the stream is left unread.
pub(crate) async fn collect_limited_body(
    mut stream: impl futures::Stream<Item = Result<Bytes, reqwest::Error>> + Unpin,
    limit: usize,
) -> Result<Bytes, LimitedBodyError> {
    let mut body = bytes::BytesMut::new();
    while let Some(chunk) = stream.next().await {
        let chunk = chunk.map_err(LimitedBodyError::Transport)?;
        if body.len().saturating_add(chunk.len()) > limit {
            return Err(LimitedBodyError::TooLarge(limit));
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body.freeze())
}

pub(crate) async fn read_limited_response_body(
    response: reqwest::Response,
    limit: usize,
) -> Result<Bytes, LimitedBodyError> {
    if response
        .content_length()
        .is_some_and(|length| length > limit as u64)
    {
        return Err(LimitedBodyError::TooLarge(limit));
    }
    collect_limited_body(response.bytes_stream(), limit).await
}

fn content_encoding(headers: &reqwest::header::HeaderMap) -> Option<String> {
    headers
        .get(reqwest::header::CONTENT_ENCODING)
        .and_then(|value| value.to_str().ok())
        .map(|value| value.trim().to_ascii_lowercase())
        .filter(|value| !value.is_empty() && value != "identity")
}

pub(crate) fn decode_buffered_response_body(
    headers: &mut reqwest::header::HeaderMap,
    raw_body: Bytes,
) -> Result<Bytes, ProxyError> {
    decode_buffered_response_body_limited(
        headers,
        raw_body,
        super::content_encoding::MAX_DECOMPRESSED_BODY_BYTES,
    )
}

pub(crate) fn decode_buffered_response_body_limited(
    headers: &mut reqwest::header::HeaderMap,
    raw_body: Bytes,
    max_output_bytes: usize,
) -> Result<Bytes, ProxyError> {
    if raw_body.len() > max_output_bytes {
        return Err(response_too_large(max_output_bytes));
    }
    let mut body = raw_body.clone();
    let mut decoded = false;

    if let Some(encoding) = content_encoding(headers) {
        match super::content_encoding::decompress_body_with_limit(
            &encoding,
            &raw_body,
            max_output_bytes,
        ) {
            Ok(Some(decompressed)) => {
                body = Bytes::from(decompressed);
                decoded = true;
            }
            Ok(None) => {
                log::warn!("unknown content-encoding: {encoding}, skipping decompression");
            }
            Err(super::content_encoding::DecompressError::TooLarge { limit }) => {
                return Err(response_too_large(limit));
            }
            Err(super::content_encoding::DecompressError::Io(error)) => {
                log::warn!("failed to decompress upstream response ({encoding}): {error}");
            }
        }
    }

    if decoded {
        headers.remove(reqwest::header::CONTENT_ENCODING);
        headers.remove(reqwest::header::CONTENT_LENGTH);
        headers.remove(reqwest::header::TRANSFER_ENCODING);
    }

    Ok(body)
}

pub async fn build_passthrough_response(
    response: LiveResponse,
    first_byte_timeout: Option<Duration>,
    idle_timeout: Option<Duration>,
) -> Result<PreparedResponse, ProxyError> {
    let status = response.status();

    if is_sse_response(&response) {
        let headers = response.headers().clone();
        let mut builder = Response::builder().status(status);
        copy_headers(&mut builder, &headers, false, false);
        let stream_completion = StreamCompletion::default();
        let stream = with_stream_timeouts(
            response.bytes_stream(),
            first_byte_timeout,
            idle_timeout,
            Some(stream_completion.clone()),
        );
        return builder
            .body(Body::from_stream(stream))
            .map(|response| PreparedResponse::streaming(response, stream_completion))
            .map_err(|error| {
                ProxyError::RequestFailed(format!("build streaming response failed: {error}"))
            });
    }

    let (headers, body) = read_decoded_buffered_response(response, first_byte_timeout).await?;
    let upstream_error_summary = if !status.is_success() {
        summarize_upstream_body_bytes(&body)
    } else {
        None
    };
    let estimated_output_tokens = estimate_tokens_from_bytes(&body);
    let mut builder = Response::builder().status(status);
    copy_headers(&mut builder, &headers, false, false);
    let response_bytes = body.clone();
    builder
        .body(Body::from(body))
        .map(|response| {
            PreparedResponse::buffered(
                response,
                estimated_output_tokens,
                upstream_error_summary,
                response_bytes,
            )
        })
        .map_err(|error| {
            ProxyError::RequestFailed(format!("build passthrough response failed: {error}"))
        })
}

/// Event names Grok Build's Responses client deserializes. Newer Codex events,
/// such as `response.metadata`, abort the client if they are forwarded.
const GROK_RESPONSE_EVENTS: &[&str] = &[
    "error",
    "response.code_interpreter_call.completed",
    "response.code_interpreter_call.in_progress",
    "response.code_interpreter_call.interpreting",
    "response.code_interpreter_call_code.delta",
    "response.code_interpreter_call_code.done",
    "response.completed",
    "response.content_part.added",
    "response.content_part.done",
    "response.created",
    "response.custom_tool_call_input.delta",
    "response.custom_tool_call_input.done",
    "response.failed",
    "response.file_search_call.completed",
    "response.file_search_call.in_progress",
    "response.file_search_call.searching",
    "response.function_call_arguments.delta",
    "response.function_call_arguments.done",
    "response.image_generation_call.completed",
    "response.image_generation_call.generating",
    "response.image_generation_call.in_progress",
    "response.image_generation_call.partial_image",
    "response.in_progress",
    "response.incomplete",
    "response.mcp_call.completed",
    "response.mcp_call.failed",
    "response.mcp_call.in_progress",
    "response.mcp_call_arguments.delta",
    "response.mcp_call_arguments.done",
    "response.mcp_list_tools.completed",
    "response.mcp_list_tools.failed",
    "response.mcp_list_tools.in_progress",
    "response.output_item.added",
    "response.output_item.done",
    "response.output_text.annotation.added",
    "response.output_text.delta",
    "response.output_text.done",
    "response.queued",
    "response.reasoning_summary_part.added",
    "response.reasoning_summary_part.done",
    "response.reasoning_summary_text.delta",
    "response.reasoning_summary_text.done",
    "response.reasoning_text.delta",
    "response.reasoning_text.done",
    "response.refusal.delta",
    "response.refusal.done",
    "response.web_search_call.completed",
    "response.web_search_call.in_progress",
    "response.web_search_call.searching",
];

fn grok_accepts_response_event(event: &str) -> bool {
    event.is_empty() || GROK_RESPONSE_EVENTS.binary_search(&event).is_ok()
}

/// Preserve the Responses wire stream while requiring a successful terminal event.
/// HTTP 200 and clean EOF alone do not mean the subscription generation succeeded.
fn observe_subscription_responses_stream(
    input: impl futures::Stream<Item = Result<Bytes, std::io::Error>> + Send + 'static,
    completion: StreamCompletion,
) -> impl futures::Stream<Item = Result<Bytes, std::io::Error>> + Send {
    async_stream::stream! {
        let mut buffer = String::new();
        let mut utf8 = Vec::new();
        // Upstreams may close right after the final block without its blank-line
        // terminator. A synthetic EOF chunk flushes that block before the
        // terminal check, mirroring the Responses-to-Anthropic stream.
        let stream = input
            .map(|chunk| (chunk, false))
            .chain(futures::stream::once(async {
                (Ok::<Bytes, std::io::Error>(Bytes::new()), true)
            }));
        tokio::pin!(stream);
        while let Some((chunk, is_eof)) = stream.next().await {
            let chunk = match chunk { Ok(chunk) => chunk, Err(error) => { completion.record_error(error.to_string()); yield Err(error); return; } };
            super::sse::append_utf8_safe(&mut buffer, &mut utf8, &chunk);
            if is_eof && !buffer.trim().is_empty() {
                buffer.push_str("\n\n");
            }
            let mut terminal = false;
            let mut failure = None;
            let mut kept = String::new();
            if buffer.len() > 8 * 1024 * 1024 { failure = Some(crate::t!("Responses SSE event exceeds limit", "Responses SSE 事件超过大小限制").to_string()); }
            while failure.is_none() {
                let Some(block) = super::sse::take_sse_block(&mut buffer) else { break; };
                let data = block.lines().filter_map(|line| super::sse::strip_sse_field(line,"data")).collect::<Vec<_>>().join("\n");
                if data.trim().is_empty() || data.trim() == "[DONE]" {
                    kept.push_str(&block);
                    kept.push_str("\n\n");
                    continue;
                }
                let value: Value = match serde_json::from_str(&data) { Ok(value) => value, Err(error) => { failure = Some(error.to_string()); break; } };
                let event = block.lines().find_map(|line| super::sse::strip_sse_field(line,"event")).map(str::trim).filter(|name| !name.is_empty()).or_else(||value.get("type").and_then(Value::as_str)).unwrap_or("");
                let response = value.get("response").unwrap_or(&value);
                if matches!(event,"response.failed"|"response.cancelled"|"error") || matches!(response["status"].as_str(), Some("failed"|"cancelled")) || response.get("error").is_some_and(|error| !error.is_null()) {
                    // A direct `error` event carries its text at the top level.
                    let message = response.pointer("/error/message").and_then(Value::as_str)
                        .or_else(|| response.get("message").and_then(Value::as_str))
                        .or_else(|| response.get("error").and_then(Value::as_str))
                        .unwrap_or(crate::t!("Subscription generation failed", "订阅请求生成失败"));
                    failure = Some(message.to_string());
                }
                if !grok_accepts_response_event(event) {
                    continue;
                }
                terminal |= matches!(event,"response.completed"|"response.incomplete");
                kept.push_str(&block);
                kept.push_str("\n\n");
            }
            if let Some(message) = failure {
                completion.record_error(message.clone());
                if !kept.is_empty() { yield Ok(bytes::Bytes::from(kept)); }
                yield Err(std::io::Error::other(message));
                return;
            }
            if terminal { completion.record_success(); }
            if !kept.is_empty() { yield Ok(bytes::Bytes::from(kept)); }
            if terminal { return; }
        }
        let message = crate::t!("Subscription stream ended before a terminal Responses event", "订阅响应流在结束事件之前中断").to_string();
        completion.record_error(message.clone());
        yield Err(std::io::Error::other(message));
    }
}

pub async fn build_grok_subscription_stream_response(
    response: LiveResponse,
    first_byte_timeout: Option<Duration>,
    idle_timeout: Option<Duration>,
) -> Result<PreparedResponse, ProxyError> {
    // Codex often omits `text/event-stream`. The body is still SSE, and Grok
    // rejects event types it does not know, so successful bodies are filtered.
    if !response.status().is_success() {
        return build_passthrough_response(response, first_byte_timeout, idle_timeout).await;
    }
    let mut builder = Response::builder().status(response.status());
    // Replace the upstream content type instead of adding a second SSE value.
    copy_headers(&mut builder, response.headers(), true, false);
    let completion = StreamCompletion::default();
    let stream = observe_subscription_responses_stream(
        with_stream_timeouts(
            response.bytes_stream(),
            first_byte_timeout,
            idle_timeout,
            None,
        ),
        completion.clone(),
    );
    builder
        .body(Body::from_stream(stream))
        .map(|response| PreparedResponse::streaming(response, completion))
        .map_err(|error| ProxyError::RequestFailed(error.to_string()))
}

pub fn build_buffered_passthrough_response(
    status: reqwest::StatusCode,
    headers: &reqwest::header::HeaderMap,
    body: Bytes,
) -> Result<PreparedResponse, ProxyError> {
    let upstream_error_summary = if !status.is_success() {
        summarize_upstream_body_bytes(&body)
    } else {
        None
    };
    let estimated_output_tokens = estimate_tokens_from_bytes(&body);
    let mut builder = Response::builder().status(status);
    copy_headers(&mut builder, headers, false, false);
    let response_bytes = body.clone();
    builder
        .body(Body::from(body))
        .map(|response| {
            PreparedResponse::buffered(
                response,
                estimated_output_tokens,
                upstream_error_summary,
                response_bytes,
            )
        })
        .map_err(|error| {
            ProxyError::RequestFailed(format!("build passthrough response failed: {error}"))
        })
}

pub fn build_buffered_json_response<F>(
    status: reqwest::StatusCode,
    headers: &reqwest::header::HeaderMap,
    body: Bytes,
    transform: F,
) -> Result<PreparedResponse, ProxyError>
where
    F: FnOnce(Value) -> Result<Value, ProxyError>,
{
    build_buffered_json_response_inner(status, headers, body, transform)
}

fn body_looks_like_sse(body: &str) -> bool {
    let trimmed = body.trim_start_matches('\u{feff}').trim_start();
    ["data:", "event:", "id:", "retry:", ":"]
        .iter()
        .any(|prefix| trimmed.starts_with(prefix))
}

fn with_stream_timeouts(
    stream: impl futures::Stream<Item = Result<Bytes, reqwest::Error>> + Send + 'static,
    first_byte_timeout: Option<Duration>,
    idle_timeout: Option<Duration>,
    stream_completion: Option<StreamCompletion>,
) -> impl futures::Stream<Item = Result<Bytes, std::io::Error>> + Send {
    async_stream::stream! {
        tokio::pin!(stream);
        let mut is_first_chunk = true;

        while let Some(next) = next_chunk_with_timeout(
            &mut stream,
            if is_first_chunk { first_byte_timeout } else { idle_timeout },
            if is_first_chunk {
                StreamTimeoutPhase::FirstByte
            } else {
                StreamTimeoutPhase::Idle
            },
        ).await {
            match next {
                Ok(chunk) => {
                    is_first_chunk = false;
                    yield Ok(chunk);
                }
                Err(error) => {
                    if let Some(stream_completion) = &stream_completion {
                        stream_completion.record_error(error.to_string());
                    }
                    yield Err(error);
                    return;
                }
            }
        }

        if let Some(stream_completion) = &stream_completion {
            stream_completion.record_success();
        }
    }
}

async fn read_buffered_body(
    response: LiveResponse,
    timeout_duration: Option<Duration>,
) -> Result<Bytes, ProxyError> {
    let read = async move {
        collect_limited_body(
            response.bytes_stream(),
            super::content_encoding::MAX_DECOMPRESSED_BODY_BYTES,
        )
        .await
        .map_err(|error| match error {
            LimitedBodyError::Transport(error) => {
                ProxyError::RequestFailed(format!("read response body failed: {error}"))
            }
            LimitedBodyError::TooLarge(limit) => response_too_large(limit),
        })
    };

    match timeout_duration {
        Some(timeout) => tokio::time::timeout(timeout, read).await.map_err(|_| {
            ProxyError::Timeout(StreamTimeoutPhase::FirstByte.error_message(timeout))
        })?,
        None => read.await,
    }
}

async fn read_decoded_buffered_response(
    response: LiveResponse,
    timeout_duration: Option<Duration>,
) -> Result<(reqwest::header::HeaderMap, Bytes), ProxyError> {
    let mut headers = response.headers().clone();
    let body = read_buffered_body(response, timeout_duration).await?;
    let body = decode_buffered_response_body(&mut headers, body)?;
    Ok((headers, body))
}

async fn next_chunk_with_timeout<S>(
    stream: &mut S,
    timeout_duration: Option<Duration>,
    phase: StreamTimeoutPhase,
) -> Option<Result<Bytes, std::io::Error>>
where
    S: futures::Stream<Item = Result<Bytes, reqwest::Error>> + Unpin,
{
    let next = match timeout_duration {
        Some(timeout) => match tokio::time::timeout(timeout, stream.next()).await {
            Ok(next) => next,
            Err(_) => {
                return Some(Err(std::io::Error::new(
                    std::io::ErrorKind::TimedOut,
                    phase.error_message(timeout),
                )));
            }
        },
        None => stream.next().await,
    };

    next.map(|result| result.map_err(std::io::Error::other))
}

#[derive(Clone, Copy)]
enum StreamTimeoutPhase {
    FirstByte,
    Idle,
}

impl StreamTimeoutPhase {
    fn error_message(self, timeout: Duration) -> String {
        let display_seconds = timeout.as_secs().max(u64::from(!timeout.is_zero()));
        match self {
            StreamTimeoutPhase::FirstByte => {
                format!("stream timeout after {}s", display_seconds)
            }
            StreamTimeoutPhase::Idle => {
                format!("stream idle timeout after {}s", display_seconds)
            }
        }
    }
}

fn copy_headers(
    builder: &mut http::response::Builder,
    headers: &reqwest::header::HeaderMap,
    force_sse_content_type: bool,
    strip_rebuilt_entity_headers: bool,
) {
    let connection_listed_headers: Vec<String> = headers
        .get_all(reqwest::header::CONNECTION)
        .iter()
        .filter_map(|value| value.to_str().ok())
        .flat_map(|value| value.split(','))
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(str::to_ascii_lowercase)
        .collect();

    for (key, value) in headers {
        let lower = key.as_str().to_ascii_lowercase();
        if lower == "content-length"
            || HOP_BY_HOP_RESPONSE_HEADERS.contains(&lower.as_str())
            || connection_listed_headers
                .iter()
                .any(|listed| listed == &lower)
            || (strip_rebuilt_entity_headers && lower == "content-encoding")
        {
            continue;
        }
        if force_sse_content_type && lower == "content-type" {
            continue;
        }
        *builder = std::mem::take(builder).header(key, value);
    }

    if force_sse_content_type {
        *builder = std::mem::take(builder).header("content-type", "text/event-stream");
    }
}

fn build_buffered_json_response_inner<F>(
    status: reqwest::StatusCode,
    headers: &reqwest::header::HeaderMap,
    body: Bytes,
    transform: F,
) -> Result<PreparedResponse, ProxyError>
where
    F: FnOnce(Value) -> Result<Value, ProxyError>,
{
    let upstream_body: Value = match serde_json::from_slice(&body) {
        Ok(body) => body,
        Err(_) if !status.is_success() => {
            return build_buffered_passthrough_response(status, headers, body);
        }
        Err(error) => {
            return Err(ProxyError::RequestFailed(format!(
                "parse upstream json failed: {error}"
            )));
        }
    };
    let upstream_error_summary = if !status.is_success() {
        summarize_upstream_json_value(&upstream_body)
    } else {
        None
    };
    let response_body = match transform(upstream_body) {
        Ok(body) => body,
        Err(error) if should_passthrough_transform_failure(status, &error) => {
            return build_buffered_passthrough_response(status, headers, body);
        }
        Err(error) => {
            if !status.is_success() {
                return Err(error);
            }
            return Err(ProxyError::RequestFailed(format!(
                "transform upstream json failed: {}",
                proxy_error_message(error)
            )));
        }
    };
    let response_body = match serde_json::to_vec(&response_body) {
        Ok(body) => body,
        Err(error) => {
            return Err(ProxyError::RequestFailed(format!(
                "serialize transformed json failed: {error}"
            )));
        }
    };
    let response_bytes = Bytes::from(response_body);
    let estimated_output_tokens = estimate_tokens_from_bytes(&response_bytes);

    // The rebuilt body is JSON whatever the upstream sent (an SSE stream is
    // aggregated here for non-streaming clients), so its own content type must
    // replace the upstream one rather than follow it as a second header.
    let mut response_headers = headers.clone();
    response_headers.remove(reqwest::header::CONTENT_TYPE);
    let mut builder = Response::builder().status(status);
    copy_headers(&mut builder, &response_headers, false, true);
    builder = builder.header("content-type", "application/json");

    builder
        .body(Body::from(response_bytes.clone()))
        .map(|response| {
            PreparedResponse::buffered(
                response,
                estimated_output_tokens,
                upstream_error_summary,
                response_bytes,
            )
        })
        .map_err(|error| {
            ProxyError::RequestFailed(format!("build transformed response failed: {error}"))
        })
}

fn should_passthrough_transform_failure(status: reqwest::StatusCode, error: &ProxyError) -> bool {
    !status.is_success() && matches!(error, ProxyError::TransformError(_))
}

fn proxy_error_message(error: ProxyError) -> String {
    match error {
        ProxyError::ConfigError(message)
        | ProxyError::AuthError(message)
        | ProxyError::RequestFailed(message)
        | ProxyError::TransformError(message)
        | ProxyError::ForwardFailed(message)
        | ProxyError::BindFailed(message)
        | ProxyError::StopFailed(message)
        | ProxyError::ProviderUnhealthy(message)
        | ProxyError::DatabaseError(message)
        | ProxyError::InvalidRequest(message)
        | ProxyError::Timeout(message)
        | ProxyError::Internal(message) => message,
        other => other.to_string(),
    }
}

pub async fn build_codex_subscription_buffered_response(
    response: LiveResponse,
    timeout: Option<Duration>,
) -> Result<PreparedResponse, ProxyError> {
    let status = response.status();
    let (headers, body) = read_decoded_buffered_response(response, timeout).await?;
    build_buffered_codex_subscription_response(status, &headers, body)
}

pub fn build_buffered_codex_subscription_response(
    status: reqwest::StatusCode,
    headers: &reqwest::header::HeaderMap,
    body: Bytes,
) -> Result<PreparedResponse, ProxyError> {
    if !status.is_success() {
        return build_buffered_passthrough_response(status, headers, body);
    }
    let value = if body.iter().find(|b| !b.is_ascii_whitespace()) == Some(&b'{') {
        serde_json::from_slice(&body).map_err(|e| ProxyError::TransformError(e.to_string()))?
    } else {
        super::handlers::responses_sse_to_response_value(&String::from_utf8_lossy(&body))?
    };
    let body = serde_json::to_vec(&value).map_err(|e| ProxyError::TransformError(e.to_string()))?;
    build_buffered_json_response(status, headers, Bytes::from(body), Ok)
}

/// Builds the client response for a request converted by the hub: errors,
/// JSON replies and SSE streams all go through the exchange.
pub async fn build_hub_response(
    response: LiveResponse,
    exchange: super::hub::Exchange,
    client_streaming: bool,
    first_byte_timeout: Option<Duration>,
    idle_timeout: Option<Duration>,
    history: Option<Arc<CodexChatHistoryStore>>,
) -> Result<PreparedResponse, ProxyError> {
    let status = response.status();
    if client_streaming && status.is_success() {
        let headers = response.headers().clone();
        let mut builder = Response::builder().status(status);
        copy_headers(&mut builder, &headers, true, true);
        let stream_completion = StreamCompletion::default();
        let timed = with_stream_timeouts(
            response.bytes_stream(),
            first_byte_timeout,
            idle_timeout,
            Some(stream_completion.clone()),
        );
        let converted = exchange.convert_stream(Box::pin(timed));
        // The hub stops reading at the upstream's own end event, so the
        // timeout wrapper may never see the end of the body.
        let completion = stream_completion.clone();
        let converted = async_stream::stream! {
            let mut converted = Box::pin(converted);
            while let Some(chunk) = converted.next().await {
                yield chunk;
            }
            completion.record_success();
        };
        let stream: std::pin::Pin<
            Box<dyn futures::Stream<Item = Result<Bytes, std::io::Error>> + Send>,
        > = match history {
            Some(history) => Box::pin(record_responses_sse_stream(converted, history)),
            None => Box::pin(converted),
        };
        return builder
            .body(Body::from_stream(stream))
            .map(|response| PreparedResponse::streaming(response, stream_completion))
            .map_err(|error| {
                ProxyError::RequestFailed(format!("build converted stream failed: {error}"))
            });
    }
    let (headers, body) = read_decoded_buffered_response(response, first_byte_timeout).await?;
    build_buffered_hub_response(status, &headers, body, &exchange, client_streaming, history).await
}

/// [`build_hub_response`] for an upstream body that is already buffered.
pub async fn build_buffered_hub_response(
    status: reqwest::StatusCode,
    headers: &reqwest::header::HeaderMap,
    body: Bytes,
    exchange: &super::hub::Exchange,
    client_streaming: bool,
    history: Option<Arc<CodexChatHistoryStore>>,
) -> Result<PreparedResponse, ProxyError> {
    if !status.is_success() {
        // Only an error in a known shape is converted; anything else (plain
        // text, a vendor's own JSON) reaches the client as the upstream sent it.
        let known = serde_json::from_slice::<Value>(&body)
            .ok()
            .is_some_and(|value| {
                value
                    .get("error")
                    .is_some_and(|error| error.is_object() || error.is_string())
                    || value.get("base_resp").is_some()
                    || value.get("type").and_then(Value::as_str) == Some("error")
            });
        if !known {
            return build_buffered_passthrough_response(status, headers, body);
        }
        let summary = summarize_upstream_body_bytes(&body);
        let error = exchange.convert_error(status.as_u16(), &body);
        return hub_json_response(status, headers, &error, summary);
    }
    let text = String::from_utf8_lossy(&body);
    let converted = if body_looks_like_sse(&text) {
        exchange.aggregate(&body)
    } else {
        serde_json::from_slice::<Value>(&body)
            .map_err(|error| {
                ProxyError::RequestFailed(format!("parse upstream json failed: {error}"))
            })
            .and_then(|value| exchange.convert_reply(value))
    };
    let reply = match converted {
        Ok(reply) => reply,
        Err(ProxyError::UpstreamError {
            status: error_status,
            body: Some(error_body),
        }) => {
            let status = reqwest::StatusCode::from_u16(error_status)
                .unwrap_or(reqwest::StatusCode::BAD_GATEWAY);
            let value = serde_json::from_str(&error_body).unwrap_or(Value::String(error_body));
            let summary = summarize_upstream_json_value(&value);
            return hub_json_response(status, headers, &value, summary);
        }
        Err(error) => return Err(error),
    };
    if let Some(history) = history.as_ref() {
        history.record_response(&reply).await;
    }
    if !client_streaming {
        return hub_json_response(status, headers, &reply, None);
    }
    let logging_body = Bytes::from(serde_json::to_vec(&reply).map_err(|error| {
        ProxyError::RequestFailed(format!("serialize converted reply failed: {error}"))
    })?);
    let sse = exchange.reply_as_sse(&reply)?;
    let mut builder = Response::builder().status(status);
    copy_headers(&mut builder, headers, true, true);
    builder
        .body(Body::from(Bytes::from(sse)))
        .map(|response| {
            PreparedResponse::buffered(
                response,
                estimate_tokens_from_bytes(&logging_body),
                None,
                logging_body,
            )
        })
        .map_err(|error| {
            ProxyError::RequestFailed(format!("build converted stream failed: {error}"))
        })
}

fn hub_json_response(
    status: reqwest::StatusCode,
    headers: &reqwest::header::HeaderMap,
    value: &Value,
    upstream_error_summary: Option<String>,
) -> Result<PreparedResponse, ProxyError> {
    let bytes = Bytes::from(serde_json::to_vec(value).map_err(|error| {
        ProxyError::RequestFailed(format!("serialize converted json failed: {error}"))
    })?);
    let mut response_headers = headers.clone();
    response_headers.remove(reqwest::header::CONTENT_TYPE);
    let mut builder = Response::builder().status(status);
    copy_headers(&mut builder, &response_headers, false, true);
    builder = builder.header("content-type", "application/json");
    builder
        .body(Body::from(bytes.clone()))
        .map(|response| {
            PreparedResponse::buffered(
                response,
                estimate_tokens_from_bytes(&bytes),
                upstream_error_summary,
                bytes,
            )
        })
        .map_err(|error| {
            ProxyError::RequestFailed(format!("build converted response failed: {error}"))
        })
}
