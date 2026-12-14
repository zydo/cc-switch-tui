//! Which providers an app reaches through the local proxy.
use super::requires_routing as provider_requires_routing;
use crate::app_config::AppType;
use crate::provider::Provider;
use crate::provider::ProviderMeta;
use serde_json::json;

#[test]
fn agy_uses_shared_routing_rules_for_anthropic_and_nonstandard_api_bases() {
    for (protocol, base, needs_proxy) in [
        ("openai", "https://api.deepseek.com", false),
        ("openai", "https://api.moonshot.ai/v1", false),
        (
            "openai",
            "https://dashscope-intl.aliyuncs.com/compatible-mode/v1",
            false,
        ),
        ("openai", "https://api.z.ai/api/coding/paas/v4", true),
        ("anthropic", "https://api.deepseek.com/anthropic", true),
        ("genai", "https://generativelanguage.googleapis.com", false),
    ] {
        let provider = Provider::with_id(
            "p".into(),
            "p".into(),
            json!({"env":{"GEMINI_API_KEY":"fixture","GOOGLE_GEMINI_BASE_URL":base},"gateway":{"wireProtocol":protocol}}),
            None,
        );
        assert_eq!(
            provider_requires_routing(&AppType::Agy, &provider),
            needs_proxy,
            "{protocol} {base}"
        );
    }
    let mut native = Provider::with_id("native".into(), "Google".into(), json!({"env":{}}), None);
    native.category = Some("official".into());
    assert!(!provider_requires_routing(&AppType::Agy, &native));
}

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

#[test]
fn card_addresses_are_recognised_by_their_path() {
    use crate::pool::{is_proxy_card_address, proxy_card_path};
    let path = proxy_card_path(&AppType::Hermes, "codex-sign-on");
    for origin in [
        "http://127.0.0.1:15721",
        "http://192.168.1.5:15721",
        "http://mybox:9000",
    ] {
        assert!(
            is_proxy_card_address(&format!("{origin}{path}")),
            "{origin}"
        );
        assert!(
            is_proxy_card_address(&format!("{origin}{path}/")),
            "{origin}"
        );
    }
    for url in [
        // A gateway of the user's own under /p/.
        "http://localhost:8080/p/team/v1",
        "http://localhost:8080/p/claude/card/v1",
        "http://localhost:8080/p/opencode/card/v1/extra",
        "https://api.example.com/v1",
        "not a url",
    ] {
        assert!(!is_proxy_card_address(url), "{url}");
    }
}
