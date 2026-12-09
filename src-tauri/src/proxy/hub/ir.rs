//! The hub's intermediate representation.
//!
//! Modelled on Open Responses (openresponses.org): a request is an ordered
//! list of items (messages, tool calls, tool outputs, reasoning), a reply is
//! the list of output items plus a status, and a stream is a sequence of item
//! events. Fields every format shares live here; anything only one vendor
//! understands rides in [`Ext`] under a vendor-prefixed key (`anthropic:`,
//! `openai:`, `gemini:`) and is emitted only by that vendor's codec.

use std::collections::BTreeMap;

use serde_json::Value;

use crate::domain::WireFormat;

/// Vendor-prefixed extension fields, keyed `vendor:name`.
pub type Ext = BTreeMap<String, Value>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Role {
    System,
    /// OpenAI's developer role; a system message for every other format.
    Developer,
    User,
    Assistant,
}

impl Role {
    pub fn is_system(self) -> bool {
        matches!(self, Role::System | Role::Developer)
    }
}

/// Anthropic prompt-cache marker carried as an extension of a part or tool.
pub type CacheControl = Value;

#[derive(Clone, Debug, PartialEq)]
pub enum MediaSource {
    Url(String),
    Data {
        mime: String,
        data: String,
    },
    /// A provider-side file id.
    FileId(String),
}

impl MediaSource {
    pub fn data_url(&self) -> Option<String> {
        match self {
            MediaSource::Data { mime, data } => Some(format!("data:{mime};base64,{data}")),
            _ => None,
        }
    }

    /// Parses `data:<mime>;base64,<data>`; anything else is a URL.
    pub fn from_url(url: &str) -> Self {
        if let Some(rest) = url.strip_prefix("data:") {
            if let Some((meta, data)) = rest.split_once(',') {
                if let Some(mime) = meta.strip_suffix(";base64") {
                    return MediaSource::Data {
                        mime: mime.to_string(),
                        data: data.to_string(),
                    };
                }
            }
        }
        MediaSource::Url(url.to_string())
    }

    pub fn as_url(&self) -> String {
        match self {
            MediaSource::Url(url) => url.clone(),
            MediaSource::Data { .. } => self.data_url().unwrap_or_default(),
            MediaSource::FileId(id) => id.clone(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Part {
    Text {
        text: String,
        cache: Option<CacheControl>,
    },
    Image {
        source: MediaSource,
        detail: Option<String>,
        cache: Option<CacheControl>,
    },
    File {
        source: MediaSource,
        filename: Option<String>,
        cache: Option<CacheControl>,
    },
    Refusal(String),
    /// A part only one format knows, kept verbatim with its format.
    Native {
        format: WireFormat,
        value: Value,
    },
}

impl Part {
    pub fn text(text: impl Into<String>) -> Self {
        Part::Text {
            text: text.into(),
            cache: None,
        }
    }

    pub fn as_text(&self) -> Option<&str> {
        match self {
            Part::Text { text, .. } | Part::Refusal(text) => Some(text),
            _ => None,
        }
    }
}

/// What kind of tool a call targets; replies restore the client's shape.
#[derive(Clone, Debug, PartialEq)]
pub enum CallKind {
    Function,
    /// Codex freeform tool: the input is raw text.
    Custom,
    /// Codex `tool_search` (client-executed).
    ToolSearch,
}

/// Opaque reasoning state, tagged with the format that produced it. Replayed
/// natively to that format; to others it travels inside an envelope.
#[derive(Clone, Debug, PartialEq)]
pub enum Opaque {
    /// Anthropic thinking `signature` (with the thinking text) or a
    /// `redacted_thinking` payload.
    AnthropicSignature(String),
    AnthropicRedacted(String),
    /// A sanitized Responses `reasoning` item (`id`, `summary`,
    /// `encrypted_content`).
    ResponsesItem(Value),
}

impl Opaque {
    pub fn format(&self) -> WireFormat {
        match self {
            Opaque::AnthropicSignature(_) | Opaque::AnthropicRedacted(_) => WireFormat::Anthropic,
            Opaque::ResponsesItem(_) => WireFormat::OpenAiResponses,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Item {
    Message {
        role: Role,
        parts: Vec<Part>,
        ext: Ext,
    },
    Call {
        call_id: String,
        /// Native item id when the format has one (Responses `fc_…`).
        id: Option<String>,
        name: String,
        namespace: Option<String>,
        /// Canonical JSON text, or raw input for custom tools.
        arguments: String,
        kind: CallKind,
        /// Gemini signs calls; the signature belongs to the call part.
        signature: Option<String>,
        ext: Ext,
    },
    Output {
        call_id: String,
        parts: Vec<Part>,
        /// The output was a plain string (kept plain where possible).
        plain: bool,
        is_error: bool,
        kind: CallKind,
        /// Function name, when the source format names results (Gemini).
        name: Option<String>,
        ext: Ext,
    },
    Reasoning {
        id: Option<String>,
        /// Visible reasoning text (summary or raw thought).
        text: String,
        opaque: Option<Opaque>,
    },
}

impl Item {
    pub fn user_text(text: impl Into<String>) -> Self {
        Item::Message {
            role: Role::User,
            parts: vec![Part::text(text)],
            ext: Ext::new(),
        }
    }

    pub fn role(&self) -> Role {
        match self {
            Item::Message { role, .. } => *role,
            Item::Call { .. } | Item::Reasoning { .. } => Role::Assistant,
            Item::Output { .. } => Role::User,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum ToolKind {
    Function,
    Custom {
        format: Option<Value>,
    },
    /// Codex `namespace` grouping child tools.
    Namespace {
        tools: Vec<Tool>,
    },
    /// A hosted or format-specific tool kept verbatim (`web_search`, …).
    Native {
        format: WireFormat,
        value: Value,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Tool {
    pub name: String,
    pub description: Option<String>,
    pub parameters: Option<Value>,
    pub strict: Option<bool>,
    pub kind: ToolKind,
    pub ext: Ext,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ToolChoice {
    Auto,
    None,
    Required,
    Named {
        name: String,
        namespace: Option<String>,
        kind: CallKind,
    },
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ReasoningRequest {
    /// `minimal` … `xhigh`, or `none`.
    pub effort: Option<String>,
    pub budget_tokens: Option<u64>,
    /// Thinking was explicitly turned off.
    pub disabled: bool,
    pub summary: Option<String>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Request {
    pub model: String,
    pub items: Vec<Item>,
    pub tools: Vec<Tool>,
    pub tool_choice: Option<ToolChoice>,
    pub parallel_tool_calls: Option<bool>,
    pub max_output_tokens: Option<u64>,
    pub temperature: Option<f64>,
    pub top_p: Option<f64>,
    pub stop: Vec<String>,
    pub reasoning: Option<ReasoningRequest>,
    pub stream: bool,
    /// Structured-output format (Responses `text.format` shape).
    pub response_format: Option<Value>,
    pub prompt_cache_key: Option<String>,
    pub user: Option<String>,
    pub metadata: Option<Value>,
    pub ext: Ext,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StopReason {
    EndTurn,
    ToolUse,
    MaxTokens,
    StopSequence,
    Refusal,
    ContentFilter,
    ContextWindow,
    PauseTurn,
}

impl StopReason {
    /// Rank used so a later, weaker finish never downgrades an earlier one.
    pub fn rank(self) -> u8 {
        match self {
            StopReason::EndTurn | StopReason::StopSequence => 0,
            StopReason::PauseTurn => 1,
            StopReason::ToolUse => 2,
            StopReason::MaxTokens | StopReason::ContextWindow => 3,
            StopReason::Refusal | StopReason::ContentFilter => 4,
        }
    }

    pub fn incomplete_reason(self) -> Option<&'static str> {
        match self {
            StopReason::MaxTokens => Some("max_output_tokens"),
            StopReason::Refusal | StopReason::ContentFilter => Some("content_filter"),
            StopReason::ContextWindow => Some("max_output_tokens"),
            _ => None,
        }
    }
}

/// Token counts. `input` counts every prompt token, cache reads and writes
/// included; each codec converts to its own convention.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Usage {
    pub input: u64,
    pub output: u64,
    pub cache_read: u64,
    pub cache_write: u64,
    pub reasoning: u64,
}

impl Usage {
    pub fn is_empty(&self) -> bool {
        *self == Usage::default()
    }

    /// Fills fields `later` reports, keeping known ones it omits.
    pub fn merge(&mut self, later: Usage) {
        if later.input > 0 {
            self.input = later.input;
        }
        if later.output > 0 {
            self.output = later.output;
        }
        if later.cache_read > 0 {
            self.cache_read = later.cache_read;
        }
        if later.cache_write > 0 {
            self.cache_write = later.cache_write;
        }
        if later.reasoning > 0 {
            self.reasoning = later.reasoning;
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct IrError {
    pub status: u16,
    /// Format-neutral kind (`invalid_request_error`, `rate_limit_error`, …).
    pub kind: String,
    pub message: String,
    pub code: Option<String>,
}

impl IrError {
    pub fn new(status: u16, kind: &str, message: impl Into<String>) -> Self {
        Self {
            status,
            kind: kind.to_string(),
            message: message.into(),
            code: None,
        }
    }

    pub fn kind_for_status(status: u16) -> &'static str {
        match status {
            400 | 422 => "invalid_request_error",
            401 => "authentication_error",
            403 => "permission_error",
            404 => "not_found_error",
            413 => "request_too_large",
            429 => "rate_limit_error",
            529 | 503 => "overloaded_error",
            _ => "api_error",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Status {
    Completed,
    Incomplete,
    Failed(IrError),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Reply {
    pub id: String,
    pub model: String,
    pub items: Vec<Item>,
    pub stop: StopReason,
    pub status: Status,
    pub usage: Usage,
    pub stop_sequence: Option<String>,
    pub created: Option<u64>,
}

impl Reply {
    pub fn empty(id: impl Into<String>, model: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            model: model.into(),
            items: Vec::new(),
            stop: StopReason::EndTurn,
            status: Status::Completed,
            usage: Usage::default(),
            stop_sequence: None,
            created: None,
        }
    }

    pub fn has_calls(&self) -> bool {
        self.items
            .iter()
            .any(|item| matches!(item, Item::Call { .. }))
    }
}
