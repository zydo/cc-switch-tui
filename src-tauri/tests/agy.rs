#![allow(clippy::await_holding_lock)]
#[path = "support.rs"]
mod support;
use cc_switch_lib::{
    agy_config, AppType, McpApps, McpServer, McpService, MultiAppConfig, Provider, ProviderService,
    ProxyService,
};
use serde_json::{json, Value};
use std::fs;
use support::{ensure_test_home, lock_test_mutex, reset_test_fs, state_from_config};

fn provider(id: &str, protocol: &str, url: &str) -> Provider {
    Provider::with_id(
        id.into(),
        id.into(),
        json!({"env":{"GEMINI_API_KEY":format!("key-{id}"),"GOOGLE_GEMINI_BASE_URL":url},"gateway":{"wireProtocol":protocol,"models":["fixture-model"],"defaultModel":"fixture-model"}}),
        None,
    )
}
fn initialize() -> std::path::PathBuf {
    let home = ensure_test_home();
    fs::create_dir_all(home.join(".gemini/config")).unwrap();
    fs::write(
        home.join(".gemini/config/config.json"),
        r#"{"userSettings":{"theme":"dark"},"sidecars":["keep"],"plugins":{"keep":true}}"#,
    )
    .unwrap();
    home.to_path_buf()
}
fn state_with_providers() -> cc_switch_lib::AppState {
    let mut config = MultiAppConfig::default();
    let manager = config.get_manager_mut(&AppType::Agy).unwrap();
    for (id, protocol) in [("a", "openai"), ("b", "openai"), ("genai", "genai")] {
        manager
            .providers
            .insert(id.into(), provider(id, protocol, "https://example.test/v1"));
    }
    let mut official = Provider::with_id(
        "official".into(),
        "Google Official".into(),
        json!({"env":{},"config":{}}),
        None,
    );
    official.category = Some("official".into());
    manager.providers.insert(official.id.clone(), official);
    state_from_config(config)
}

#[test]
fn aliases_and_independent_paths_match_antigravity() {
    let _guard = lock_test_mutex();
    reset_test_fs();
    let home = ensure_test_home();
    for id in ["agy", "antigravity", "antigravity-cli"] {
        assert_eq!(id.parse::<AppType>().unwrap(), AppType::Agy);
    }
    assert_eq!(serde_json::to_string(&AppType::Agy).unwrap(), "\"agy\"");
    assert!(AppType::Agy.supports_failover());
    assert!(!AppType::Agy.is_additive_mode());
    assert_eq!(
        agy_config::gateway_config_path(),
        home.join(".gemini/config/config.json")
    );
}

#[test]
fn switching_projects_gateways_and_restores_native_login_without_touching_other_apps() {
    let _guard = lock_test_mutex();
    reset_test_fs();
    let home = initialize();
    fs::write(home.join(".gemini/.env"), "GEMINI_API_KEY=unrelated\n").unwrap();
    fs::write(
        home.join(".gemini/oauth_creds.json"),
        "unrelated Gemini login",
    )
    .unwrap();
    let state = state_with_providers();
    ProviderService::switch(&state, AppType::Agy, "a").unwrap();
    let path = agy_config::gateway_config_path();
    let live: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert_eq!(live["gateway"]["wireProtocol"], "openai");
    assert_eq!(live["gateway"]["url"], "https://example.test");
    assert_eq!(live["gateway"]["apiKey"], "key-a");
    assert_eq!(live["models"]["defaultModelId"], "fixture-model");
    assert_eq!(live["userSettings"]["theme"], "dark");
    ProviderService::switch(&state, AppType::Agy, "official").unwrap();
    let live: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    assert!(live.get("gateway").is_none());
    assert!(live.get("models").is_none());
    assert_eq!(live["sidecars"], json!(["keep"]));
    assert_eq!(live["plugins"]["keep"], true);
    assert_eq!(
        fs::read_to_string(home.join(".gemini/.env")).unwrap(),
        "GEMINI_API_KEY=unrelated\n"
    );
    assert_eq!(
        fs::read_to_string(home.join(".gemini/oauth_creds.json")).unwrap(),
        "unrelated Gemini login"
    );
    assert_eq!(
        state.db.get_current_provider("agy").unwrap().as_deref(),
        Some("official")
    );
}

#[test]
fn invalid_gateway_does_not_change_live_configuration_or_current_provider() {
    let _guard = lock_test_mutex();
    reset_test_fs();
    initialize();
    let state = state_with_providers();
    ProviderService::switch(&state, AppType::Agy, "a").unwrap();
    let before = fs::read(agy_config::gateway_config_path()).unwrap();
    let mut invalid = provider("invalid", "openai", "https://example.test");
    invalid.settings_config["gateway"]["wireProtocol"] = json!("unsupported");
    assert!(agy_config::write_provider(&invalid, Some((&state.db, Some("invalid")))).is_err());
    assert_eq!(fs::read(agy_config::gateway_config_path()).unwrap(), before);
    assert_eq!(
        state.db.get_current_provider("agy").unwrap().as_deref(),
        Some("a")
    );
}

#[test]
fn mcp_flags_persist_and_native_options_survive_enable_disable() {
    let _guard = lock_test_mutex();
    reset_test_fs();
    initialize();
    let state = state_with_providers();
    fs::write(agy_config::mcp_path(),r#"{"mcpServers":{"demo":{"command":"old","disabled":true,"disabledTools":["danger"]}},"unrelated":true}"#).unwrap();
    let server = McpServer {
        id: "demo".into(),
        name: "Demo".into(),
        server: json!({"type":"stdio","command":"echo","args":["ok"]}),
        apps: McpApps {
            agy: true,
            ..Default::default()
        },
        description: None,
        homepage: None,
        docs: None,
        tags: vec![],
    };
    state.db.save_mcp_server(&server).unwrap();
    assert!(state.db.get_all_mcp_servers().unwrap()["demo"].apps.agy);
    agy_config::sync_mcp("demo", Some(&server.server)).unwrap();
    let live: Value = serde_json::from_slice(&fs::read(agy_config::mcp_path()).unwrap()).unwrap();
    assert_eq!(
        live["mcpServers"]["demo"]["disabledTools"],
        json!(["danger"])
    );
    assert_eq!(live["mcpServers"]["demo"]["disabled"], false);
    assert_eq!(live["unrelated"], true);
    agy_config::sync_mcp("demo", None).unwrap();
    let live: Value = serde_json::from_slice(&fs::read(agy_config::mcp_path()).unwrap()).unwrap();
    assert_eq!(live["mcpServers"]["demo"]["disabled"], true);
    assert!(McpService::supported_mcp_apps().any(|app| app == AppType::Agy));
}

#[tokio::test]
async fn proxy_contract_is_independent_and_refuses_incompatible_switches() {
    let _guard = lock_test_mutex();
    reset_test_fs();
    initialize();
    let state = state_with_providers();
    ProviderService::switch(&state, AppType::Agy, "a").unwrap();
    assert_eq!(state.db.get_app_proxy_preferred_port("agy").unwrap(), 15825);
    let service = ProxyService::new(state.db.clone());
    service.set_takeover_for_app("agy", true).await.unwrap();
    let live: Value =
        serde_json::from_slice(&fs::read(agy_config::gateway_config_path()).unwrap()).unwrap();
    assert!(live["gateway"]["url"].as_str().unwrap().ends_with("/agy"));
    assert_ne!(live["gateway"]["apiKey"], "key-a");
    assert_eq!(live["userSettings"]["theme"], "dark");
    assert!(service.hot_switch_provider("agy", "genai").await.is_err());
    assert!(service
        .hot_switch_provider("agy", "official")
        .await
        .is_err());
    service.set_takeover_for_app("agy", false).await.unwrap();
    let live: Value =
        serde_json::from_slice(&fs::read(agy_config::gateway_config_path()).unwrap()).unwrap();
    assert_eq!(live["gateway"]["apiKey"], "key-a");
}

#[test]
fn provider_add_persists_across_application_restart() {
    let _guard = lock_test_mutex();
    reset_test_fs();
    initialize();
    let state = cc_switch_lib::AppState::try_new().unwrap();
    ProviderService::add(
        &state,
        AppType::Agy,
        provider("persisted", "openai", "https://example.test"),
    )
    .unwrap();
    drop(state);
    let reopened = cc_switch_lib::AppState::try_new().unwrap();
    assert!(reopened
        .config
        .read()
        .unwrap()
        .get_manager(&AppType::Agy)
        .unwrap()
        .providers
        .contains_key("persisted"));
    ProviderService::switch(&reopened, AppType::Agy, "persisted").unwrap();
}

#[tokio::test]
async fn active_gateway_edits_reject_incompatible_auth_and_refresh_models() {
    let _guard = lock_test_mutex();
    reset_test_fs();
    initialize();
    let state = state_with_providers();
    ProviderService::switch(&state, AppType::Agy, "a").unwrap();
    state
        .proxy_service
        .set_takeover_for_app("agy", true)
        .await
        .unwrap();
    let before = fs::read(agy_config::gateway_config_path()).unwrap();
    for mut invalid in [
        provider("a", "genai", "https://example.test"),
        Provider::with_id("a".into(), "Official".into(), json!({"env":{}}), None),
    ] {
        if invalid.settings_config["env"]["GEMINI_API_KEY"].is_null() {
            invalid.category = Some("official".into());
        }
        assert!(ProviderService::update(&state, AppType::Agy, invalid).is_err());
        assert_eq!(fs::read(agy_config::gateway_config_path()).unwrap(), before);
        assert_eq!(
            state
                .db
                .get_provider_by_id("a", "agy")
                .unwrap()
                .unwrap()
                .settings_config["gateway"]["wireProtocol"],
            "openai"
        );
    }
    let mut edited = provider("a", "openai", "https://example.test/v1");
    edited.settings_config["gateway"]["models"] = json!(["new-model"]);
    edited.settings_config["gateway"]["defaultModel"] = json!("new-model");
    ProviderService::update(&state, AppType::Agy, edited).unwrap();
    let live = fs::read_to_string(agy_config::gateway_config_path()).unwrap();
    assert!(live.contains("new-model"));
    assert!(!live.contains("fixture-model"));
    assert!(live.contains("/agy"));
    state
        .proxy_service
        .set_takeover_for_app("agy", false)
        .await
        .unwrap();
}

#[tokio::test]
async fn model_detail_requests_strip_synthetic_effort_and_keep_query() {
    use axum::{http::Uri, Json, Router};
    use std::sync::Arc;
    let _guard = lock_test_mutex();
    reset_test_fs();
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    let server = tokio::spawn(async move {
        axum::serve(
            listener,
            Router::new()
                .fallback(|uri: Uri| async move { Json(json!({"received":uri.to_string()})) }),
        )
        .await
        .unwrap();
    });
    let db = Arc::new(cc_switch_lib::Database::memory().unwrap());
    db.save_provider("agy", &provider("detail", "genai", &base))
        .unwrap();
    db.set_current_provider("agy", "detail").unwrap();
    let service = ProxyService::new(db);
    let mut config = service.get_config().await.unwrap();
    config.listen_address = "127.0.0.1".into();
    config.listen_port = 0;
    let info = service.start_with_runtime_config(config).await.unwrap();
    let response: Value = reqwest::get(format!(
        "http://127.0.0.1:{}/agy/v1beta/models/gemini-fixture%40high?alt=json",
        info.port
    ))
    .await
    .unwrap()
    .json()
    .await
    .unwrap();
    assert_eq!(
        response["received"],
        "/v1beta/models/gemini-fixture?alt=json"
    );
    service.stop().await.unwrap();
    server.abort();
}
