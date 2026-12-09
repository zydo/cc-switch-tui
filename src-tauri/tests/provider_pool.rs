//! A provider shared by two apps through the pool: binding, and an edit in
//! one app reaching the other app's live config.

use serde_json::json;

use cc_switch_lib::domain::Dialect;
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

    let unbound = ProviderService::unbound(&state, AppType::Codex).unwrap();
    assert!(unbound.contains_key("relay"), "{unbound:?}");
    let codex = ProviderService::bind(&state, AppType::Codex, "relay").unwrap();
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
    assert_eq!(pool[0].apps.len(), 2);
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
    ProviderService::bind(&state, AppType::Codex, "relay").unwrap();
    ProviderService::bind(&state, AppType::GrokBuild, "relay").unwrap();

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
