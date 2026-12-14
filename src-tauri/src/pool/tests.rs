use serde_json::json;

use super::*;

fn stored(app: &AppType, format: WireFormat) -> AppProvider {
    let (settings, api_format) = apps::template(
        app,
        "Vendor",
        format,
        Some("sk-1"),
        Some("https://api.vendor.test/v1"),
        Some("model-1"),
    );
    let mut provider = AppProvider::with_id("vendor".into(), "Vendor".into(), settings, None);
    provider.website_url = Some("https://vendor.test".into());
    provider.notes = Some("note".into());
    provider.meta = Some(ProviderMeta {
        api_format,
        cost_multiplier: Some("1.5".into()),
        ..Default::default()
    });
    provider
}

const APPS: [AppType; 9] = [
    AppType::Claude,
    AppType::Codex,
    AppType::Gemini,
    AppType::Agy,
    AppType::GrokBuild,
    AppType::OpenCode,
    AppType::OpenClaw,
    AppType::Pi,
    AppType::Hermes,
];

/// The provider without the projection's pool fingerprints.
fn as_value(provider: &AppProvider) -> Value {
    let mut provider = provider.clone();
    if let Some(meta) = provider.meta.as_mut() {
        meta.pool_base = None;
        meta.pool_endpoints = None;
    }
    let mut value = serde_json::to_value(provider).expect("serialize");
    if value.get("meta") == Some(&serde_json::json!({})) {
        value.as_object_mut().expect("object").remove("meta");
    }
    value
}

#[test]
fn split_then_project_returns_the_app_provider() {
    for app in APPS {
        let provider = stored(&app, WireFormat::OpenAiChat);
        let (pool, binding) = split(&app, &provider, None);
        let projected = project(&app, &pool, Some(&binding));
        assert_eq!(as_value(&projected), as_value(&provider), "{app:?}");
    }
}

#[test]
fn a_key_edited_in_one_app_reaches_the_others() {
    let claude = stored(&AppType::Claude, WireFormat::Anthropic);
    let (pool, claude_binding) = split(&AppType::Claude, &claude, None);
    let codex = project(&AppType::Codex, &pool, None);
    let (pool, codex_binding) = split(&AppType::Codex, &codex, Some(&pool));

    let mut edited = project(&AppType::Claude, &pool, Some(&claude_binding));
    edited.settings_config["env"]["ANTHROPIC_AUTH_TOKEN"] = json!("sk-2");
    edited.name = "Renamed".into();
    let (pool, _) = split(&AppType::Claude, &edited, Some(&pool));

    let codex = project(&AppType::Codex, &pool, Some(&codex_binding));
    assert_eq!(codex.settings_config["auth"]["OPENAI_API_KEY"], "sk-2");
    assert_eq!(codex.name, "Renamed");
    // The Anthropic endpoint is kept; Codex reaches it through the proxy.
    assert_eq!(
        codex
            .meta
            .as_ref()
            .and_then(|meta| meta.api_format.as_deref()),
        Some("anthropic")
    );
}

#[test]
fn an_untouched_copy_does_not_undo_another_apps_edit() {
    let claude = stored(&AppType::Claude, WireFormat::Anthropic);
    let (pool, claude_binding) = split(&AppType::Claude, &claude, None);
    // Codex holds its copy from before the edit.
    let stale_codex = project(&AppType::Codex, &pool, None);
    let claude_copy = project(&AppType::Claude, &pool, Some(&claude_binding));

    let mut edited = claude_copy.clone();
    edited.settings_config["env"]["ANTHROPIC_AUTH_TOKEN"] = json!("sk-2");
    let pool = merge(&AppType::Claude, &edited, Some(&pool));

    let pool = merge(&AppType::Codex, &stale_codex, Some(&pool));
    assert_eq!(
        pool.credential,
        Credential::ApiKey {
            key: "sk-2".into(),
            header: Default::default()
        }
    );

    // The same copy edited again still reaches the pool.
    edited.settings_config["env"]["ANTHROPIC_AUTH_TOKEN"] = json!("sk-3");
    let pool = merge(&AppType::Claude, &edited, Some(&pool));
    assert_eq!(
        pool.credential,
        Credential::ApiKey {
            key: "sk-3".into(),
            header: Default::default()
        }
    );
}

#[test]
fn each_format_keeps_its_own_endpoint() {
    let claude = stored(&AppType::Claude, WireFormat::Anthropic);
    let (pool, _) = split(&AppType::Claude, &claude, None);
    let mut chat = stored(&AppType::OpenCode, WireFormat::OpenAiChat);
    chat.settings_config["options"]["baseURL"] = json!("https://api.vendor.test/chat");
    let (pool, _) = split(&AppType::OpenCode, &chat, Some(&pool));
    assert_eq!(pool.endpoints.len(), 2);
    assert_eq!(
        pool.endpoint(WireFormat::Anthropic)
            .map(|e| e.base_url.as_str()),
        Some("https://api.vendor.test/v1")
    );
    assert_eq!(
        pool.endpoint(WireFormat::OpenAiChat)
            .map(|e| e.base_url.as_str()),
        Some("https://api.vendor.test/chat")
    );
    // Codex prefers the Chat endpoint (direct is impossible, Chat is closer
    // to Responses than Anthropic).
    let codex = project(&AppType::Codex, &pool, None);
    assert_eq!(
        crate::codex_config::extract_codex_base_url(
            codex.settings_config["config"].as_str().unwrap()
        )
        .as_deref(),
        Some("https://api.vendor.test/chat")
    );
}

#[test]
fn app_logins_stay_with_their_app() {
    let mut official = AppProvider::with_id(
        "claude-official".into(),
        "Claude Official".into(),
        json!({"env": {}}),
        None,
    );
    official.category = Some("official".into());
    let (pool, binding) = split(&AppType::Claude, &official, None);
    assert_eq!(
        pool.credential,
        Credential::AppLogin {
            app: AppType::Claude
        }
    );
    assert!(visible_in(&AppType::Claude, &pool));
    assert!(!visible_in(&AppType::Codex, &pool));
    let projected = project(&AppType::Claude, &pool, Some(&binding));
    assert_eq!(as_value(&projected), as_value(&official));
}

#[test]
fn subscriptions_keep_their_kind_and_account() {
    let mut provider =
        AppProvider::with_id("chatgpt".into(), "ChatGPT".into(), json!({"env": {}}), None);
    provider.meta = Some(ProviderMeta {
        provider_type: Some("codex_oauth".into()),
        auth_binding: Some(AuthBinding {
            source: crate::provider::AuthBindingSource::ManagedAccount,
            auth_provider: Some("codex_oauth".into()),
            account_id: Some("acct-1".into()),
        }),
        ..Default::default()
    });
    let (pool, _) = split(&AppType::Claude, &provider, None);
    assert_eq!(
        pool.credential,
        Credential::OAuth {
            kind: OAuthKind::ChatGpt,
            account_id: Some("acct-1".into())
        }
    );
    assert_eq!(
        pool.quota,
        QuotaSource::Subscription {
            kind: OAuthKind::ChatGpt
        }
    );
    // Not usable outside the proxied apps.
    assert!(!visible_in(&AppType::OpenCode, &pool));
}

#[test]
fn a_copy_carries_every_endpoint_and_saving_it_edits_them() {
    let claude = stored(&AppType::Claude, WireFormat::Anthropic);
    let (pool, _) = split(&AppType::Claude, &claude, None);
    let mut chat = stored(&AppType::OpenCode, WireFormat::OpenAiChat);
    chat.settings_config["options"]["baseURL"] = json!("https://api.vendor.test/chat");
    let (pool, _) = split(&AppType::OpenCode, &chat, Some(&pool));

    // Codex's copy lists both endpoints though it uses one.
    let mut codex = project(&AppType::Codex, &pool, None);
    let listed = codex
        .meta
        .as_ref()
        .and_then(|meta| meta.pool_endpoints.clone())
        .expect("endpoints");
    assert_eq!(listed.len(), 2);

    // Its form adds a Responses endpoint and changes the Anthropic one.
    let mut edited = listed.clone();
    edited
        .iter_mut()
        .find(|e| e.format == WireFormat::Anthropic)
        .unwrap()
        .base_url = "https://api.vendor.test/anthropic".into();
    edited.push(domain::Endpoint::new(
        WireFormat::OpenAiResponses,
        domain::Dialect::Standard,
        "https://api.vendor.test/responses",
    ));
    codex.meta.as_mut().unwrap().pool_endpoints = Some(edited);
    let saved = merge(&AppType::Codex, &codex, Some(&pool));
    assert_eq!(saved.endpoints.len(), 3);
    assert_eq!(
        saved
            .endpoint(WireFormat::Anthropic)
            .map(|e| e.base_url.as_str()),
        Some("https://api.vendor.test/anthropic")
    );

    // The list is never stored in the app's binding.
    let (_, binding) = split(&AppType::Codex, &codex, Some(&pool));
    assert!(binding.settings["meta"].get("poolEndpoints").is_none());
}
