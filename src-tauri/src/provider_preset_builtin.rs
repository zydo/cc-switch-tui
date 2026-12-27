use crate::app_config::AppType;
use serde_json::{json, Value};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum BuiltinProviderPresetId {
    DeepSeek,
    Kimi,
    Qwen,
    ZhipuGlm,
    ZhipuGlmEn,
    ModelScope,
    MiniMax,
    XiaomiMimo,
    XiaomiMimoTokenPlan,
    OpenCodeGo,
    OpenRouter,
}

impl BuiltinProviderPresetId {
    pub(crate) const ALL: [BuiltinProviderPresetId; 11] = [
        Self::DeepSeek,
        Self::Kimi,
        Self::Qwen,
        Self::ZhipuGlm,
        Self::ZhipuGlmEn,
        Self::ModelScope,
        Self::MiniMax,
        Self::XiaomiMimo,
        Self::XiaomiMimoTokenPlan,
        Self::OpenCodeGo,
        Self::OpenRouter,
    ];

    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::DeepSeek => "deepseek",
            Self::Kimi => "kimi",
            Self::Qwen => "qwen",
            Self::ZhipuGlm => "zhipu_glm",
            Self::ZhipuGlmEn => "zhipu_glm_en",
            Self::ModelScope => "modelscope",
            Self::MiniMax => "minimax",
            Self::XiaomiMimo => "xiaomi_mimo",
            Self::XiaomiMimoTokenPlan => "xiaomi_mimo_token_plan",
            Self::OpenCodeGo => "opencode_go",
            Self::OpenRouter => "openrouter",
        }
    }

    pub(crate) fn parse(value: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|preset| preset.as_str() == value)
    }
}

/// The apps with their own version of the built-in vendor presets.
const PRESET_APPS: [AppType; 3] = [AppType::Claude, AppType::Codex, AppType::Agy];

/// `app`'s version of `preset` as a provider, if the app has one.
pub(crate) fn preset_provider(
    app_type: &AppType,
    preset: BuiltinProviderPresetId,
) -> Option<crate::Provider> {
    serde_json::from_value(builtin_provider_preset_value(app_type, preset)?).ok()
}

/// Every endpoint the vendor behind `preset` serves, one per wire format,
/// gathered from each app's version of the preset (the presets stay the
/// only place the URLs are written). Their dialect is the preset's.
pub(crate) fn preset_endpoints(preset: BuiltinProviderPresetId) -> Vec<crate::domain::Endpoint> {
    let mut endpoints: Vec<crate::domain::Endpoint> = Vec::new();
    for app in PRESET_APPS {
        let Some(provider) = preset_provider(&app, preset) else {
            continue;
        };
        let (pool, _) = crate::pool::split(&app, &provider, None);
        for mut endpoint in pool.endpoints {
            if endpoints
                .iter()
                .any(|known| known.format == endpoint.format)
            {
                continue;
            }
            endpoint.dialect = preset_dialect(preset);
            endpoint.dialect_chosen = true;
            endpoints.push(endpoint);
        }
    }
    for (format, url) in other_vendor_endpoints(preset) {
        if endpoints.iter().any(|known| known.format == *format) {
            continue;
        }
        let mut endpoint = crate::domain::Endpoint::new(*format, preset_dialect(preset), *url);
        endpoint.dialect_chosen = true;
        endpoints.push(endpoint);
    }
    endpoints
}

/// The vendor's documented endpoints no app's version of its preset uses,
/// so that an app speaking that format talks to the vendor directly instead
/// of through the proxy. Checked against the vendors' API docs, 2026-12-11.
fn other_vendor_endpoints(
    preset: BuiltinProviderPresetId,
) -> &'static [(crate::domain::WireFormat, &'static str)] {
    use crate::domain::WireFormat::{Anthropic, OpenAiChat, OpenAiResponses};
    use BuiltinProviderPresetId::*;
    match preset {
        // platform.kimi.ai: /v1 serves chat completions and responses.
        Kimi => &[
            (OpenAiResponses, "https://api.moonshot.ai/v1"),
            (Anthropic, "https://api.moonshot.ai/anthropic"),
        ],
        // Model Studio base URLs, Singapore (DashScope domain).
        Qwen => &[(
            Anthropic,
            "https://dashscope-intl.aliyuncs.com/apps/anthropic",
        )],
        MiniMax => &[(OpenAiChat, "https://api.minimaxi.com/v1")],
        XiaomiMimo => &[(OpenAiChat, "https://api.xiaomimimo.com/v1")],
        XiaomiMimoTokenPlan => &[(OpenAiChat, "https://token-plan-cn.xiaomimimo.com/v1")],
        OpenRouter => &[(OpenAiChat, "https://openrouter.ai/api/v1")],
        ZhipuGlm => &[(OpenAiChat, "https://open.bigmodel.cn/api/coding/paas/v4")],
        ZhipuGlmEn => &[(OpenAiChat, "https://api.z.ai/api/coding/paas/v4")],
        DeepSeek | ModelScope | OpenCodeGo => &[],
    }
}

/// The vendor preset whose addresses `urls` all are, if any. A provider
/// with one endpoint at a relay is not the vendor's.
pub(crate) fn preset_at<'a>(
    urls: impl IntoIterator<Item = &'a str>,
) -> Option<BuiltinProviderPresetId> {
    let normalize = crate::domain::url_key;
    let urls: Vec<String> = urls.into_iter().map(normalize).collect();
    if urls.is_empty() {
        return None;
    }
    BuiltinProviderPresetId::ALL.into_iter().find(|preset| {
        let vendor: Vec<String> = preset_endpoints(*preset)
            .iter()
            .map(|endpoint| normalize(&endpoint.base_url))
            .collect();
        urls.iter().all(|url| vendor.contains(url))
    })
}

/// The models the vendor behind `preset` offers by default, its main model
/// first, as the apps' versions of the preset name them.
pub(crate) fn preset_models(preset: BuiltinProviderPresetId) -> Vec<String> {
    for app in PRESET_APPS {
        let Some(provider) = preset_provider(&app, preset) else {
            continue;
        };
        let models = crate::pool::split(&app, &provider, None).0.models;
        if !models.is_empty() {
            return models;
        }
    }
    Vec::new()
}

pub(crate) fn builtin_provider_preset_value(
    app_type: &AppType,
    preset: BuiltinProviderPresetId,
) -> Option<Value> {
    let mut value = match app_type {
        AppType::Claude => Some(claude_provider_preset(preset)),
        AppType::Codex => Some(codex_provider_preset(preset)),
        AppType::Agy => agy_provider_preset(preset),
        _ => None,
    }?;
    if !value.get("meta").is_some_and(Value::is_object) {
        value["meta"] = json!({});
    }
    value["meta"]["dialect"] = json!(preset_dialect(preset));
    value["meta"]["preset"] = json!(preset.as_str());
    Some(value)
}

/// The dialect a preset's endpoints speak, so the proxy need not guess it
/// from the URL.
fn preset_dialect(preset: BuiltinProviderPresetId) -> crate::domain::Dialect {
    use crate::domain::Dialect;
    use BuiltinProviderPresetId::*;
    match preset {
        DeepSeek => Dialect::DeepSeek,
        Kimi => Dialect::Kimi,
        Qwen => Dialect::Qwen,
        ZhipuGlm | ZhipuGlmEn => Dialect::Glm,
        // A gateway to several vendors' models; its saved reasoning settings
        // describe the default model.
        ModelScope => Dialect::Standard,
        MiniMax => Dialect::MiniMax,
        XiaomiMimo | XiaomiMimoTokenPlan => Dialect::MiMo,
        OpenCodeGo => Dialect::OpenCodeZen,
        OpenRouter => Dialect::OpenRouter,
    }
}

fn compatible_vendor_info(
    preset: BuiltinProviderPresetId,
) -> (
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    &'static str,
) {
    match preset {
        BuiltinProviderPresetId::Kimi => (
            "Kimi",
            "https://platform.moonshot.ai",
            "https://api.moonshot.ai/v1",
            "kimi-k3.1-pro",
            "moonshot",
        ),
        BuiltinProviderPresetId::Qwen => (
            "Qwen",
            "https://www.alibabacloud.com/product/modelstudio",
            "https://dashscope-intl.aliyuncs.com/compatible-mode/v1",
            "qwen3.8-max",
            "qwen",
        ),
        _ => unreachable!("only additional compatible vendors"),
    }
}

fn agy_provider_preset(preset: BuiltinProviderPresetId) -> Option<Value> {
    use BuiltinProviderPresetId::*;
    let mut seed = match preset {
        DeepSeek | Kimi | Qwen => codex_provider_preset(preset),
        ZhipuGlm | ZhipuGlmEn => claude_provider_preset(preset),
        _ => return None,
    };
    let (base, model, protocol) = if matches!(preset, DeepSeek | Kimi | Qwen) {
        let config: toml::Value = seed["settingsConfig"]["config"].as_str()?.parse().ok()?;
        (
            config["model_providers"]["custom"]["base_url"]
                .as_str()?
                .to_owned(),
            config["model"].as_str()?.to_owned(),
            "openai",
        )
    } else {
        let env = &seed["settingsConfig"]["env"];
        (
            env["ANTHROPIC_BASE_URL"].as_str()?.to_owned(),
            env["ANTHROPIC_MODEL"]
                .as_str()?
                .trim_end_matches("[1M]")
                .to_owned(),
            "anthropic",
        )
    };
    // Native gateway limits differ from the working window in a Codex profile.
    let (context, output) = match preset {
        DeepSeek => (1_048_576, 393_216),
        ZhipuGlm | ZhipuGlmEn => (1_048_576, 131_072),
        // agy reserves at least half of the context for input.
        Kimi => (1_048_576, 524_288),
        Qwen => (1_000_000, 131_072),
        _ => return None,
    };
    seed["settingsConfig"] = json!({
        "env": {"GEMINI_API_KEY": "", "GOOGLE_GEMINI_BASE_URL": base},
        "gateway": {
            "wireProtocol": protocol,
            "models": [model],
            "defaultModel": model,
            "modelOptions": {
                (model): {
                    "maxTokens": context,
                    "maxOutputTokens": output,
                    "supportsThinking": true,
                },
            },
        },
    });
    seed.as_object_mut()?.remove("meta");
    Some(seed)
}

pub(crate) fn with_opencode_go_usage_script(mut provider: Value) -> Value {
    let Some(provider_obj) = provider.as_object_mut() else {
        return provider;
    };
    let meta = provider_obj.entry("meta").or_insert_with(|| json!({}));
    if let Some(meta_obj) = meta.as_object_mut() {
        meta_obj.entry("usage_script").or_insert_with(|| {
            json!({
                "enabled": true,
                "language": "javascript",
                "code": "",
                "timeout": 10,
                "templateType": "token_plan",
                "autoQueryInterval": 5,
                "codingPlanProvider": "opencode_go",
            })
        });
    }
    provider
}

#[allow(clippy::too_many_arguments)]
fn claude_provider(
    name: &str,
    website_url: &str,
    base_url: &str,
    api_key_field: &str,
    model: &str,
    haiku_model: &str,
    sonnet_model: &str,
    opus_model: &str,
    category: &str,
    icon: &str,
    icon_color: &str,
    env_extra: Option<Value>,
) -> Value {
    let mut env = json!({
        "ANTHROPIC_BASE_URL": base_url,
        (api_key_field): "",
        "ANTHROPIC_MODEL": model,
        "ANTHROPIC_DEFAULT_HAIKU_MODEL": haiku_model,
        "ANTHROPIC_DEFAULT_SONNET_MODEL": sonnet_model,
        "ANTHROPIC_DEFAULT_OPUS_MODEL": opus_model,
    });
    if let (Some(env), Some(extra)) = (
        env.as_object_mut(),
        env_extra.and_then(|v| v.as_object().cloned()),
    ) {
        env.extend(extra);
    }

    let mut provider = json!({
        "id": "",
        "name": name,
        "websiteUrl": website_url,
        "category": category,
        "icon": icon,
        "iconColor": icon_color,
        "settingsConfig": { "env": env },
    });
    if api_key_field == "ANTHROPIC_API_KEY" {
        provider["meta"] = json!({ "apiKeyField": "ANTHROPIC_API_KEY" });
    }
    provider
}

fn claude_provider_preset(preset: BuiltinProviderPresetId) -> Value {
    use BuiltinProviderPresetId::*;

    match preset {
        Kimi | Qwen => {
            let (name, website, base, model, icon) = compatible_vendor_info(preset);
            let long_model = format!("{model}[1M]");
            let mut seed = claude_provider(
                name,
                website,
                base,
                "ANTHROPIC_AUTH_TOKEN",
                &long_model,
                model,
                &long_model,
                &long_model,
                "cn_official",
                icon,
                "#6366F1",
                None,
            );
            seed["meta"] = json!({"apiFormat":"openai_chat"});
            seed
        }
        DeepSeek => claude_provider(
            "DeepSeek",
            "https://platform.deepseek.com",
            "https://api.deepseek.com/anthropic",
            "ANTHROPIC_AUTH_TOKEN",
            "deepseek-flash[1M]",
            "deepseek-flash[1M]",
            "deepseek-flash[1M]",
            "deepseek-flash[1M]",
            "cn_official",
            "deepseek",
            "#1E88E5",
            None,
        ),
        ZhipuGlm => claude_provider(
            "Zhipu GLM",
            "https://open.bigmodel.cn",
            "https://open.bigmodel.cn/api/anthropic",
            "ANTHROPIC_AUTH_TOKEN",
            "glm-5.4[1M]",
            "glm-5.3-flash",
            "glm-5.4[1M]",
            "glm-5.4[1M]",
            "cn_official",
            "zhipu",
            "#0F62FE",
            None,
        ),
        ZhipuGlmEn => claude_provider(
            "Zhipu GLM en",
            "https://z.ai",
            "https://api.z.ai/api/anthropic",
            "ANTHROPIC_AUTH_TOKEN",
            "glm-5.4[1M]",
            "glm-5.3-flash",
            "glm-5.4[1M]",
            "glm-5.4[1M]",
            "cn_official",
            "zhipu",
            "#0F62FE",
            None,
        ),
        ModelScope => claude_provider(
            "ModelScope",
            "https://modelscope.cn",
            "https://api-inference.modelscope.cn",
            "ANTHROPIC_AUTH_TOKEN",
            "ZhipuAI/GLM-5.2[1M]",
            "ZhipuAI/GLM-5.2[1M]",
            "ZhipuAI/GLM-5.2[1M]",
            "ZhipuAI/GLM-5.2[1M]",
            "aggregator",
            "modelscope",
            "#624AFF",
            None,
        ),
        MiniMax => claude_provider(
            "MiniMax",
            "https://platform.minimaxi.com",
            "https://api.minimaxi.com/anthropic",
            "ANTHROPIC_AUTH_TOKEN",
            "MiniMax-M4[1M]",
            "MiniMax-M3.1-Flash",
            "MiniMax-M4[1M]",
            "MiniMax-M4[1M]",
            "cn_official",
            "minimax",
            "#FF6B6B",
            Some(json!({
                "API_TIMEOUT_MS": "3000000",
                "CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC": 1,
            })),
        ),
        XiaomiMimo => claude_provider(
            "Xiaomi MiMo",
            "https://platform.xiaomimimo.com",
            "https://api.xiaomimimo.com/anthropic",
            "ANTHROPIC_AUTH_TOKEN",
            "mimo-v2.6-pro[1M]",
            "mimo-v2.6-pro[1M]",
            "mimo-v2.6-pro[1M]",
            "mimo-v2.6-pro[1M]",
            "cn_official",
            "xiaomimimo",
            "#000000",
            None,
        ),
        XiaomiMimoTokenPlan => claude_provider(
            "Xiaomi MiMo Token Plan (China)",
            "https://platform.xiaomimimo.com/#/token-plan",
            "https://token-plan-cn.xiaomimimo.com/anthropic",
            "ANTHROPIC_AUTH_TOKEN",
            "mimo-v2.6-pro[1M]",
            "mimo-v2.6-pro[1M]",
            "mimo-v2.6-pro[1M]",
            "mimo-v2.6-pro[1M]",
            "cn_official",
            "xiaomimimo",
            "#000000",
            None,
        ),
        OpenCodeGo => with_opencode_go_usage_script(claude_provider(
            "OpenCode Go",
            "https://opencode.ai/go",
            "https://opencode.ai/zen/go",
            "ANTHROPIC_API_KEY",
            "deepseek-v4.1-flash[1M]",
            "deepseek-v4.1-flash[1M]",
            "deepseek-v4.1-flash[1M]",
            "deepseek-v4.1-flash[1M]",
            "third_party",
            "opencode",
            "#211E1E",
            None,
        )),
        OpenRouter => claude_provider(
            "OpenRouter",
            "https://openrouter.ai",
            "https://openrouter.ai/api",
            "ANTHROPIC_AUTH_TOKEN",
            "anthropic/claude-sonnet-5.6",
            "anthropic/claude-haiku-5.5",
            "anthropic/claude-sonnet-5.6",
            "anthropic/claude-opus-5.6",
            "aggregator",
            "openrouter",
            "#6566F1",
            None,
        ),
    }
}

fn codex_config(provider_name: &str, base_url: &str, model: &str, effort: &str) -> String {
    let context = if matches!(
        model.strip_prefix("openai/").unwrap_or(model),
        "gpt-6.2-sol" | "gpt-6.2-astra" | "gpt-6.3-astra"
    ) {
        "model_context_window = 1000000\n"
    } else if provider_name == "zhipu_glm" && model == "glm-5.4" {
        // BigModel recommends this working window within the 1M catalog limit.
        "model_context_window = 512000\n"
    } else {
        ""
    };
    format!(
        r#"{context}model_provider = "custom"
model = "{model}"
model_reasoning_effort = "{effort}"
disable_response_storage = true

[model_providers.custom]
name = "{provider_name}"
base_url = "{base_url}"
wire_api = "responses"
requires_openai_auth = true"#
    )
}

#[allow(clippy::too_many_arguments)]
fn codex_provider(
    name: &str,
    website_url: &str,
    provider_name: &str,
    base_url: &str,
    model: &str,
    category: &str,
    icon: &str,
    icon_color: &str,
    api_format: Option<&str>,
    model_catalog: Vec<Value>,
    reasoning: Option<Value>,
) -> Value {
    let mut meta = serde_json::Map::new();
    if let Some(api_format) = api_format {
        meta.insert("apiFormat".to_string(), json!(api_format));
    }
    if let Some(reasoning) = reasoning {
        meta.insert("codexChatReasoning".to_string(), reasoning);
    }

    // A hard-coded TOML effort overrides the selected catalog entry in Codex.
    let effort = model_catalog
        .iter()
        .find(|entry| entry["model"] == model)
        .and_then(|entry| entry["defaultReasoningLevel"].as_str())
        .unwrap_or("high");
    let mut settings = json!({
        "config": codex_config(provider_name, base_url, model, effort),
    });
    if !model_catalog.is_empty() {
        settings["modelCatalog"] = json!({ "models": model_catalog });
    }

    let mut provider = json!({
        "id": "",
        "name": name,
        "websiteUrl": website_url,
        "category": category,
        "icon": icon,
        "iconColor": icon_color,
        "settingsConfig": settings,
    });
    if !meta.is_empty() {
        provider["meta"] = Value::Object(meta);
    }
    provider
}

fn chat_reasoning(
    thinking_param: &str,
    supports_effort: bool,
    effort_value_mode: Option<&str>,
) -> Value {
    let mut reasoning = json!({
        "supportsThinking": true,
        "supportsEffort": supports_effort,
        "thinkingParam": thinking_param,
        "effortParam": if supports_effort { "reasoning_effort" } else { "none" },
        "outputFormat": "reasoning_content",
    });
    if let Some(mode) = effort_value_mode {
        reasoning["effortValueMode"] = json!(mode);
    }
    reasoning
}

// 2026-12-26: Z.ai and BigModel Coding Plan use Responses for Codex.
fn glm_catalog_entry(model: &str, name: &str, input: &[&str]) -> Value {
    json!({
        "model": model,
        "displayName": name,
        "contextWindow": 1_048_576,
        "inputModalities": input,
        "supportsParallelToolCalls": true,
        "reasoningLevels": ["low", "high", "max"],
        "defaultReasoningLevel": "max",
    })
}

fn mimo_catalog(include_ultraspeed: bool) -> Vec<Value> {
    let base_instructions = "You are MiMo, an AI assistant developed by Xiaomi. Today's date: {date} {week}. Your knowledge cutoff date is December 2024.";
    let mut models = vec![
        json!({
            "model": "mimo-v2.6-pro",
            "displayName": "MiMo V2.6 Pro",
            "contextWindow": 1_048_576,
            "inputModalities": ["text", "image"],
            "supportsParallelToolCalls": false,
            "reasoningLevels": ["none", "low", "medium", "high"],
            "defaultReasoningLevel": "low",
            "baseInstructions": base_instructions,
        }),
        json!({
            "model": "mimo-v2.6-flash",
            "displayName": "MiMo V2.6 Flash",
            "contextWindow": 1_048_576,
            "inputModalities": ["text", "image"],
            "supportsParallelToolCalls": false,
            "reasoningLevels": ["none", "low", "medium", "high"],
            "defaultReasoningLevel": "low",
            "baseInstructions": base_instructions,
        }),
    ];
    if include_ultraspeed {
        models.push(json!({
            "model": "mimo-v2.6-pro-ultraspeed",
            "displayName": "MiMo V2.6 Pro UltraSpeed",
            "contextWindow": 1_048_576,
            "inputModalities": ["text", "image"],
            "supportsParallelToolCalls": false,
            "reasoningLevels": ["none", "low", "medium", "high"],
            "defaultReasoningLevel": "low",
            "baseInstructions": base_instructions,
        }));
    }
    models
}

fn codex_provider_preset(preset: BuiltinProviderPresetId) -> Value {
    use BuiltinProviderPresetId::*;

    match preset {
        Kimi | Qwen => {
            let (name, website, base, model, icon) = compatible_vendor_info(preset);
            codex_provider(
                name,
                website,
                icon,
                base,
                model,
                "cn_official",
                icon,
                "#6366F1",
                Some("openai_chat"),
                // Chat transport supports a thinking toggle, not the Responses effort menu.
                vec![json!({
                    "model": model,
                    "displayName": if preset == Qwen { "Qwen3.8 Max" } else { "Kimi K3.1 Pro" },
                    "contextWindow": if preset == Qwen { 983_616 } else { 1_048_576 },
                    "inputModalities": ["text", "image"],
                })],
                None,
            )
        }
        DeepSeek => codex_provider(
            "DeepSeek",
            "https://platform.deepseek.com",
            "deepseek",
            "https://api.deepseek.com",
            "deepseek-flash",
            "cn_official",
            "deepseek",
            "#1E88E5",
            Some("openai_responses"),
            vec![json!({
                "model": "deepseek-flash",
                "displayName": "DeepSeek V4.1 Flash",
                "contextWindow": 1_048_576,
                "inputModalities": ["text", "image"],
                "reasoningLevels": ["low", "high", "max"],
            })],
            None,
        ),
        ZhipuGlm | ZhipuGlmEn => {
            let (name, website, provider_name, base_url) = if preset == ZhipuGlm {
                (
                    "Zhipu GLM",
                    "https://open.bigmodel.cn",
                    "zhipu_glm",
                    "https://open.bigmodel.cn/api/v1",
                )
            } else {
                (
                    "Zhipu GLM en",
                    "https://z.ai",
                    "zhipu_glm_en",
                    "https://api.z.ai/api/v1",
                )
            };
            codex_provider(
                name,
                website,
                provider_name,
                base_url,
                "glm-5.4",
                "cn_official",
                "zhipu",
                "#0F62FE",
                Some("openai_responses"),
                vec![
                    glm_catalog_entry("glm-5.4", "GLM-5.4", &["text", "image"]),
                    glm_catalog_entry("glm-5.3", "GLM-5.3", &["text"]),
                    glm_catalog_entry("glm-5.3-flash", "GLM-5.3-Flash", &["text", "image"]),
                ],
                None,
            )
        }
        ModelScope => codex_provider(
            "ModelScope",
            "https://modelscope.cn",
            "modelscope",
            "https://api-inference.modelscope.cn/v1",
            "ZhipuAI/GLM-5.2",
            "aggregator",
            "modelscope",
            "#624AFF",
            Some("openai_chat"),
            vec![json!({
                "model": "ZhipuAI/GLM-5.2",
                "displayName": "ZhipuAI / GLM-5.2",
                "contextWindow": 200_000,
            })],
            Some(chat_reasoning("enable_thinking", false, None)),
        ),
        MiniMax => codex_provider(
            "MiniMax",
            "https://platform.minimaxi.com",
            "minimax",
            "https://api.minimaxi.com/v1",
            "MiniMax-M4",
            "cn_official",
            "minimax",
            "#FF6B6B",
            Some("openai_responses"),
            vec![
                json!({
                    "model": "MiniMax-M4",
                    "displayName": "MiniMax-M4",
                    "contextWindow": 1_000_000,
                    "reasoningLevels": ["low", "medium", "high", "xhigh", "max"],
                    "defaultReasoningLevel": "max",
                    "supportsParallelToolCalls": true,
                    "inputModalities": ["text", "image"],
                    "baseInstructions": "You are Codex, a coding agent based on MiniMax-M4. You and the user share the same workspace and collaborate to achieve the user's goals.",
                }),
                json!({
                    "model": "MiniMax-M3.1-Flash",
                    "displayName": "MiniMax-M3.1-Flash",
                    "contextWindow": 1_000_000,
                    "reasoningLevels": ["low", "medium", "high", "xhigh", "max"],
                    "supportsParallelToolCalls": true,
                    "inputModalities": ["text", "image"],
                    "baseInstructions": "You are Codex, a coding agent based on MiniMax-M3.1-Flash. You and the user share the same workspace and collaborate to achieve the user's goals.",
                }),
                json!({
                    "model": "MiniMax-M3",
                    "displayName": "MiniMax-M3",
                    "contextWindow": 1_000_000,
                    "reasoningLevels": ["none", "high"],
                    "supportsParallelToolCalls": true,
                    "inputModalities": ["text", "image"],
                    "baseInstructions": "You are Codex, a coding agent based on MiniMax-M3. You and the user share the same workspace and collaborate to achieve the user's goals.",
                }),
            ],
            None,
        ),
        XiaomiMimo | XiaomiMimoTokenPlan => {
            let (name, website, provider_name, base_url) = if preset == XiaomiMimo {
                (
                    "Xiaomi MiMo",
                    "https://platform.xiaomimimo.com",
                    "xiaomi_mimo",
                    "https://api.xiaomimimo.com/v1",
                )
            } else {
                (
                    "Xiaomi MiMo Token Plan (China)",
                    "https://platform.xiaomimimo.com/#/token-plan",
                    "xiaomi_mimo_token_plan",
                    "https://token-plan-cn.xiaomimimo.com/v1",
                )
            };
            codex_provider(
                name,
                website,
                provider_name,
                base_url,
                "mimo-v2.6-pro",
                "cn_official",
                "xiaomimimo",
                "#000000",
                Some("openai_responses"),
                mimo_catalog(preset == XiaomiMimo),
                None,
            )
        }
        OpenCodeGo => with_opencode_go_usage_script(codex_provider(
            "OpenCode Go",
            "https://opencode.ai/go",
            "opencode_go",
            "https://opencode.ai/zen/go/v1",
            "glm-5.4",
            "third_party",
            "opencode",
            "#211E1E",
            Some("openai_chat"),
            vec![
                json!({ "model": "glm-5.4", "displayName": "GLM 5.4", "contextWindow": 1_000_000, "inputModalities": ["text", "image"], "reasoningLevels": ["low", "high", "max"], "defaultReasoningLevel": "high" }),
                json!({ "model": "glm-5.3", "displayName": "GLM 5.3", "contextWindow": 1_000_000, "reasoningLevels": ["low", "high", "max"], "defaultReasoningLevel": "high" }),
                json!({ "model": "glm-5.3-flash", "displayName": "GLM 5.3 Flash", "contextWindow": 1_000_000, "inputModalities": ["text", "image"], "reasoningLevels": ["low", "high", "max"], "defaultReasoningLevel": "high" }),
                json!({ "model": "kimi-k3.1-pro", "displayName": "Kimi K3.1 Pro", "contextWindow": 1_048_576, "inputModalities": ["text", "image"], "reasoningLevels": ["max"] }),
                json!({ "model": "deepseek-v4.1-flash", "displayName": "DeepSeek V4.1 Flash", "contextWindow": 1_048_576, "inputModalities": ["text", "image"], "reasoningLevels": ["low", "high", "max"] }),
                json!({ "model": "mimo-v2.6-pro", "displayName": "MiMo V2.6 Pro", "contextWindow": 1_048_576, "inputModalities": ["text", "image"] }),
            ],
            Some(chat_reasoning("none", true, Some("zen"))),
        )),
        OpenRouter => codex_provider(
            "OpenRouter",
            "https://openrouter.ai",
            "openrouter",
            "https://openrouter.ai/api/v1",
            "openai/gpt-6.2-sol",
            "aggregator",
            "openrouter",
            "#6566F1",
            None,
            Vec::new(),
            None,
        ),
    }
}

#[cfg(test)]
mod agy_tests {
    use super::*;
    #[test]
    fn agy_presets_reuse_shared_vendor_metadata_and_native_model_catalogs() {
        use BuiltinProviderPresetId::*;
        for preset in [DeepSeek, ZhipuGlm, ZhipuGlmEn, Kimi, Qwen] {
            let agy = builtin_provider_preset_value(&AppType::Agy, preset).unwrap();
            let source = if matches!(preset, ZhipuGlm | ZhipuGlmEn) {
                claude_provider_preset(preset)
            } else {
                codex_provider_preset(preset)
            };
            assert_eq!(agy["name"], source["name"]);
            assert_eq!(agy["websiteUrl"], source["websiteUrl"]);
            assert_eq!(agy["icon"], source["icon"]);
            let mut provider: crate::Provider = serde_json::from_value(agy).unwrap();
            provider.settings_config["env"]["GEMINI_API_KEY"] = json!("fixture");
            let projected = crate::agy_config::projection(&provider).unwrap();
            assert_eq!(projected.wire_protocol(), Some("openai"));
            assert_eq!(
                projected.top["models"]["list"][0]["modelId"],
                provider.settings_config["gateway"]["defaultModel"]
            );
        }
    }
}

#[cfg(test)]
mod dialect_tests {
    use super::*;

    #[test]
    fn presets_name_the_dialect_their_pool_endpoint_gets() {
        use BuiltinProviderPresetId::*;
        let presets = [
            DeepSeek,
            Kimi,
            Qwen,
            ZhipuGlm,
            ZhipuGlmEn,
            ModelScope,
            MiniMax,
            XiaomiMimo,
            XiaomiMimoTokenPlan,
            OpenCodeGo,
            OpenRouter,
        ];
        for app in [AppType::Claude, AppType::Codex, AppType::Agy] {
            for preset in presets {
                let Some(value) = builtin_provider_preset_value(&app, preset) else {
                    continue;
                };
                let provider: crate::Provider = serde_json::from_value(value).unwrap();
                let (pool, _) = crate::pool::split(&app, &provider, None);
                for endpoint in &pool.endpoints {
                    assert_eq!(
                        endpoint.dialect,
                        preset_dialect(preset),
                        "{app:?} {preset:?} {}",
                        endpoint.base_url
                    );
                }
            }
        }
    }
}
