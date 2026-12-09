//! Stream conversion: upstream SSE → IR events → client SSE.
//!
//! The converted stream ends at the upstream's finish event without waiting
//! for the connection to close (ST3), and a JSON document sent in place of a
//! stream is replayed as events (ST1).

use bytes::Bytes;
use futures::StreamExt;

use super::events::{self, Event, Sse, SseParser};
use super::ir::{IrError, Status, StopReason, Usage};
use super::{anthropic, chat, gemini, responses, Exchange};
use crate::domain::WireFormat;

/// Upstream SSE → IR events.
pub trait Decoder: Send {
    fn feed(&mut self, sse: &Sse, out: &mut Vec<Event>);
    /// The upstream closed the stream.
    fn finish(&mut self, out: &mut Vec<Event>);
    fn finished(&self) -> bool;
}

/// IR events → client SSE text.
pub trait Encoder: Send {
    fn encode(&mut self, event: &Event, out: &mut String);
}

pub fn decoder(ex: &Exchange) -> Box<dyn Decoder> {
    match ex.upstream() {
        WireFormat::Anthropic => Box::new(anthropic::StreamDecoder::new(ex)),
        WireFormat::OpenAiChat => Box::new(chat::StreamDecoder::new(ex)),
        WireFormat::OpenAiResponses => Box::new(responses::StreamDecoder::new(ex)),
        WireFormat::Gemini => Box::new(gemini::StreamDecoder::new(ex)),
    }
}

pub fn encoder(ex: &Exchange) -> Box<dyn Encoder> {
    match ex.client() {
        WireFormat::Anthropic => Box::new(anthropic::StreamEncoder::new(ex)),
        WireFormat::OpenAiChat => Box::new(chat::StreamEncoder::new(ex)),
        WireFormat::OpenAiResponses => Box::new(responses::StreamEncoder::new(ex)),
        WireFormat::Gemini => Box::new(gemini::StreamEncoder::new(ex)),
    }
}

/// Whether the buffered prefix looks like a JSON document rather than SSE.
fn looks_like_json(bytes: &[u8]) -> Option<bool> {
    let first = bytes.iter().find(|byte| !byte.is_ascii_whitespace())?;
    Some(*first == b'{' || *first == b'[')
}

fn failure(message: String) -> Event {
    Event::Finish {
        stop: StopReason::EndTurn,
        status: Status::Failed(IrError::new(502, "api_error", message)),
        usage: Usage::default(),
        stop_sequence: None,
    }
}

pub fn convert<S, E>(
    ex: Exchange,
    upstream: S,
) -> impl futures::Stream<Item = Result<Bytes, std::io::Error>> + Send
where
    S: futures::Stream<Item = Result<Bytes, E>> + Send + Unpin + 'static,
    E: std::fmt::Display + Send + 'static,
{
    async_stream::stream! {
        let mut upstream = upstream;
        let mut decoder = decoder(&ex);
        let mut encoder = encoder(&ex);
        let mut parser = SseParser::default();
        let mut json_body: Option<Vec<u8>> = None;
        let mut sniffed = false;
        let mut prefix = Vec::new();
        let mut done = false;

        while let Some(chunk) = upstream.next().await {
            let chunk = match chunk {
                Ok(chunk) => chunk,
                Err(error) => {
                    let mut text = String::new();
                    encoder.encode(&failure(format!("upstream stream error: {error}")), &mut text);
                    if !text.is_empty() {
                        yield Ok(Bytes::from(text));
                    }
                    done = true;
                    break;
                }
            };
            let bytes = if sniffed {
                chunk.to_vec()
            } else {
                prefix.extend_from_slice(&chunk);
                match looks_like_json(&prefix) {
                    None => continue,
                    Some(true) => {
                        sniffed = true;
                        json_body = Some(std::mem::take(&mut prefix));
                        continue;
                    }
                    Some(false) => {
                        sniffed = true;
                        std::mem::take(&mut prefix)
                    }
                }
            };
            if let Some(body) = json_body.as_mut() {
                body.extend_from_slice(&bytes);
                continue;
            }
            let mut events = Vec::new();
            for sse in parser.feed(&bytes) {
                decoder.feed(&sse, &mut events);
                if decoder.finished() {
                    break;
                }
            }
            let mut text = String::new();
            for event in &events {
                encoder.encode(event, &mut text);
            }
            if !text.is_empty() {
                yield Ok(Bytes::from(text));
            }
            if decoder.finished() {
                done = true;
                break;
            }
        }

        if done {
            return;
        }
        let mut events = Vec::new();
        if let Some(body) = json_body {
            // The upstream answered with a whole document (ST1).
            let parsed = serde_json::from_slice::<serde_json::Value>(&body);
            match parsed.ok().map(|value| super::decode_reply(ex.upstream(), value, &ex)) {
                Some(Ok(reply)) => events = events::replay(&reply),
                Some(Err(error)) => events.push(failure(error.to_string())),
                None => events.push(failure(String::from_utf8_lossy(&body).into_owned())),
            }
        } else {
            if !prefix.is_empty() {
                for sse in parser.feed(&prefix) {
                    decoder.feed(&sse, &mut events);
                }
            }
            for sse in parser.finish() {
                decoder.feed(&sse, &mut events);
            }
            decoder.finish(&mut events);
        }
        let mut text = String::new();
        for event in &events {
            encoder.encode(event, &mut text);
        }
        if !text.is_empty() {
            yield Ok(Bytes::from(text));
        }
    }
}
