use base64::prelude::*;
use cc_switch_lib::{
    import_mcp_from_deeplink, import_provider_from_deeplink, parse_deeplink_url, AppType,
    MultiAppConfig,
};
use serde_json::json;

#[path = "support.rs"]
mod support;
use support::{ensure_test_home, lock_test_mutex, reset_test_fs, state_from_config};

#[test]
fn agy_deeplink_existing_schemes_accept_provider_prompt_and_mcp() {
    for scheme in ["ccswitch", "ccswitch-tui"] {
        for params in [
            "resource=provider&app=agy&name=Gateway",
            "resource=prompt&app=agy&name=Prompt&content=dGVzdA",
            "resource=mcp&apps=agy,claude&config=e30",
        ] {
            assert!(parse_deeplink_url(&format!("{scheme}://v1/import?{params}")).is_ok());
        }
    }
}

#[test]
fn agy_deeplink_provider_import_persists_gateway_model_without_native_activation() {
    let _guard = lock_test_mutex();
    reset_test_fs();
    let home = ensure_test_home();
    let state = state_from_config(MultiAppConfig::default());
    let request = parse_deeplink_url("ccswitch://v1/import?resource=provider&app=agy&name=Gateway&endpoint=https%3A%2F%2Fexample.test&apiKey=fixture&model=gemini-test&enabled=false").unwrap();
    let id = import_provider_from_deeplink(&state, request).unwrap();
    let provider = state
        .db
        .get_provider_by_id(&id, AppType::Agy.as_str())
        .unwrap()
        .unwrap();
    assert_eq!(
        provider.settings_config["gateway"]["models"],
        json!(["gemini-test"])
    );
    assert_eq!(
        provider.settings_config["gateway"]["defaultModel"],
        "gemini-test"
    );
    assert_eq!(provider.settings_config["env"]["GEMINI_API_KEY"], "fixture");
    assert!(!home.join(".gemini/antigravity-cli/settings.json").exists());
}

#[test]
fn agy_deeplink_mcp_import_and_duplicate_merge_preserve_agy_flag_and_existing_spec() {
    let _guard = lock_test_mutex();
    reset_test_fs();
    let _home = ensure_test_home();
    let state = state_from_config(MultiAppConfig::default());
    for (id, apps, command) in [
        ("agy-only", "agy", "original"),
        ("fixture", "claude", "original"),
        ("fixture", "agy", "replacement"),
    ] {
        let config = BASE64_URL_SAFE_NO_PAD
            .encode(json!({"mcpServers":{id:{"command":command}}}).to_string());
        let request = parse_deeplink_url(&format!(
            "ccswitch://v1/import?resource=mcp&apps={apps}&config={config}"
        ))
        .unwrap();
        let result = import_mcp_from_deeplink(&state, request).unwrap();
        assert_eq!(result.imported_count, 1);
        assert!(result.failed.is_empty());
    }
    let servers = state.db.get_all_mcp_servers().unwrap();
    assert!(servers["agy-only"].apps.agy);
    let server = &servers["fixture"];
    assert!(server.apps.agy);
    assert!(server.apps.claude);
    assert_eq!(server.server["command"], "original");
}
