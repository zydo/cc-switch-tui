//! A provider shared by two apps through the pool: binding, and an edit in
//! one app reaching the other app's live config.

use serde_json::json;

use cc_switch_lib::domain::{Dialect, WireFormat};
use cc_switch_lib::{
    get_claude_settings_path, get_codex_auth_path, read_json_file, AppType, MultiAppConfig,
    Provider, ProviderService,
};

#[path = "support.rs"]
mod support;
use support::{ensure_test_home, lock_test_mutex, reset_test_fs, state_from_config};

fn claude_provider(key: &str) -> Provider {
    Provider::with_id(
        "relay".to_string(),
        "Relay".to_string(),
        json!({"env": {
            "ANTHROPIC_AUTH_TOKEN": key,
            "ANTHROPIC_BASE_URL": "https://relay.example.com"
        }}),
        None,
    )
}

#[test]
fn an_edit_in_one_app_reaches_every_app_that_uses_the_provider() {
    let _guard = lock_test_mutex();
    reset_test_fs();
    let _home = ensure_test_home();
    std::fs::create_dir_all(get_claude_settings_path().parent().unwrap()).unwrap();
    std::fs::create_dir_all(get_codex_auth_path().parent().unwrap()).unwrap();

    let state = state_from_config(MultiAppConfig::default());
    ProviderService::add(&state, AppType::Claude, claude_provider("sk-old-key-0001")).unwrap();
    ProviderService::switch(&state, AppType::Claude, "relay").unwrap();

    // Added in Claude, it is listed in Codex too.
    let unbound = ProviderService::unbound(&state, AppType::Codex).unwrap();
    assert!(unbound.is_empty(), "{unbound:?}");
    let codex = ProviderService::list(&state, AppType::Codex).unwrap()["relay"].clone();
    assert_eq!(codex.id, "relay");
    assert_eq!(
        codex.settings_config["auth"]["OPENAI_API_KEY"],
        "sk-old-key-0001"
    );

    // Edited in Codex, the key reaches Claude's live config, where the
    // provider is current.
    let mut edited = ProviderService::list(&state, AppType::Codex).unwrap()["relay"].clone();
    edited.settings_config["auth"]["OPENAI_API_KEY"] = json!("sk-new-key-0002");
    ProviderService::update(&state, AppType::Codex, edited).unwrap();

    let claude: serde_json::Value = read_json_file(&get_claude_settings_path()).unwrap();
    assert_eq!(claude["env"]["ANTHROPIC_AUTH_TOKEN"], "sk-new-key-0002");
    // The in-memory copy follows too, so a later whole-config save keeps it.
    let copy = &ProviderService::list(&state, AppType::Claude).unwrap()["relay"];
    assert_eq!(
        copy.settings_config["env"]["ANTHROPIC_AUTH_TOKEN"],
        "sk-new-key-0002"
    );
    state.save().unwrap();
    let claude: serde_json::Value = read_json_file(&get_claude_settings_path()).unwrap();
    assert_eq!(claude["env"]["ANTHROPIC_AUTH_TOKEN"], "sk-new-key-0002");

    let pool = ProviderService::pool(&state).unwrap();
    assert_eq!(pool.len(), 1);
    // Every app that can use it has a copy; all carry the new key.
    assert!(pool[0].apps.len() > 2, "{:?}", pool[0].apps);
    for used in &pool[0].apps {
        let app: AppType = used.app_type.parse().unwrap();
        if app.is_additive_mode() {
            continue; // Listed from their live configs, checked elsewhere.
        }
        let copy = &ProviderService::list(&state, app.clone()).unwrap()[&used.provider_id];
        assert!(
            !copy.settings_config.to_string().contains("sk-old-key-0001"),
            "{app:?}: {}",
            copy.settings_config
        );
    }
    assert_eq!(pool[0].provider.credential.describe(), "API key …0002");
}

#[test]
fn a_chosen_dialect_is_kept_and_auto_follows_the_host() {
    let _guard = lock_test_mutex();
    reset_test_fs();
    let _home = ensure_test_home();

    let state = state_from_config(MultiAppConfig::default());
    ProviderService::add(&state, AppType::Claude, claude_provider("sk-key")).unwrap();

    let provider =
        ProviderService::set_dialect(&state, AppType::Claude, "relay", Some(Dialect::Kimi))
            .unwrap();
    assert_eq!(provider.meta.unwrap().dialect, Some(Dialect::Kimi));
    let pool = ProviderService::pool(&state).unwrap();
    assert_eq!(pool[0].provider.endpoints[0].dialect, Dialect::Kimi);

    ProviderService::set_dialect(&state, AppType::Claude, "relay", None).unwrap();
    let pool = ProviderService::pool(&state).unwrap();
    assert_eq!(pool[0].provider.endpoints[0].dialect, Dialect::Standard);
}

#[test]
fn three_apps_keep_an_edit_made_in_any_of_them() {
    let _guard = lock_test_mutex();
    reset_test_fs();
    let _home = ensure_test_home();
    std::fs::create_dir_all(get_claude_settings_path().parent().unwrap()).unwrap();

    let state = state_from_config(MultiAppConfig::default());
    ProviderService::add(&state, AppType::Claude, claude_provider("sk-old-key-0001")).unwrap();
    // Codex and Grok Build get it without binding.

    let mut edited = ProviderService::list(&state, AppType::Codex).unwrap()["relay"].clone();
    edited.settings_config["auth"]["OPENAI_API_KEY"] = json!("sk-new-key-0002");
    ProviderService::update(&state, AppType::Codex, edited).unwrap();
    // Any later whole-config save keeps it.
    state.save().unwrap();

    let pool = ProviderService::pool(&state).unwrap();
    assert_eq!(pool[0].provider.credential.describe(), "API key …0002");
    for app in [AppType::Claude, AppType::Codex, AppType::GrokBuild] {
        let copy = &ProviderService::list(&state, app.clone()).unwrap()["relay"];
        assert!(
            copy.settings_config.to_string().contains("sk-new-key-0002"),
            "{app:?}: {}",
            copy.settings_config
        );
    }
}

#[test]
fn a_dialect_chosen_on_its_own_host_survives_a_url_change() {
    let _guard = lock_test_mutex();
    reset_test_fs();
    let _home = ensure_test_home();

    let state = state_from_config(MultiAppConfig::default());
    let mut provider = claude_provider("sk-key");
    provider.settings_config["env"]["ANTHROPIC_BASE_URL"] =
        json!("https://api.deepseek.com/anthropic");
    // Old spelling: parsed leniently.
    provider.meta = serde_json::from_value(json!({"dialect": "deepseek"})).unwrap();
    ProviderService::add(&state, AppType::Claude, provider).unwrap();

    let mut moved = ProviderService::list(&state, AppType::Claude).unwrap()["relay"].clone();
    assert_eq!(
        moved.meta.as_ref().unwrap().dialect,
        Some(Dialect::DeepSeek)
    );
    moved.settings_config["env"]["ANTHROPIC_BASE_URL"] = json!("https://relay.example.com");
    ProviderService::update(&state, AppType::Claude, moved).unwrap();
    let pool = ProviderService::pool(&state).unwrap();
    assert_eq!(pool[0].provider.endpoints[0].dialect, Dialect::DeepSeek);

    // An unknown name reads as none instead of failing the provider.
    let meta: cc_switch_lib::ProviderMeta =
        serde_json::from_value(json!({"dialect": "no-such-dialect"})).unwrap();
    assert_eq!(meta.dialect, None);
}

#[test]
fn pool_commands_list_bind_and_choose_dialects() {
    use cc_switch_lib::cli::commands::provider::{execute, ProviderCommand};
    use cc_switch_lib::cli::commands::provider_pool::ProviderPoolCommand;

    let _guard = lock_test_mutex();
    reset_test_fs();
    let _home = ensure_test_home();
    std::fs::create_dir_all(get_claude_settings_path().parent().unwrap()).unwrap();
    std::fs::create_dir_all(get_codex_auth_path().parent().unwrap()).unwrap();

    let state = state_from_config(MultiAppConfig::default());
    ProviderService::add(&state, AppType::Claude, claude_provider("sk-key-0001")).unwrap();
    drop(state);

    let run = |cmd: ProviderCommand, app: AppType| execute(cmd, Some(app));
    run(
        ProviderCommand::Pool(ProviderPoolCommand::List),
        AppType::Claude,
    )
    .unwrap();
    run(
        ProviderCommand::Pool(ProviderPoolCommand::Unbound),
        AppType::Codex,
    )
    .unwrap();
    // Removed from Codex, it can be bound again.
    let state = cc_switch_lib::AppState::try_new().unwrap();
    ProviderService::delete(&state, AppType::Codex, "relay").unwrap();
    assert!(ProviderService::unbound(&state, AppType::Codex)
        .unwrap()
        .contains_key("relay"));
    drop(state);
    run(
        ProviderCommand::Pool(ProviderPoolCommand::Bind {
            pool_id: "relay".to_string(),
            switch: false,
        }),
        AppType::Codex,
    )
    .unwrap();
    // Bound now: binding again is refused, and nothing is left unbound.
    assert!(run(
        ProviderCommand::Pool(ProviderPoolCommand::Bind {
            pool_id: "relay".to_string(),
            switch: false,
        }),
        AppType::Codex,
    )
    .is_err());
    run(
        ProviderCommand::Pool(ProviderPoolCommand::Unbound),
        AppType::Codex,
    )
    .unwrap();
    run(
        ProviderCommand::Pool(ProviderPoolCommand::List),
        AppType::Claude,
    )
    .unwrap();

    let dialect = |value: Option<&str>| {
        run(
            ProviderCommand::Dialect {
                id: "relay".to_string(),
                dialect: value.map(str::to_string),
            },
            AppType::Claude,
        )
    };
    dialect(None).unwrap();
    dialect(Some("kimi")).unwrap();
    assert!(dialect(Some("no-such-dialect")).is_err());
    let state = cc_switch_lib::AppState::try_new().unwrap();
    let pool = ProviderService::pool(&state).unwrap();
    assert_eq!(pool[0].provider.endpoints[0].dialect, Dialect::Kimi);
    drop(state);
    dialect(Some("auto")).unwrap();
    let state = cc_switch_lib::AppState::try_new().unwrap();
    let pool = ProviderService::pool(&state).unwrap();
    assert_eq!(pool[0].provider.endpoints[0].dialect, Dialect::Standard);
}

#[test]
fn a_provider_added_in_one_app_is_listed_in_every_app_that_can_use_it() {
    let _guard = lock_test_mutex();
    reset_test_fs();
    let _home = ensure_test_home();
    std::fs::create_dir_all(get_claude_settings_path().parent().unwrap()).unwrap();

    let state = state_from_config(MultiAppConfig::default());
    ProviderService::add(&state, AppType::Claude, claude_provider("sk-key-0001")).unwrap();
    let pool = ProviderService::pool(&state).unwrap();
    let mut apps: Vec<_> = pool[0]
        .apps
        .iter()
        .map(|used| used.app_type.clone())
        .collect();
    apps.sort();
    // Direct where the app speaks Anthropic, routed where the proxy serves it.
    for app in ["agy", "claude", "codex", "grokbuild", "pi"] {
        assert!(apps.iter().any(|used| used == app), "{app}: {apps:?}");
    }
    // Pi lists what its models.json holds, so the shared copy is written there.
    assert!(ProviderService::list(&state, AppType::Pi)
        .unwrap()
        .contains_key("relay"));
    // A removed copy is not brought back at start-up.
    ProviderService::reconcile_sign_on_cards(&state).unwrap();
    ProviderService::delete(&state, AppType::Codex, "relay").unwrap();
    ProviderService::reconcile_sign_on_cards(&state).unwrap();
    assert!(!ProviderService::list(&state, AppType::Codex)
        .unwrap()
        .contains_key("relay"));
}

fn glm_with_key(app: &AppType, key: &str) -> Provider {
    use cc_switch_lib::cli::commands::provider_input::{
        build_provider_from_add_template, ProviderAddTemplate,
    };
    let mut provider =
        build_provider_from_add_template(app, ProviderAddTemplate::Glm, &[]).unwrap();
    match app {
        AppType::Claude => {
            provider.settings_config["env"]["ANTHROPIC_AUTH_TOKEN"] = json!(key);
        }
        AppType::Codex => {
            provider.settings_config["auth"]["OPENAI_API_KEY"] = json!(key);
        }
        _ => unreachable!(),
    }
    provider
}

#[test]
fn a_vendor_preset_serves_every_app_from_its_own_endpoint() {
    let _guard = lock_test_mutex();
    reset_test_fs();
    let _home = ensure_test_home();
    std::fs::create_dir_all(get_claude_settings_path().parent().unwrap()).unwrap();
    std::fs::create_dir_all(get_codex_auth_path().parent().unwrap()).unwrap();

    let state = state_from_config(MultiAppConfig::default());
    let claude = glm_with_key(&AppType::Claude, "sk-glm-key-0001");
    let id = claude.id.clone();
    ProviderService::add(&state, AppType::Claude, claude).unwrap();

    // One pool provider with all three vendor endpoints.
    let pool = ProviderService::pool(&state).unwrap();
    assert_eq!(pool.len(), 1);
    let formats: Vec<_> = pool[0]
        .provider
        .endpoints
        .iter()
        .map(|e| e.format)
        .collect();
    assert!(formats.contains(&WireFormat::Anthropic), "{formats:?}");
    assert!(formats.contains(&WireFormat::OpenAiChat), "{formats:?}");

    assert!(
        formats.contains(&WireFormat::OpenAiResponses),
        "{formats:?}"
    );

    // Codex uses Responses while Chat stays available for other clients.
    let codex = ProviderService::list(&state, AppType::Codex).unwrap()[&id].clone();
    let config = codex.settings_config["config"].as_str().unwrap();
    assert!(
        config.contains("https://open.bigmodel.cn/api/v1"),
        "{config}"
    );
    assert!(!config.contains("/api/anthropic"), "{config}");
    assert_eq!(
        codex.settings_config["auth"]["OPENAI_API_KEY"],
        "sk-glm-key-0001"
    );

    // Another key is another account.
    let mut second = glm_with_key(&AppType::Codex, "sk-glm-key-0002");
    second.id = format!("{id}-2");
    ProviderService::add(&state, AppType::Codex, second).unwrap();
    let pool = ProviderService::pool(&state).unwrap();
    assert_eq!(pool.len(), 2);
    let names: Vec<_> = pool
        .iter()
        .map(|entry| entry.provider.name.clone())
        .collect();
    assert!(names.iter().any(|name| name.ends_with(" (2)")), "{names:?}");
    // Both accounts are listed in Claude too, for switching or failover.
    assert_eq!(
        ProviderService::list(&state, AppType::Claude)
            .unwrap()
            .values()
            .filter(|provider| provider.name.starts_with("Zhipu GLM"))
            .count(),
        2
    );
}

#[test]
fn another_endpoint_turns_a_routed_app_direct() {
    let _guard = lock_test_mutex();
    reset_test_fs();
    let _home = ensure_test_home();
    std::fs::create_dir_all(get_claude_settings_path().parent().unwrap()).unwrap();
    std::fs::create_dir_all(get_codex_auth_path().parent().unwrap()).unwrap();

    let state = state_from_config(MultiAppConfig::default());
    ProviderService::add(&state, AppType::Claude, claude_provider("sk-key-0001")).unwrap();
    let codex = ProviderService::list(&state, AppType::Codex).unwrap()["relay"].clone();
    let config = codex.settings_config["config"]
        .as_str()
        .unwrap_or_default()
        .to_string();
    assert!(!config.contains("relay.example.com/v1"), "{config}");

    let mut routed = codex.clone();
    let mut doc = routed.settings_config["config"]
        .as_str()
        .unwrap()
        .parse::<toml_edit::DocumentMut>()
        .unwrap();
    doc["model"] = toml_edit::value("my-relay-model");
    routed.settings_config["config"] = json!(doc.to_string());
    ProviderService::update(&state, AppType::Codex, routed).unwrap();

    ProviderService::add_endpoint(
        &state,
        AppType::Claude,
        "relay",
        WireFormat::OpenAiResponses,
        "https://relay.example.com/v1",
    )
    .unwrap();
    let codex = ProviderService::list(&state, AppType::Codex).unwrap()["relay"].clone();
    let config = codex.settings_config["config"].as_str().unwrap();
    assert!(config.contains("https://relay.example.com/v1"), "{config}");
    assert_eq!(
        codex.settings_config["auth"]["OPENAI_API_KEY"],
        "sk-key-0001"
    );
    // The routed copy's model choice survives the switch to direct.
    assert!(config.contains("my-relay-model"), "{config}");
    // A second endpoint of the same format is refused.
    assert!(ProviderService::add_endpoint(
        &state,
        AppType::Claude,
        "relay",
        WireFormat::OpenAiResponses,
        "https://other.example.com/v1",
    )
    .is_err());
}

#[test]
fn the_same_key_added_again_in_another_app_is_the_same_provider_under_the_new_id() {
    let _guard = lock_test_mutex();
    reset_test_fs();
    let _home = ensure_test_home();
    std::fs::create_dir_all(get_claude_settings_path().parent().unwrap()).unwrap();
    std::fs::create_dir_all(get_codex_auth_path().parent().unwrap()).unwrap();

    let state = state_from_config(MultiAppConfig::default());
    let claude = glm_with_key(&AppType::Claude, "sk-glm-key-0003");
    let id = claude.id.clone();
    ProviderService::add(&state, AppType::Claude, claude).unwrap();
    ProviderService::delete(&state, AppType::Codex, &id).unwrap();

    let mut codex = glm_with_key(&AppType::Codex, "sk-glm-key-0003");
    codex.id = "glm-for-codex".to_string();
    ProviderService::add(&state, AppType::Codex, codex).unwrap();
    assert_eq!(ProviderService::pool(&state).unwrap().len(), 1);
    // Callers switch to the id they asked for.
    ProviderService::switch(&state, AppType::Codex, "glm-for-codex").unwrap();
}

#[test]
fn a_preset_pointed_at_a_reseller_does_not_bring_the_vendor_endpoints() {
    let _guard = lock_test_mutex();
    reset_test_fs();
    let _home = ensure_test_home();
    std::fs::create_dir_all(get_claude_settings_path().parent().unwrap()).unwrap();
    std::fs::create_dir_all(get_codex_auth_path().parent().unwrap()).unwrap();

    let state = state_from_config(MultiAppConfig::default());
    let mut claude = glm_with_key(&AppType::Claude, "sk-reseller-0001");
    claude.settings_config["env"]["ANTHROPIC_BASE_URL"] = json!("https://reseller.example.com");
    ProviderService::add(&state, AppType::Claude, claude).unwrap();
    let pool = ProviderService::pool(&state).unwrap();
    let urls: Vec<_> = pool[0]
        .provider
        .endpoints
        .iter()
        .map(|e| e.base_url.clone())
        .collect();
    assert_eq!(urls, vec!["https://reseller.example.com".to_string()]);
}

fn subscription(
    app: &AppType,
    template: cc_switch_lib::cli::commands::provider_input::ProviderAddTemplate,
) -> Provider {
    cc_switch_lib::cli::commands::provider_input::build_provider_from_add_template(
        app,
        template,
        &[],
    )
    .unwrap()
}

#[test]
fn a_subscription_is_one_card_per_app_and_never_in_its_own_app() {
    use cc_switch_lib::cli::commands::provider_input::ProviderAddTemplate;
    use cc_switch_lib::domain::OAuthKind;
    let _guard = lock_test_mutex();
    reset_test_fs();
    let _home = ensure_test_home();
    std::fs::create_dir_all(get_claude_settings_path().parent().unwrap()).unwrap();
    std::fs::create_dir_all(get_codex_auth_path().parent().unwrap()).unwrap();

    let state = state_from_config(MultiAppConfig::default());
    // Added by hand in Codex, then signed in: one pool provider, a card in
    // each app that can use it, none in Grok (which has Grok Official).
    ProviderService::add(
        &state,
        AppType::Codex,
        subscription(&AppType::Codex, ProviderAddTemplate::XaiOauth),
    )
    .unwrap();
    ProviderService::add_subscription_cards(&state, OAuthKind::Xai).unwrap();
    let xai: Vec<_> = ProviderService::pool(&state)
        .unwrap()
        .into_iter()
        .filter(|entry| {
            matches!(
                entry.provider.credential,
                cc_switch_lib::domain::Credential::OAuth {
                    kind: OAuthKind::Xai,
                    ..
                }
            )
        })
        .collect();
    assert_eq!(xai.len(), 1);
    let mut apps: Vec<_> = xai[0]
        .apps
        .iter()
        .map(|used| used.app_type.clone())
        .collect();
    apps.sort();
    // Every app that may use it, Grok aside (it signs in to xAI itself).
    assert_eq!(
        apps,
        vec!["agy", "claude", "codex", "hermes", "openclaw", "opencode", "pi"]
    );

    // Adding the card again in another app is the same subscription.
    ProviderService::delete(
        &state,
        AppType::Claude,
        &xai[0]
            .apps
            .iter()
            .find(|u| u.app_type == "claude")
            .unwrap()
            .provider_id,
    )
    .unwrap();
    ProviderService::add(
        &state,
        AppType::Claude,
        subscription(&AppType::Claude, ProviderAddTemplate::XaiOauth),
    )
    .unwrap();
    let names: Vec<_> = ProviderService::list(&state, AppType::Claude)
        .unwrap()
        .values()
        .map(|provider| provider.name.clone())
        .collect();
    assert!(names.iter().all(|name| !name.contains("(2)")), "{names:?}");
    assert_eq!(
        ProviderService::pool(&state)
            .unwrap()
            .iter()
            .filter(|entry| matches!(
                entry.provider.credential,
                cc_switch_lib::domain::Credential::OAuth {
                    kind: OAuthKind::Xai,
                    ..
                }
            ))
            .count(),
        1
    );
}

#[test]
fn an_app_has_one_official_card() {
    use cc_switch_lib::cli::commands::provider_input::ProviderAddTemplate;
    let _guard = lock_test_mutex();
    reset_test_fs();
    let _home = ensure_test_home();
    std::fs::create_dir_all(get_claude_settings_path().parent().unwrap()).unwrap();

    let state = state_from_config(MultiAppConfig::default());
    ProviderService::add(
        &state,
        AppType::Claude,
        subscription(&AppType::Claude, ProviderAddTemplate::ClaudeOfficial),
    )
    .unwrap();
    assert!(ProviderService::add(
        &state,
        AppType::Claude,
        subscription(&AppType::Claude, ProviderAddTemplate::ClaudeOfficial)
    )
    .is_err());
}

/// A provider found in an app's own config, not made from a preset, is still
/// the vendor's when it uses the vendor's address: it gains the vendor's
/// other endpoints and models, and every app's copy is that app's version
/// of the vendor preset (Claude Code's model mapping on the Anthropic
/// endpoint; a DeepSeek model in Grok Build, not Grok's own).
#[test]
fn a_provider_at_a_vendors_address_is_that_vendors() {
    let _guard = lock_test_mutex();
    reset_test_fs();
    let _home = ensure_test_home();
    std::fs::create_dir_all(get_claude_settings_path().parent().unwrap()).unwrap();
    let state = state_from_config(MultiAppConfig::default());
    let hermes = Provider::with_id(
        "deepseek".to_string(),
        "DeepSeek".to_string(),
        json!({
            "name": "deepseek",
            "base_url": "https://api.deepseek.com",
            "api_key": "sk-deepseek-0001",
            "api_mode": "chat_completions"
        }),
        None,
    );
    ProviderService::add(&state, AppType::Hermes, hermes).unwrap();

    let pool = ProviderService::pool(&state).unwrap();
    assert_eq!(pool.len(), 1);
    let urls: Vec<_> = pool[0]
        .provider
        .endpoints
        .iter()
        .map(|endpoint| (endpoint.format, endpoint.base_url.clone()))
        .collect();
    assert!(
        urls.contains(&(
            WireFormat::Anthropic,
            "https://api.deepseek.com/anthropic".to_string()
        )),
        "{urls:?}"
    );
    assert!(!pool[0].provider.models.is_empty());

    let claude = ProviderService::list(&state, AppType::Claude).unwrap()["deepseek"].clone();
    let env = &claude.settings_config["env"];
    assert_eq!(
        env["ANTHROPIC_BASE_URL"],
        "https://api.deepseek.com/anthropic"
    );
    let model = env["ANTHROPIC_MODEL"].as_str().unwrap_or_default();
    assert!(model.starts_with("deepseek"), "{env}");
    assert!(env["ANTHROPIC_DEFAULT_SONNET_MODEL"]
        .as_str()
        .is_some_and(|model| model.starts_with("deepseek")));

    let grok = ProviderService::list(&state, AppType::GrokBuild).unwrap()["deepseek"].clone();
    let config = grok.settings_config["config"].as_str().unwrap_or_default();
    assert!(!config.contains("grok-4"), "{config}");
    assert!(config.contains("deepseek"), "{config}");
}

/// Grok's live config and Hermes' both name the same DeepSeek key: found at
/// start-up, they are one provider, not one card per app that had it.
#[test]
fn the_same_provider_found_in_two_apps_configs_is_one_provider() {
    let _guard = lock_test_mutex();
    reset_test_fs();
    let _home = ensure_test_home();
    let grok = cc_switch_lib::get_grok_config_path();
    std::fs::create_dir_all(grok.parent().unwrap()).unwrap();
    std::fs::write(
        &grok,
        "[model.\"deepseek-flash\"]\nmodel = \"deepseek-flash\"\nbase_url = \"https://api.deepseek.com\"\nname = \"deepseek\"\napi_backend = \"chat_completions\"\napi_key = \"sk-deepseek-0002\"\ncontext_window = 1000000\n\n[models]\ndefault = \"deepseek-flash\"\n",
    )
    .unwrap();
    let hermes = cc_switch_lib::hermes_config::get_hermes_config_path();
    std::fs::create_dir_all(hermes.parent().unwrap()).unwrap();
    std::fs::write(
        &hermes,
        "custom_providers:\n- name: deepseek\n  base_url: https://api.deepseek.com\n  api_key: sk-deepseek-0002\n  api_mode: chat_completions\nmodel:\n  provider: deepseek\n",
    )
    .unwrap();

    let state = state_from_config(MultiAppConfig::default());
    assert!(ProviderService::import_default_config(&state, AppType::GrokBuild).unwrap());
    ProviderService::import_hermes_providers_from_live(&state).unwrap();

    let deepseek: Vec<_> = ProviderService::pool(&state)
        .unwrap()
        .into_iter()
        .filter(|entry| {
            entry
                .provider
                .endpoints
                .iter()
                .any(|endpoint| endpoint.base_url.contains("deepseek"))
        })
        .collect();
    assert_eq!(
        deepseek.len(),
        1,
        "{:?}",
        deepseek.iter().map(|e| &e.provider.id).collect::<Vec<_>>()
    );
    let hermes_cards = ProviderService::list(&state, AppType::Hermes).unwrap();
    assert_eq!(
        hermes_cards
            .values()
            .filter(|p| p.name == "DeepSeek")
            .count(),
        1,
        "{:?}",
        hermes_cards.keys().collect::<Vec<_>>()
    );
}

/// Providers found in the apps' own configs at startup (after an upgrade,
/// or added outside cc-switch-tui) are listed in every app that can use
/// them, like ones added by hand; the same provider in two apps' configs
/// stays one provider.
#[test]
fn providers_imported_at_startup_are_shared() {
    let _guard = lock_test_mutex();
    reset_test_fs();
    let _home = ensure_test_home();
    let claude = get_claude_settings_path();
    std::fs::create_dir_all(claude.parent().unwrap()).unwrap();
    std::fs::write(
        &claude,
        r#"{"env":{"ANTHROPIC_AUTH_TOKEN":"sk-relay-0003","ANTHROPIC_BASE_URL":"https://relay.example.com"}}"#,
    )
    .unwrap();
    std::fs::create_dir_all(get_codex_auth_path().parent().unwrap()).unwrap();
    let grok = cc_switch_lib::get_grok_config_path();
    std::fs::create_dir_all(grok.parent().unwrap()).unwrap();
    std::fs::write(
        &grok,
        "[model.\"deepseek-flash\"]\nmodel = \"deepseek-flash\"\nbase_url = \"https://api.deepseek.com\"\nname = \"deepseek\"\napi_backend = \"chat_completions\"\napi_key = \"sk-deepseek-0002\"\ncontext_window = 1000000\n\n[models]\ndefault = \"deepseek-flash\"\n",
    )
    .unwrap();
    let hermes = cc_switch_lib::hermes_config::get_hermes_config_path();
    std::fs::create_dir_all(hermes.parent().unwrap()).unwrap();
    std::fs::write(
        &hermes,
        "custom_providers:\n- name: deepseek\n  base_url: https://api.deepseek.com\n  api_key: sk-deepseek-0002\n  api_mode: chat_completions\nmodel:\n  provider: deepseek\n",
    )
    .unwrap();

    let state = cc_switch_lib::AppState::try_new_with_startup_recovery().unwrap();

    let pool = ProviderService::pool(&state).unwrap();
    let at = |host: &str| -> Vec<_> {
        pool.iter()
            .filter(|entry| {
                entry
                    .provider
                    .endpoints
                    .iter()
                    .any(|endpoint| endpoint.base_url.contains(host))
            })
            .collect()
    };
    let relay = at("relay.example.com");
    assert_eq!(relay.len(), 1);
    let apps: Vec<_> = relay[0]
        .apps
        .iter()
        .map(|used| used.app_type.clone())
        .collect();
    for app in ["claude", "codex", "grokbuild"] {
        assert!(apps.iter().any(|used| used == app), "{app}: {apps:?}");
    }
    let deepseek = at("deepseek");
    assert_eq!(
        deepseek.len(),
        1,
        "{:?}",
        deepseek.iter().map(|e| &e.provider.id).collect::<Vec<_>>()
    );
    let apps: Vec<_> = deepseek[0]
        .apps
        .iter()
        .map(|used| used.app_type.clone())
        .collect();
    assert!(apps.iter().any(|used| used == "claude"), "{apps:?}");
}
