//! Builds the hub [`Route`] for a request to a provider: the dialect and
//! capabilities come from the pool endpoint for the upstream format, and the
//! app's copy adds per-model reasoning settings and the prompt cache key.

use std::sync::Arc;

use serde_json::Value;

use super::Route;
use crate::app_config::AppType;
use crate::domain::{Dialect, DialectCaps, EffortParam, EffortValues, ThinkingParam, WireFormat};
use crate::provider::{CodexChatReasoningConfig, Provider};
use crate::proxy::providers::gemini_shadow::GeminiShadowStore;

const REASONING_VENDOR_HINTS: &[&str] = &["moonshot", "kimi", "deepseek", "mimo", "xiaomimimo"];

fn base_urls(provider: &Provider) -> Vec<String> {
    let settings = &provider.settings_config;
    [
        settings.pointer("/env/ANTHROPIC_BASE_URL"),
        settings.get("base_url"),
        settings.get("baseURL"),
        settings.get("apiEndpoint"),
    ]
    .into_iter()
    .flatten()
    .filter_map(Value::as_str)
    .map(str::to_ascii_lowercase)
    .collect()
}

fn is_reasoning_vendor(provider: &Provider, model: &str) -> bool {
    let hit = |value: &str| {
        let value = value.to_ascii_lowercase();
        REASONING_VENDOR_HINTS
            .iter()
            .any(|hint| value.contains(hint))
    };
    hit(model) || base_urls(provider).iter().any(|url| hit(url))
}

fn caps_from_config(config: &CodexChatReasoningConfig, mut caps: DialectCaps) -> DialectCaps {
    let supports_effort = config.supports_effort.unwrap_or(false);
    let supports_thinking = config.supports_thinking.unwrap_or(false) || supports_effort;
    caps.reasoning.thinking = if supports_thinking {
        match config
            .thinking_param
            .as_deref()
            .unwrap_or("thinking")
            .trim()
            .to_ascii_lowercase()
            .as_str()
        {
            "thinking" => ThinkingParam::ThinkingObject,
            "enable_thinking" => ThinkingParam::EnableThinking,
            "reasoning_split" => ThinkingParam::ReasoningSplit,
            _ => ThinkingParam::None,
        }
    } else {
        ThinkingParam::None
    };
    let effort_param = match config
        .effort_param
        .as_deref()
        .unwrap_or("reasoning_effort")
        .trim()
        .to_ascii_lowercase()
        .as_str()
    {
        "reasoning_effort" => EffortParam::ReasoningEffort,
        "reasoning.effort" => EffortParam::ReasoningObject,
        _ => EffortParam::None,
    };
    caps.reasoning.effort = if supports_effort || effort_param == EffortParam::ReasoningObject {
        effort_param
    } else {
        EffortParam::None
    };
    caps.reasoning.values = match config.effort_value_mode.as_deref() {
        Some("deepseek") => EffortValues::DeepSeek,
        Some("low_high") => EffortValues::LowHigh,
        Some("openrouter") => EffortValues::OpenRouter,
        Some("zen") => EffortValues::Catalog,
        _ => EffortValues::Standard,
    };
    caps
}

/// The endpoint the app copy describes for `upstream`, as the pool reads it
/// (`pool::split`): its dialect and capabilities. Until the presets name
/// dialects, that is a subscription's dialect, OpenAI's own API or Standard.
/// A copy with no such endpoint (a subscription with no URL) takes the
/// dialect its credential implies.
fn endpoint_of(app: &AppType, provider: &Provider, upstream: WireFormat) -> (Dialect, DialectCaps) {
    let (pool, _) = crate::pool::split(app, provider, None);
    match pool.endpoint(upstream) {
        Some(endpoint) => (endpoint.dialect, endpoint.caps()),
        None => {
            let dialect = crate::pool::credential_dialect(&pool.credential).unwrap_or_default();
            (dialect, dialect.caps(upstream))
        }
    }
}

/// The hub route for a converted request to `provider`.
#[allow(clippy::too_many_arguments)]
pub fn route(
    app: AppType,
    provider: &Provider,
    client: WireFormat,
    upstream: WireFormat,
    body: &Value,
    session_id: Option<&str>,
    gemini_shadow: Option<Arc<GeminiShadowStore>>,
) -> Route {
    let model = body
        .get("model")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let (dialect, mut caps) = endpoint_of(&app, provider, upstream);
    let mut effort_levels = None;
    let mut prompt_cache_key = None;
    let session = session_id.map(str::trim).filter(|id| !id.is_empty());
    if upstream == WireFormat::OpenAiChat {
        // Codex history always carries the reasoning the proxy recorded, and
        // Chat upstreams that do not know the field ignore it.
        caps.replay_reasoning_content |=
            client == WireFormat::OpenAiResponses || is_reasoning_vendor(provider, model);
        if let Some(config) =
            crate::proxy::providers::resolve_codex_chat_reasoning_config(provider, body)
        {
            effort_levels = config.effort_levels.clone();
            caps = caps_from_config(&config, caps);
        }
        prompt_cache_key = provider
            .meta
            .as_ref()
            .and_then(|meta| meta.prompt_cache_key.clone());
        if client == WireFormat::OpenAiResponses {
            let explicit = body
                .get("prompt_cache_key")
                .and_then(Value::as_str)
                .map(str::to_string);
            let mut probe = serde_json::json!({});
            if crate::proxy::providers::inject_codex_chat_prompt_cache_key(
                provider,
                &mut probe,
                explicit.as_deref(),
                session,
            ) {
                prompt_cache_key = probe
                    .get("prompt_cache_key")
                    .and_then(Value::as_str)
                    .map(str::to_string);
            } else {
                prompt_cache_key = None;
            }
        }
    }
    if upstream == WireFormat::OpenAiResponses && client == WireFormat::Anthropic {
        prompt_cache_key = provider
            .meta
            .as_ref()
            .and_then(|meta| meta.prompt_cache_key.clone())
            .or_else(|| session.map(str::to_string));
    }
    let mut route = Route::new(app, client, upstream);
    route.dialect = dialect;
    route.caps = caps;
    route.provider_id = provider.id.clone();
    route.session_id = session.map(str::to_string);
    route.max_tokens_override = match (client, upstream) {
        (WireFormat::OpenAiResponses, WireFormat::Anthropic) => provider
            .meta
            .as_ref()
            .and_then(|meta| meta.max_output_tokens)
            .filter(|value| *value > 0),
        _ => None,
    };
    route.effort_levels = effort_levels;
    route.gemini_shadow = gemini_shadow;
    route.prompt_cache_key = prompt_cache_key;
    route
}

/// The upstream format a Claude provider is converted to, when it is.
pub fn claude_upstream(api_format: &str) -> Option<WireFormat> {
    match api_format {
        "openai_chat" => Some(WireFormat::OpenAiChat),
        "openai_responses" => Some(WireFormat::OpenAiResponses),
        "gemini_native" => Some(WireFormat::Gemini),
        _ => None,
    }
}
