//! Vendor dialects of a wire format and the capabilities they declare.
//!
//! The conversion hub never guesses a vendor from a model name or URL: it reads
//! the [`DialectCaps`] of the upstream endpoint. A dialect is a named preset of
//! capabilities; a custom endpoint may override the preset field by field.

use serde::{Deserialize, Serialize};

use super::WireFormat;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Dialect {
    /// The format as its owner specifies it, with nothing assumed beyond it.
    #[default]
    Standard,
    /// OpenAI's own API.
    OpenAi,
    /// ChatGPT backend used with a ChatGPT (Codex) login.
    CodexOAuth,
    Xai,
    Copilot,
    DeepSeek,
    Kimi,
    Glm,
    Qwen,
    MiniMax,
    MiMo,
    StepFun,
    OpenRouter,
    SiliconFlow,
    OpenCodeZen,
    /// Anthropic models on AWS Bedrock.
    Bedrock,
}

/// How the thinking switch is expressed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThinkingParam {
    #[default]
    None,
    /// The format's own field (Anthropic `thinking` with a budget, Gemini
    /// `thinkingConfig`).
    Native,
    /// `{"thinking": {"type": "enabled" | "disabled"}}` on a Chat body.
    ThinkingObject,
    /// `{"enable_thinking": bool}`.
    EnableThinking,
    /// MiniMax `{"reasoning_split": bool}`.
    ReasoningSplit,
}

/// How a reasoning effort level is expressed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EffortParam {
    #[default]
    None,
    /// The format's own field (Responses `reasoning.effort`).
    Native,
    /// Top-level `reasoning_effort` on a Chat body.
    ReasoningEffort,
    /// `{"reasoning": {"effort": ...}}` on a Chat body (OpenRouter).
    ReasoningObject,
}

/// Which effort values the upstream accepts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EffortValues {
    /// `minimal`/`low`/`medium`/`high`/`xhigh`, passed through.
    #[default]
    Standard,
    /// DeepSeek: `high` and `max`.
    DeepSeek,
    /// Only `low` and `high`.
    LowHigh,
    /// OpenRouter: standard levels plus an explicit `none`.
    OpenRouter,
    /// OpenCode Zen: the levels the model's catalog entry lists.
    Catalog,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReasoningControl {
    #[serde(default)]
    pub thinking: ThinkingParam,
    #[serde(default)]
    pub effort: EffortParam,
    #[serde(default)]
    pub values: EffortValues,
}

/// Models from vendors that reject a tool turn whose reasoning is missing
/// (DeepSeek, Kimi, MiMo), by name. Only the repairs that restore that
/// reasoning use it, and only for a Standard endpoint: a gateway serving
/// these models under its own host.
pub fn reasoning_vendor_model(model: &str) -> bool {
    let model = model.to_ascii_lowercase();
    ["deepseek", "kimi", "moonshot", "mimo"]
        .iter()
        .any(|hint| model.contains(hint))
}

impl ReasoningControl {
    pub fn accepts_any(&self) -> bool {
        self.thinking != ThinkingParam::None || self.effort != EffortParam::None
    }
}

/// What an upstream endpoint accepts beyond its wire format.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct DialectCaps {
    /// Reasoning control; unknown means none is sent (D-3).
    pub reasoning: ReasoningControl,
    /// Chat: prior reasoning goes back as `reasoning_content` on assistant
    /// messages (D-4).
    pub replay_reasoning_content: bool,
    /// Chat: a null `reasoning_content` is rejected, so it is never sent.
    pub rejects_null_reasoning_content: bool,
    /// Chat: Anthropic `cache_control` markers are understood (D-6).
    pub cache_control: bool,
    /// System messages must all lead the conversation; later ones are merged
    /// into the head (D-1).
    pub leading_system_only: bool,
    /// Responses: Codex `namespace` tools are accepted as they are.
    pub namespace_tools: bool,
    /// Responses: hosted tool types accepted. Empty means any.
    pub tool_types: Vec<String>,
    /// Request fields the upstream rejects.
    pub rejected_fields: Vec<String>,
    /// The upstream only answers with a stream.
    pub stream_only: bool,
    /// A session-derived `prompt_cache_key` is sent.
    pub prompt_cache_key: bool,
    /// Anthropic-compatible vendors that require a thinking block on every
    /// assistant tool-call turn once thinking is on (R8).
    pub thinking_on_tool_history: bool,
}

impl Dialect {
    pub const ALL: [Dialect; 16] = [
        Dialect::Standard,
        Dialect::OpenAi,
        Dialect::CodexOAuth,
        Dialect::Xai,
        Dialect::Copilot,
        Dialect::DeepSeek,
        Dialect::Kimi,
        Dialect::Glm,
        Dialect::Qwen,
        Dialect::MiniMax,
        Dialect::MiMo,
        Dialect::StepFun,
        Dialect::OpenRouter,
        Dialect::SiliconFlow,
        Dialect::OpenCodeZen,
        Dialect::Bedrock,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Dialect::Standard => "standard",
            Dialect::OpenAi => "open_ai",
            Dialect::CodexOAuth => "codex_o_auth",
            Dialect::Xai => "xai",
            Dialect::Copilot => "copilot",
            Dialect::DeepSeek => "deep_seek",
            Dialect::Kimi => "kimi",
            Dialect::Glm => "glm",
            Dialect::Qwen => "qwen",
            Dialect::MiniMax => "mini_max",
            Dialect::MiMo => "mi_mo",
            Dialect::StepFun => "step_fun",
            Dialect::OpenRouter => "open_router",
            Dialect::SiliconFlow => "silicon_flow",
            Dialect::OpenCodeZen => "open_code_zen",
            Dialect::Bedrock => "bedrock",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Dialect::Standard => "Standard",
            Dialect::OpenAi => "OpenAI",
            Dialect::CodexOAuth => "ChatGPT (Codex login)",
            Dialect::Xai => "xAI",
            Dialect::Copilot => "GitHub Copilot",
            Dialect::DeepSeek => "DeepSeek",
            Dialect::Kimi => "Kimi",
            Dialect::Glm => "GLM",
            Dialect::Qwen => "Qwen",
            Dialect::MiniMax => "MiniMax",
            Dialect::MiMo => "MiMo",
            Dialect::StepFun => "StepFun",
            Dialect::OpenRouter => "OpenRouter",
            Dialect::SiliconFlow => "SiliconFlow",
            Dialect::OpenCodeZen => "OpenCode Zen",
            Dialect::Bedrock => "AWS Bedrock",
        }
    }

    /// The dialect an endpoint's host implies, for endpoints whose dialect
    /// nobody chose (a provider not made from a preset). Only the host is
    /// read: a model name says nothing about the gateway that serves it.
    pub fn infer(format: WireFormat, url: &str) -> Self {
        let host = url
            .split("://")
            .nth(1)
            .unwrap_or(url)
            .split(['/', '?', '#'])
            .next()
            .unwrap_or_default()
            .rsplit('@')
            .next()
            .unwrap_or_default()
            .split(':')
            .next()
            .unwrap_or_default()
            .to_ascii_lowercase();
        let on = |domain: &str| host == domain || host.ends_with(&format!(".{domain}"));
        let has = |token: &str| host.contains(token);
        if on("api.openai.com") {
            // OpenAI's Chat API is served as the standard format.
            return if format == WireFormat::OpenAiResponses {
                Dialect::OpenAi
            } else {
                Dialect::Standard
            };
        }
        if on("x.ai") {
            Dialect::Xai
        } else if has("deepseek") {
            Dialect::DeepSeek
        } else if has("moonshot") || on("kimi.com") {
            Dialect::Kimi
        } else if has("bigmodel") || on("z.ai") || has("zhipu") {
            Dialect::Glm
        } else if has("dashscope") || has("bailian") {
            Dialect::Qwen
        } else if has("minimax") {
            Dialect::MiniMax
        } else if has("xiaomimimo") {
            Dialect::MiMo
        } else if has("stepfun") {
            Dialect::StepFun
        } else if has("openrouter") {
            Dialect::OpenRouter
        } else if has("siliconflow") {
            Dialect::SiliconFlow
        } else if on("opencode.ai") {
            Dialect::OpenCodeZen
        } else if has("bedrock-runtime") {
            Dialect::Bedrock
        } else {
            Dialect::Standard
        }
    }

    pub fn parse(value: &str) -> Option<Self> {
        let value = value.trim().to_ascii_lowercase().replace(['-', ' '], "_");
        Self::ALL.into_iter().find(|dialect| {
            dialect.as_str() == value || dialect.as_str().replace('_', "") == value.replace('_', "")
        })
    }

    /// The capabilities this dialect declares on `format`.
    pub fn caps(self, format: WireFormat) -> DialectCaps {
        use EffortParam as E;
        use ThinkingParam as T;
        let reasoning = |thinking, effort, values| ReasoningControl {
            thinking,
            effort,
            values,
        };
        let chat_reasoning_vendor = |thinking| DialectCaps {
            reasoning: reasoning(thinking, E::None, EffortValues::Standard),
            replay_reasoning_content: true,
            ..DialectCaps::default()
        };
        let mut caps = match (self, format) {
            (_, WireFormat::Anthropic) => DialectCaps {
                reasoning: reasoning(T::Native, E::None, EffortValues::Standard),
                thinking_on_tool_history: matches!(
                    self,
                    Dialect::DeepSeek | Dialect::Kimi | Dialect::MiMo
                ),
                ..DialectCaps::default()
            },
            // Gemini thinks by default; no control is forwarded to it.
            (_, WireFormat::Gemini) => DialectCaps::default(),
            (Dialect::OpenAi, WireFormat::OpenAiChat) => DialectCaps {
                reasoning: reasoning(T::None, E::ReasoningEffort, EffortValues::Standard),
                prompt_cache_key: true,
                ..DialectCaps::default()
            },
            (Dialect::OpenAi, WireFormat::OpenAiResponses) => DialectCaps {
                reasoning: reasoning(T::None, E::Native, EffortValues::Standard),
                namespace_tools: true,
                prompt_cache_key: true,
                ..DialectCaps::default()
            },
            (Dialect::CodexOAuth, _) => DialectCaps {
                reasoning: reasoning(T::None, E::Native, EffortValues::Standard),
                namespace_tools: true,
                stream_only: true,
                prompt_cache_key: true,
                ..DialectCaps::default()
            },
            (Dialect::Xai, WireFormat::OpenAiResponses) => DialectCaps {
                reasoning: reasoning(T::None, E::Native, EffortValues::Standard),
                rejects_null_reasoning_content: true,
                tool_types: [
                    "function",
                    "web_search",
                    "x_search",
                    "image_generation",
                    "collections_search",
                    "file_search",
                    "code_execution",
                    "code_interpreter",
                    "mcp",
                    "shell",
                    "tool_search",
                ]
                .map(String::from)
                .to_vec(),
                rejected_fields: ["prompt_cache_retention", "safety_identifier"]
                    .map(String::from)
                    .to_vec(),
                prompt_cache_key: true,
                ..DialectCaps::default()
            },
            (Dialect::Xai, WireFormat::OpenAiChat) => DialectCaps {
                reasoning: reasoning(T::None, E::ReasoningEffort, EffortValues::LowHigh),
                rejects_null_reasoning_content: true,
                ..DialectCaps::default()
            },
            (Dialect::DeepSeek, WireFormat::OpenAiChat) => DialectCaps {
                reasoning: reasoning(
                    T::ThinkingObject,
                    E::ReasoningEffort,
                    EffortValues::DeepSeek,
                ),
                replay_reasoning_content: true,
                ..DialectCaps::default()
            },
            (Dialect::Kimi | Dialect::Glm | Dialect::MiMo, WireFormat::OpenAiChat) => {
                chat_reasoning_vendor(T::ThinkingObject)
            }
            (Dialect::Qwen | Dialect::SiliconFlow, WireFormat::OpenAiChat) => {
                chat_reasoning_vendor(T::EnableThinking)
            }
            (Dialect::MiniMax, WireFormat::OpenAiChat) => chat_reasoning_vendor(T::ReasoningSplit),
            (Dialect::StepFun, WireFormat::OpenAiChat) => DialectCaps {
                reasoning: reasoning(T::None, E::ReasoningEffort, EffortValues::LowHigh),
                ..DialectCaps::default()
            },
            (Dialect::OpenRouter, WireFormat::OpenAiChat) => DialectCaps {
                reasoning: reasoning(T::None, E::ReasoningObject, EffortValues::OpenRouter),
                cache_control: true,
                ..DialectCaps::default()
            },
            (Dialect::OpenCodeZen, WireFormat::OpenAiChat) => DialectCaps {
                reasoning: reasoning(T::None, E::ReasoningEffort, EffortValues::Catalog),
                replay_reasoning_content: true,
                ..DialectCaps::default()
            },
            _ => DialectCaps::default(),
        };
        if format == WireFormat::OpenAiResponses && self == Dialect::Standard {
            // A plain Responses upstream is an OpenAI-compatible gateway: it
            // takes OpenAI's own request fields and Codex namespaces.
            caps.namespace_tools = true;
            caps.prompt_cache_key = true;
        }
        caps
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_vendors_get_no_reasoning_control() {
        assert!(!Dialect::Standard
            .caps(WireFormat::OpenAiChat)
            .reasoning
            .accepts_any());
        assert!(!Dialect::Standard
            .caps(WireFormat::OpenAiResponses)
            .reasoning
            .accepts_any());
        assert!(Dialect::Standard
            .caps(WireFormat::Anthropic)
            .reasoning
            .accepts_any());
    }

    #[test]
    fn reasoning_vendors_replay_reasoning_content_on_chat() {
        for dialect in [Dialect::DeepSeek, Dialect::Kimi, Dialect::MiMo] {
            assert!(
                dialect
                    .caps(WireFormat::OpenAiChat)
                    .replay_reasoning_content
            );
        }
        assert!(
            !Dialect::Standard
                .caps(WireFormat::OpenAiChat)
                .replay_reasoning_content
        );
        assert!(
            !Dialect::Xai
                .caps(WireFormat::OpenAiChat)
                .replay_reasoning_content
        );
    }

    #[test]
    fn hosts_imply_dialects() {
        let chat = WireFormat::OpenAiChat;
        assert_eq!(
            Dialect::infer(chat, "https://api.deepseek.com/v1"),
            Dialect::DeepSeek
        );
        assert_eq!(
            Dialect::infer(WireFormat::Anthropic, "https://api.moonshot.cn/anthropic"),
            Dialect::Kimi
        );
        assert_eq!(
            Dialect::infer(chat, "https://open.bigmodel.cn/api/paas/v4"),
            Dialect::Glm
        );
        assert_eq!(
            Dialect::infer(chat, "https://openrouter.ai/api/v1"),
            Dialect::OpenRouter
        );
        assert_eq!(
            Dialect::infer(chat, "https://opencode.ai/zen/v1"),
            Dialect::OpenCodeZen
        );
        assert_eq!(
            Dialect::infer(WireFormat::OpenAiResponses, "https://api.openai.com/v1"),
            Dialect::OpenAi
        );
        assert_eq!(
            Dialect::infer(chat, "https://api.openai.com/v1"),
            Dialect::Standard
        );
        // The path and the model are not read.
        assert_eq!(
            Dialect::infer(chat, "https://gateway.example.com/deepseek/v1"),
            Dialect::Standard
        );
        assert_eq!(Dialect::infer(chat, "https://xyz.ai/v1"), Dialect::Standard);
    }

    #[test]
    fn names_round_trip() {
        for dialect in Dialect::ALL {
            assert_eq!(Dialect::parse(dialect.as_str()), Some(dialect));
            let json = serde_json::to_string(&dialect).unwrap();
            assert_eq!(json, format!("\"{}\"", dialect.as_str()));
        }
        assert_eq!(Dialect::parse("deepseek"), Some(Dialect::DeepSeek));
        assert_eq!(Dialect::parse("codex-oauth"), Some(Dialect::CodexOAuth));
    }
}
