//! Shared CLI/TUI routing requirements. These describe provider capabilities,
//! independently of whether the selected app's route is currently running.

use crate::{app_config::AppType, provider::Provider};

pub(crate) fn provider_requires_routing(app: &AppType, provider: &Provider) -> bool {
    provider_routing_requirement(app, provider).is_some()
}

pub(crate) fn provider_routing_requirement(
    app: &AppType,
    provider: &Provider,
) -> Option<&'static str> {
    use crate::proxy::providers::{
        claude_api_format_needs_transform, codex_provider_uses_anthropic,
        codex_provider_uses_chat_completions, get_claude_api_format,
    };

    let format = match app {
        AppType::Claude => {
            // Managed cross-app subscriptions require routing even when their
            // template carries an official category or editable format metadata.
            if provider.is_codex_oauth() || provider.is_xai_oauth() {
                return Some("openai_responses");
            }
            if provider
                .category
                .as_deref()
                .is_some_and(|value| value.eq_ignore_ascii_case("official"))
            {
                return None;
            }
            let format = get_claude_api_format(provider);
            claude_api_format_needs_transform(format).then_some(format)
        }
        AppType::Codex => {
            if provider.is_xai_oauth() {
                return Some("xai_oauth");
            }
            // Native OpenAI login, including a managed account binding, does
            // not require request translation through the local proxy.
            if provider.is_codex_official() {
                return None;
            }
            if codex_provider_uses_anthropic(provider) {
                Some("anthropic")
            } else if codex_provider_uses_chat_completions(provider) {
                Some("openai_chat")
            } else {
                None
            }
        }
        _ => return None,
    };
    format.or_else(|| {
        (!provider.is_codex_oauth()
            && provider
                .meta
                .as_ref()
                .and_then(|meta| meta.is_full_url)
                .unwrap_or(false))
        .then_some("full_url")
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::provider::ProviderMeta;
    use serde_json::json;

    #[test]
    fn routing_requirement_matrix_covers_managed_and_protocol_providers() {
        let plain = Provider::with_id("p".into(), "Provider".into(), json!({}), None);
        for app in [AppType::Claude, AppType::Codex, AppType::GrokBuild] {
            assert!(!provider_requires_routing(&app, &plain));
        }
        for (app, typ, expected) in [
            (AppType::Claude, "codex_oauth", true),
            (AppType::Claude, "xai_oauth", true),
            (AppType::Codex, "xai_oauth", true),
            (AppType::GrokBuild, "xai_oauth", false),
        ] {
            let mut provider = plain.clone();
            provider.meta = Some(ProviderMeta {
                provider_type: Some(typ.into()),
                ..Default::default()
            });
            provider.category = Some("official".into());
            assert_eq!(
                provider_requires_routing(&app, &provider),
                expected,
                "{app:?} {typ}"
            );
        }
        for (app, format, expected) in [
            (AppType::Claude, "anthropic", false),
            (AppType::Claude, "openai_chat", true),
            (AppType::Claude, "openai_responses", true),
            (AppType::Claude, "gemini_native", true),
            (AppType::Codex, "openai_responses", false),
            (AppType::Codex, "openai_chat", true),
            (AppType::Codex, "anthropic", true),
            (AppType::GrokBuild, "openai_chat", false),
        ] {
            let mut provider = plain.clone();
            provider.meta = Some(ProviderMeta {
                api_format: Some(format.into()),
                ..Default::default()
            });
            assert_eq!(
                provider_requires_routing(&app, &provider),
                expected,
                "{app:?} {format}"
            );
        }
        let mut native = plain.clone();
        native.category = Some("official".into());
        native.meta = Some(ProviderMeta {
            codex_official: Some(true),
            provider_type: Some("codex_oauth".into()),
            ..Default::default()
        });
        assert!(!provider_requires_routing(&AppType::Codex, &native));
        let mut full_url = plain;
        full_url.meta = Some(ProviderMeta {
            is_full_url: Some(true),
            ..Default::default()
        });
        assert!(provider_requires_routing(&AppType::Claude, &full_url));
        assert!(provider_requires_routing(&AppType::Codex, &full_url));
        full_url.category = Some("official".into());
        assert!(!provider_requires_routing(&AppType::Claude, &full_url));
        assert!(!provider_requires_routing(&AppType::Codex, &full_url));
    }
}
