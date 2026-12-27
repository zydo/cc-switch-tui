use serde_json::{json, Value};

#[derive(Debug, Clone, Copy)]
pub(crate) struct PiProviderPreset {
    pub(crate) label: &'static str,
    pub(crate) provider_key: &'static str,
    pub(crate) website_url: &'static str,
    pub(crate) category: &'static str,
    pub(crate) icon: &'static str,
    pub(crate) icon_color: Option<&'static str>,
    settings: fn() -> Value,
}

impl PiProviderPreset {
    pub(crate) fn settings_config(&self) -> Value {
        (self.settings)()
    }
}

pub(crate) static PI_BUILTIN_PROVIDER_PRESETS: [PiProviderPreset; 9] = [
    PiProviderPreset {
        label: "DeepSeek",
        provider_key: "cc-switch-tui-deep-seek",
        website_url: "https://platform.deepseek.com",
        category: "cn_official",
        icon: "deepseek",
        icon_color: Some("#1E88E5"),
        settings: deepseek_settings,
    },
    PiProviderPreset {
        label: "Zhipu GLM",
        provider_key: "cc-switch-tui-zhipu-glm",
        website_url: "https://open.bigmodel.cn",
        category: "cn_official",
        icon: "zhipu",
        icon_color: Some("#0F62FE"),
        settings: zhipu_glm_settings,
    },
    PiProviderPreset {
        label: "Zhipu GLM en",
        provider_key: "cc-switch-tui-zhipu-glm-en",
        website_url: "https://z.ai",
        category: "cn_official",
        icon: "zhipu",
        icon_color: Some("#0F62FE"),
        settings: zhipu_glm_en_settings,
    },
    PiProviderPreset {
        label: "ModelScope",
        provider_key: "cc-switch-tui-model-scope",
        website_url: "https://modelscope.cn",
        category: "aggregator",
        icon: "modelscope",
        icon_color: Some("#624AFF"),
        settings: modelscope_settings,
    },
    PiProviderPreset {
        label: "MiniMax",
        provider_key: "cc-switch-tui-mini-max",
        website_url: "https://platform.minimaxi.com",
        category: "cn_official",
        icon: "minimax",
        icon_color: Some("#FF6B6B"),
        settings: minimax_settings,
    },
    PiProviderPreset {
        label: "Xiaomi MiMo",
        provider_key: "cc-switch-tui-xiaomi-mi-mo",
        website_url: "https://platform.xiaomimimo.com",
        category: "cn_official",
        icon: "xiaomimimo",
        icon_color: Some("#000000"),
        settings: xiaomi_mimo_settings,
    },
    PiProviderPreset {
        label: "Xiaomi MiMo Token Plan (China)",
        provider_key: "cc-switch-tui-xiaomi-mi-mo-token-plan-china",
        website_url: "https://platform.xiaomimimo.com/#/token-plan",
        category: "cn_official",
        icon: "xiaomimimo",
        icon_color: Some("#000000"),
        settings: xiaomi_mimo_token_plan_settings,
    },
    PiProviderPreset {
        label: "OpenCode Go",
        provider_key: "cc-switch-tui-open-code-go",
        website_url: "https://opencode.ai/go",
        category: "third_party",
        icon: "opencode",
        icon_color: Some("#211E1E"),
        settings: opencode_go_settings,
    },
    PiProviderPreset {
        label: "OpenRouter",
        provider_key: "cc-switch-tui-open-router",
        website_url: "https://openrouter.ai",
        category: "aggregator",
        icon: "openrouter",
        icon_color: Some("#6566F1"),
        settings: openrouter_settings,
    },
];

fn claude_model(name: &str, id: &str) -> Value {
    json!({
        "name": name,
        "reasoning": true,
        "input": ["text", "image"],
        "contextWindow": 1_000_000,
        "maxTokens": 128_000,
        "id": id,
        "thinkingLevelMap": {},
    })
}

/// Opus and Fable run adaptive thinking with no "off" level; Sonnet and Haiku
/// keep Pi's defaults. Mirrors the upstream pi thinking bindings.
fn claude_adaptive(name: &str, id: &str) -> Value {
    let mut model = claude_model(name, id);
    model["thinkingLevelMap"] = json!({ "off": null, "xhigh": "xhigh", "max": "max" });
    model["compat"] = json!({ "forceAdaptiveThinking": true });
    model
}

fn claude_sonnet(id: &str) -> Value {
    claude_model("Claude Sonnet 5.6", id)
}

fn claude_opus(id: &str) -> Value {
    claude_adaptive("Claude Opus 5.6", id)
}

fn glm_5_4(context: u32) -> Value {
    json!({
        "name": "GLM-5.4",
        "reasoning": true,
        "input": ["text", "image"],
        "contextWindow": context,
        "maxTokens": 131_072,
        "id": "glm-5.4",
        "thinkingLevelMap": {},
    })
}

fn glm_5_3() -> Value {
    json!({
        "name": "GLM-5.3",
        "reasoning": true,
        "input": ["text"],
        "contextWindow": 1_000_000,
        "maxTokens": 131_072,
        "id": "glm-5.3",
        "thinkingLevelMap": {},
    })
}

fn deepseek_model(name: &str, id: &str) -> Value {
    json!({
        "name": name,
        "reasoning": true,
        "input": ["text", "image"],
        "contextWindow": 1_000_000,
        "maxTokens": 384_000,
        "id": id,
        "thinkingLevelMap": {
            "minimal": null,
            "low": null,
            "medium": null,
            "high": "high",
            "max": "max",
        },
    })
}

fn deepseek_settings() -> Value {
    json!({
        "name": "DeepSeek",
        "baseUrl": "https://api.deepseek.com/v1",
        "api": "openai-completions",
        "apiKey": "",
        "models": [deepseek_model("DeepSeek V4.1 Flash", "deepseek-flash")],
    })
}

fn zhipu_glm_settings() -> Value {
    json!({
        "name": "Zhipu GLM",
        "baseUrl": "https://open.bigmodel.cn/api/coding/paas/v4",
        "api": "openai-completions",
        "apiKey": "",
        "models": [glm_5_4(1_048_576), glm_5_3()],
    })
}

fn zhipu_glm_en_settings() -> Value {
    json!({
        "name": "Zhipu GLM en",
        "baseUrl": "https://api.z.ai/api/coding/paas/v4",
        "api": "openai-completions",
        "apiKey": "",
        "models": [glm_5_4(1_048_576), glm_5_3()],
    })
}

fn modelscope_settings() -> Value {
    json!({
        "name": "ModelScope",
        "baseUrl": "https://api-inference.modelscope.cn/v1",
        "api": "openai-completions",
        "apiKey": "",
        "models": [{
            "name": "GLM-5.2",
            "reasoning": true,
            "input": ["text"],
            "contextWindow": 1_000_000,
            "maxTokens": 131_072,
            "id": "ZhipuAI/GLM-5.2",
            "thinkingLevelMap": {},
        }],
    })
}

fn minimax_model(id: &str) -> Value {
    json!({
        "name": id,
        "reasoning": true,
        "input": ["text", "image"],
        "contextWindow": 1_000_000,
        "maxTokens": 131_072,
        "id": id,
        "thinkingLevelMap": {
            "off": null,
            "minimal": null,
            "low": "low",
            "medium": "medium",
            "high": "high",
            "xhigh": "xhigh",
            "max": "max",
        },
    })
}

fn minimax_settings() -> Value {
    json!({
        "name": "MiniMax",
        "baseUrl": "https://api.minimaxi.com/v1",
        "api": "openai-completions",
        "apiKey": "",
        "models": [minimax_model("MiniMax-M4"), minimax_model("MiniMax-M3.1-Flash")],
    })
}

fn xiaomi_model(name: &str, id: &str, input: &[&str], compat: bool) -> Value {
    let mut model = json!({
        "name": name,
        "reasoning": true,
        "input": input,
        "contextWindow": 1_048_576,
        "maxTokens": 131_072,
        "id": id,
        "thinkingLevelMap": {},
    });
    if compat {
        model["compat"] = json!({
            "requiresReasoningContentOnAssistantMessages": true,
            "thinkingFormat": "deepseek",
        });
    }
    model
}

fn xiaomi_mimo_settings() -> Value {
    json!({
        "name": "Xiaomi MiMo",
        "baseUrl": "https://api.xiaomimimo.com/v1",
        "api": "openai-completions",
        "apiKey": "",
        "models": [
            xiaomi_model(
                "MiMo V2.6 Pro",
                "mimo-v2.6-pro",
                &["text", "image"],
                true,
            ),
            xiaomi_model(
                "MiMo V2.6 Flash",
                "mimo-v2.6-flash",
                &["text", "image"],
                true,
            ),
            xiaomi_model(
                "MiMo V2.6 Pro UltraSpeed",
                "mimo-v2.6-pro-ultraspeed",
                &["text", "image"],
                true,
            ),
        ],
    })
}

fn xiaomi_mimo_token_plan_settings() -> Value {
    json!({
        "name": "Xiaomi MiMo Token Plan (China)",
        "baseUrl": "https://token-plan-cn.xiaomimimo.com/v1",
        "api": "openai-completions",
        "apiKey": "",
        "models": [
            xiaomi_model("MiMo V2.6 Pro", "mimo-v2.6-pro", &["text", "image"], true),
            xiaomi_model("MiMo V2.6 Flash", "mimo-v2.6-flash", &["text", "image"], true),
        ],
    })
}

fn opencode_compat(extra: Value) -> Value {
    let mut compat = json!({
        "supportsStore": false,
        "supportsDeveloperRole": false,
        "maxTokensField": "max_tokens",
    });
    if let (Some(compat), Some(extra)) = (compat.as_object_mut(), extra.as_object()) {
        compat.extend(extra.clone());
    }
    compat
}

fn opencode_go_settings() -> Value {
    let thinking_levels = json!({
        "minimal": null,
        "low": null,
        "medium": null,
        "high": "high",
        "max": "max",
    });
    let mut glm = glm_5_4(1_000_000);
    glm["compat"] = opencode_compat(json!({}));
    json!({
        "name": "OpenCode Go",
        "baseUrl": "https://opencode.ai/zen/go/v1",
        "api": "openai-completions",
        "apiKey": "",
        "models": [
            glm,
            {
                "name": "GLM-5.3",
                "reasoning": true,
                "input": ["text"],
                "contextWindow": 1_048_576,
                "maxTokens": 131_072,
                "id": "glm-5.3",
                "compat": opencode_compat(json!({})),
                "thinkingLevelMap": {
                    "off": null,
                    "minimal": null,
                    "low": null,
                    "medium": null,
                    "high": "high",
                    "xhigh": null,
                    "max": "max",
                },
            },
            {
                "name": "GLM-5.3 Flash",
                "reasoning": true,
                "input": ["text", "image"],
                "contextWindow": 1_048_576,
                "maxTokens": 131_072,
                "id": "glm-5.3-flash",
                "compat": opencode_compat(json!({})),
                "thinkingLevelMap": {},
            },
            {
                "name": "Kimi K3.1 Pro",
                "reasoning": true,
                "input": ["text", "image"],
                "contextWindow": 1_048_576,
                "maxTokens": 131_072,
                "id": "kimi-k3.1-pro",
                "compat": opencode_compat(json!({})),
                "thinkingLevelMap": {},
            },
            {
                "name": "DeepSeek V4.1 Flash",
                "reasoning": true,
                "input": ["text", "image"],
                "contextWindow": 1_000_000,
                "maxTokens": 384_000,
                "id": "deepseek-v4.1-flash",
                "compat": opencode_compat(json!({
                    "requiresReasoningContentOnAssistantMessages": true,
                    "thinkingFormat": "deepseek",
                })),
                "thinkingLevelMap": thinking_levels,
            },
            {
                "name": "MiMo V2.6 Pro",
                "reasoning": true,
                "input": ["text", "image"],
                "contextWindow": 1_048_576,
                "maxTokens": 131_072,
                "id": "mimo-v2.6-pro",
                "compat": opencode_compat(json!({})),
                "thinkingLevelMap": {},
            },
            {
                "name": "Qwen3.8 Max",
                "reasoning": true,
                "input": ["text", "image"],
                "contextWindow": 983_616,
                "maxTokens": 131_072,
                "id": "qwen3.8-max",
                "compat": opencode_compat(json!({})),
                "thinkingLevelMap": {},
            },
            {
                "name": "MiniMax-M3.1-Flash",
                "reasoning": true,
                "input": ["text", "image"],
                "contextWindow": 1_000_000,
                "maxTokens": 128_000,
                "id": "minimax-m3.1-flash",
                "compat": opencode_compat(json!({})),
                "thinkingLevelMap": {},
            },
        ],
    })
}

fn openrouter_settings() -> Value {
    json!({
        "name": "OpenRouter",
        "baseUrl": "https://openrouter.ai/api",
        "api": "anthropic-messages",
        "apiKey": "",
        "models": [
            claude_opus("anthropic/claude-opus-5.6"),
            claude_sonnet("anthropic/claude-sonnet-5.6"),
            claude_model("Claude Haiku 5.5", "anthropic/claude-haiku-5.5"),
            claude_adaptive("Claude Fable 5.2", "anthropic/claude-fable-5.2"),
        ],
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn pi_preset_scope_is_the_selected_upstream_subset() {
        assert_eq!(
            PI_BUILTIN_PROVIDER_PRESETS
                .iter()
                .map(|preset| preset.label)
                .collect::<Vec<_>>(),
            [
                "DeepSeek",
                "Zhipu GLM",
                "Zhipu GLM en",
                "ModelScope",
                "MiniMax",
                "Xiaomi MiMo",
                "Xiaomi MiMo Token Plan (China)",
                "OpenCode Go",
                "OpenRouter",
            ]
        );
    }

    #[test]
    fn pi_preset_keys_are_unique_and_native_settings_are_complete() {
        let presets = PI_BUILTIN_PROVIDER_PRESETS.iter();
        let mut keys = HashSet::new();
        for preset in presets {
            assert!(keys.insert(preset.provider_key), "duplicate provider key");
            let settings = preset.settings_config();
            assert_eq!(settings["name"], preset.label);
            assert!(settings["baseUrl"].is_string());
            assert!(settings["api"].is_string());
            assert_eq!(settings["apiKey"], "");
            assert!(settings["models"]
                .as_array()
                .is_some_and(|items| !items.is_empty()));
        }
    }
}
