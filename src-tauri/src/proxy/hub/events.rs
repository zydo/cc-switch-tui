//! Stream events in IR form, SSE framing, and the two generic bridges:
//! aggregating events into a [`Reply`] and replaying a reply as events.

use serde_json::Value;

use super::ir::{CallKind, Item, Part, Reply, Role, Status, StopReason, Usage};

/// The head of an item, known when it starts.
#[derive(Clone, Debug, PartialEq)]
pub enum Head {
    Message {
        role: Role,
    },
    Call {
        call_id: String,
        id: Option<String>,
        name: String,
        namespace: Option<String>,
        kind: CallKind,
    },
    Reasoning {
        id: Option<String>,
    },
}

/// One step of a reply. Every item is `ItemStart`, deltas, then `ItemDone`
/// with the complete item; `Finish` comes once, last.
#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    Start {
        id: String,
        model: String,
        usage: Usage,
    },
    ItemStart {
        index: usize,
        head: Head,
    },
    TextDelta {
        index: usize,
        text: String,
    },
    ReasoningDelta {
        index: usize,
        text: String,
    },
    ArgsDelta {
        index: usize,
        delta: String,
    },
    ItemDone {
        index: usize,
        item: Item,
    },
    Finish {
        stop: StopReason,
        status: Status,
        usage: Usage,
        stop_sequence: Option<String>,
    },
}

/// One server-sent event.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Sse {
    pub event: Option<String>,
    pub data: String,
}

impl Sse {
    pub fn json(&self) -> Option<Value> {
        serde_json::from_str(&self.data).ok()
    }

    pub fn is_done(&self) -> bool {
        self.data.trim() == "[DONE]"
    }
}

/// Incremental SSE parser: tolerates CRLF, a final event without its blank
/// line, and UTF-8 characters split across reads.
#[derive(Default)]
pub struct SseParser {
    buffer: Vec<u8>,
}

impl SseParser {
    pub fn feed(&mut self, bytes: &[u8]) -> Vec<Sse> {
        self.buffer.extend_from_slice(bytes);
        let mut events = Vec::new();
        loop {
            let Some((end, skip)) = find_boundary(&self.buffer) else {
                break;
            };
            let block: Vec<u8> = self.buffer.drain(..end + skip).take(end).collect();
            if let Some(event) = parse_block(&String::from_utf8_lossy(&block)) {
                events.push(event);
            }
        }
        events
    }

    /// Whatever is left when the upstream closes.
    pub fn finish(&mut self) -> Vec<Sse> {
        let rest = std::mem::take(&mut self.buffer);
        let text = String::from_utf8_lossy(&rest);
        if text.trim().is_empty() {
            return Vec::new();
        }
        parse_block(&text).into_iter().collect()
    }
}

fn find_boundary(buffer: &[u8]) -> Option<(usize, usize)> {
    let mut index = 0;
    while index + 1 < buffer.len() {
        if buffer[index] == b'\n' && buffer[index + 1] == b'\n' {
            return Some((index, 2));
        }
        if index + 3 < buffer.len() && &buffer[index..index + 4] == b"\r\n\r\n" {
            return Some((index, 4));
        }
        if buffer[index] == b'\r' && buffer[index + 1] == b'\r' {
            return Some((index, 2));
        }
        index += 1;
    }
    None
}

fn parse_block(block: &str) -> Option<Sse> {
    let mut event = Sse::default();
    let mut has_data = false;
    for line in block.lines() {
        let line = line.trim_end_matches('\r');
        if let Some(rest) = line.strip_prefix("event:") {
            event.event = Some(rest.trim().to_string());
        } else if let Some(rest) = line.strip_prefix("data:") {
            if has_data {
                event.data.push('\n');
            }
            event.data.push_str(rest.strip_prefix(' ').unwrap_or(rest));
            has_data = true;
        }
    }
    has_data.then_some(event)
}

pub fn sse_named(name: &str, data: &Value) -> String {
    format!("event: {name}\ndata: {data}\n\n")
}

pub fn sse_data(data: &Value) -> String {
    format!("data: {data}\n\n")
}

/// Builds a [`Reply`] from events (non-streaming clients of stream-only
/// upstreams).
#[derive(Default)]
pub struct Aggregator {
    reply: Option<Reply>,
    slots: Vec<Option<Item>>,
    finished: bool,
}

impl Aggregator {
    pub fn push(&mut self, event: Event) {
        let reply = self
            .reply
            .get_or_insert_with(|| Reply::empty(String::new(), String::new()));
        match event {
            Event::Start { id, model, usage } => {
                reply.id = id;
                reply.model = model;
                reply.usage.merge(usage);
            }
            Event::ItemDone { index, item } => {
                if self.slots.len() <= index {
                    self.slots.resize(index + 1, None);
                }
                self.slots[index] = Some(item);
            }
            Event::Finish {
                stop,
                status,
                usage,
                stop_sequence,
            } => {
                reply.stop = stop;
                reply.status = status;
                reply.usage.merge(usage);
                reply.stop_sequence = stop_sequence;
                self.finished = true;
            }
            _ => {}
        }
    }

    pub fn finish(mut self) -> Reply {
        let mut reply = self
            .reply
            .take()
            .unwrap_or_else(|| Reply::empty(String::new(), String::new()));
        reply.items = self.slots.into_iter().flatten().collect();
        reply
    }
}

/// Replays a complete reply as events (an upstream that answered a stream
/// request with one JSON document).
pub fn replay(reply: &Reply) -> Vec<Event> {
    let mut events = vec![Event::Start {
        id: reply.id.clone(),
        model: reply.model.clone(),
        usage: Usage {
            input: reply.usage.input,
            cache_read: reply.usage.cache_read,
            cache_write: reply.usage.cache_write,
            ..Usage::default()
        },
    }];
    for (index, item) in reply.items.iter().enumerate() {
        let head = match item {
            Item::Message { role, .. } => Head::Message { role: *role },
            Item::Call {
                call_id,
                id,
                name,
                namespace,
                kind,
                ..
            } => Head::Call {
                call_id: call_id.clone(),
                id: id.clone(),
                name: name.clone(),
                namespace: namespace.clone(),
                kind: kind.clone(),
            },
            Item::Reasoning { id, .. } => Head::Reasoning { id: id.clone() },
            Item::Output { .. } => continue,
        };
        events.push(Event::ItemStart { index, head });
        match item {
            Item::Message { parts, .. } => {
                for part in parts {
                    if let Part::Text { text, .. } | Part::Refusal(text) = part {
                        if !text.is_empty() {
                            events.push(Event::TextDelta {
                                index,
                                text: text.clone(),
                            });
                        }
                    }
                }
            }
            Item::Call { arguments, .. } if !arguments.is_empty() => {
                events.push(Event::ArgsDelta {
                    index,
                    delta: arguments.clone(),
                });
            }
            Item::Reasoning { text, .. } if !text.is_empty() => {
                events.push(Event::ReasoningDelta {
                    index,
                    text: text.clone(),
                });
            }
            _ => {}
        }
        events.push(Event::ItemDone {
            index,
            item: item.clone(),
        });
    }
    events.push(Event::Finish {
        stop: reply.stop,
        status: reply.status.clone(),
        usage: reply.usage,
        stop_sequence: reply.stop_sequence.clone(),
    });
    events
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parser_handles_crlf_split_utf8_and_missing_final_blank_line() {
        let mut parser = SseParser::default();
        let text = "event: a\r\ndata: {\"t\":\"你好\"}\r\n\r\ndata: [DONE]";
        let bytes = text.as_bytes();
        let split = text.find('好').unwrap() + 1;
        let mut events = parser.feed(&bytes[..split]);
        events.extend(parser.feed(&bytes[split..]));
        events.extend(parser.finish());
        assert_eq!(events.len(), 2);
        assert_eq!(events[0].event.as_deref(), Some("a"));
        assert_eq!(events[0].json().unwrap()["t"], "你好");
        assert!(events[1].is_done());
    }

    #[test]
    fn replay_then_aggregate_is_identity() {
        let mut reply = Reply::empty("r", "m");
        reply.items = vec![
            Item::Reasoning {
                id: None,
                text: "plan".into(),
                opaque: None,
            },
            Item::Message {
                role: Role::Assistant,
                parts: vec![Part::text("done")],
                ext: Default::default(),
            },
        ];
        reply.usage.input = 3;
        reply.usage.output = 2;
        let mut aggregator = Aggregator::default();
        for event in replay(&reply) {
            aggregator.push(event);
        }
        assert_eq!(aggregator.finish(), reply);
    }
}
