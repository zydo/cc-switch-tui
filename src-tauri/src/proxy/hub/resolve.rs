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
/// (`pool::split`): its dialect (chosen, or implied by the credential or the
/// host) and capabilities. A copy with no such endpoint (a subscription with
/// no URL) takes the dialect its credential implies, else the chosen one.
pub fn endpoint_of(
    app: &AppType,
    provider: &Provider,
    upstream: WireFormat,
) -> (Dialect, DialectCaps) {
    let (pool, _) = crate::pool::split(app, provider, None);
    match pool.endpoint(upstream) {
        Some(endpoint) => (endpoint.dialect, endpoint.caps()),
        None => {
            let dialect = crate::pool::credential_dialect(&pool.credential)
                .or_else(|| provider.meta.as_ref().and_then(|meta| meta.dialect))
                .unwrap_or_default();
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
    let (dialect, mut caps) = endpoint_of(&app, provider, upstream);
    let mut effort_levels = None;
    let mut prompt_cache_key = None;
    let session = session_id.map(str::trim).filter(|id| !id.is_empty());
    if upstream == WireFormat::OpenAiChat {
        // Codex history always carries the reasoning the proxy recorded, and
        // Chat upstreams that do not know the field ignore it.
        caps.replay_reasoning_content |= client == WireFormat::OpenAiResponses
            || (dialect == Dialect::Standard
                && body
                    .get("model")
                    .and_then(Value::as_str)
                    .is_some_and(crate::domain::reasoning_vendor_model));
        if let Some(config) =
            crate::proxy::providers::resolve_codex_chat_reasoning_config(provider, body)
        {
            effort_levels = config.effort_levels.clone();
            caps = caps_from_config(&config, caps);
        } else if caps.reasoning.values == EffortValues::Catalog {
            effort_levels = crate::proxy::providers::zen_catalog_effort_levels(provider, body);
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

#[cfg(test)]
mod tests {
    use super::*;

    fn config(json: serde_json::Value) -> CodexChatReasoningConfig {
        serde_json::from_value(json).expect("reasoning config")
    }

    #[test]
    fn saved_reasoning_settings_become_capabilities() {
        let caps = |json| caps_from_config(&config(json), DialectCaps::default()).reasoning;
        let deepseek = caps(serde_json::json!({
            "supportsEffort": true, "effortValueMode": "deepseek"
        }));
        assert_eq!(deepseek.thinking, ThinkingParam::ThinkingObject);
        assert_eq!(deepseek.effort, EffortParam::ReasoningEffort);
        assert_eq!(deepseek.values, EffortValues::DeepSeek);

        let qwen = caps(serde_json::json!({
            "supportsThinking": true, "thinkingParam": "enable_thinking"
        }));
        assert_eq!(qwen.thinking, ThinkingParam::EnableThinking);
        assert_eq!(qwen.effort, EffortParam::None);

        let minimax = caps(serde_json::json!({
            "supportsThinking": true, "thinkingParam": "reasoning_split",
            "effortValueMode": "low_high"
        }));
        assert_eq!(minimax.thinking, ThinkingParam::ReasoningSplit);
        assert_eq!(minimax.values, EffortValues::LowHigh);

        // An effort object is sent even without declared effort support.
        let openrouter = caps(serde_json::json!({
            "effortParam": "reasoning.effort", "effortValueMode": "openrouter"
        }));
        assert_eq!(openrouter.thinking, ThinkingParam::None);
        assert_eq!(openrouter.effort, EffortParam::ReasoningObject);
        assert_eq!(openrouter.values, EffortValues::OpenRouter);

        let zen = caps(serde_json::json!({
            "supportsEffort": true, "thinkingParam": "unknown",
            "effortParam": "unknown", "effortValueMode": "zen"
        }));
        assert_eq!(zen.thinking, ThinkingParam::None);
        assert_eq!(zen.effort, EffortParam::None);
        assert_eq!(zen.values, EffortValues::Catalog);

        assert_eq!(caps(serde_json::json!({})), Default::default());
    }
}
