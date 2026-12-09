use serde::{Deserialize, Serialize};

/// A wire protocol family. Dialects refine it per vendor.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WireFormat {
    /// Anthropic Messages (`/v1/messages`).
    Anthropic,
    /// OpenAI Chat Completions (`/v1/chat/completions`).
    OpenAiChat,
    /// OpenAI Responses (`/v1/responses`).
    OpenAiResponses,
    /// Gemini `generateContent` / `streamGenerateContent`.
    Gemini,
}

impl WireFormat {
    pub const ALL: [WireFormat; 4] = [
        WireFormat::Anthropic,
        WireFormat::OpenAiChat,
        WireFormat::OpenAiResponses,
        WireFormat::Gemini,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            WireFormat::Anthropic => "anthropic",
            WireFormat::OpenAiChat => "openai_chat",
            WireFormat::OpenAiResponses => "openai_responses",
            WireFormat::Gemini => "gemini",
        }
    }

    /// Parses the stored name. `gemini_native` is the name the provider form
    /// used before formats were a type.
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "anthropic" | "messages" => Some(WireFormat::Anthropic),
            "openai_chat" | "chat" | "chat_completions" | "openai" => Some(WireFormat::OpenAiChat),
            "openai_responses" | "responses" => Some(WireFormat::OpenAiResponses),
            "gemini" | "gemini_native" | "genai" => Some(WireFormat::Gemini),
            _ => None,
        }
    }

    /// The format a proxy request path speaks, when the path says.
    pub fn of_request_path(path: &str) -> Option<Self> {
        let path = path.split('?').next().unwrap_or(path);
        if path.ends_with("/messages") {
            Some(WireFormat::Anthropic)
        } else if path.ends_with("/chat/completions") {
            Some(WireFormat::OpenAiChat)
        } else if path.contains("/responses") {
            Some(WireFormat::OpenAiResponses)
        } else if path.contains(":generateContent") || path.contains(":streamGenerateContent") {
            Some(WireFormat::Gemini)
        } else {
            None
        }
    }

    /// Default request path below the base URL (Gemini paths carry the model
    /// and are built by the Gemini codec).
    pub fn request_path(self) -> &'static str {
        match self {
            WireFormat::Anthropic => "/v1/messages",
            WireFormat::OpenAiChat => "/v1/chat/completions",
            WireFormat::OpenAiResponses => "/v1/responses",
            WireFormat::Gemini => "/v1beta/models",
        }
    }
}

impl std::fmt::Display for WireFormat {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_round_trip_and_legacy_names_parse() {
        for format in WireFormat::ALL {
            assert_eq!(WireFormat::parse(format.as_str()), Some(format));
        }
        assert_eq!(WireFormat::parse("gemini_native"), Some(WireFormat::Gemini));
        assert_eq!(WireFormat::parse("unknown"), None);
    }
}
