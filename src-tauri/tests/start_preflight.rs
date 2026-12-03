#![cfg(all(unix, feature = "cli"))]

mod support;

use cc_switch_lib::{
    live::engine::{digest, DeviceStore},
    mode::state::{self, Pending, PendingFile, PendingTarget},
    AppType, Database, MultiAppConfig, Provider, ProviderMeta,
};
use serde_json::json;
use std::{fs, process::Command};

fn rejected_start(app: &str, selector: &str) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_cc-switch-tui"))
        .args(["start", app, selector, "--dry-run"])
        .env_remove("CC_SWITCH_TUI_DAEMON_SOCKET")
        .output()
        .expect("run start in the isolated test home")
}

fn provider(id: &str, routed: bool) -> Provider {
    let mut provider = Provider::with_id(id.into(), id.into(), json!({}), None);
    if routed {
        provider.meta = Some(ProviderMeta {
            provider_type: Some("xai_oauth".into()),
            ..Default::default()
        });
    }
    provider
}

#[test]
fn routed_start_is_rejected_before_pending_write_or_pointer_recovery() {
    let _guard = support::lock_test_mutex();
    for app in [AppType::Claude, AppType::Codex] {
        support::reset_test_fs();
        let home = support::ensure_test_home();
        let db = Database::init().unwrap();
        for (id, routed) in [
            ("original", false),
            ("recovered", false),
            ("needs-route", true),
        ] {
            db.save_provider(app.as_str(), &provider(id, routed))
                .unwrap();
        }
        db.set_current_provider(app.as_str(), "original").unwrap();
        cc_switch_lib::update_settings(cc_switch_lib::AppSettings {
            current_provider_claude: (app == AppType::Claude).then(|| "original".into()),
            current_provider_codex: (app == AppType::Codex).then(|| "original".into()),
            ..Default::default()
        })
        .unwrap();
        let live_path = match app {
            AppType::Claude => cc_switch_lib::get_claude_settings_path(),
            AppType::Codex => cc_switch_lib::get_codex_config_path(),
            _ => unreachable!(),
        };
        let (before, after): (&[u8], &[u8]) = if app == AppType::Claude {
            (
                br#"{"env":{"ANTHROPIC_API_KEY":"original-fake"}}"#,
                br#"{"env":{"ANTHROPIC_API_KEY":"recovered-fake"}}"#,
            )
        } else {
            (
                b"model = 'original-model'\n",
                b"model = 'recovered-model'\n",
            )
        };
        fs::create_dir_all(live_path.parent().unwrap()).unwrap();
        fs::write(&live_path, before).unwrap();
        let staged = live_path.with_file_name("preflight-recovery-staged");
        fs::write(&staged, after).unwrap();
        let store = DeviceStore::for_device();
        state::update(&store, |live| {
            live.apps.entry(app.as_str().into()).or_default().pending = Some(Pending {
                op: state::op::SWITCH.into(),
                files: vec![PendingFile {
                    path: live_path.clone(),
                    pre: digest(Some(before)),
                    planned: digest(Some(after)),
                    staged: Some(staged.clone()),
                }],
                target: PendingTarget::pointer(Some("recovered".into())),
                published: true,
            });
        })
        .unwrap();
        let pending_before = fs::read(store.state_path()).unwrap();
        let settings_path = home.join(".cc-switch-tui/settings.json");
        let settings_before = fs::read(&settings_path).unwrap();
        // Resolve by ID and then by exact name: neither selector may recover state.
        let mut named = provider("named-route", true);
        named.name = "Routed by name".into();
        db.save_provider(app.as_str(), &named).unwrap();
        for selector in ["needs-route", "Routed by name"] {
            let output = rejected_start(app.as_str(), selector);
            assert!(!output.status.success());
            let error = String::from_utf8_lossy(&output.stderr);
            assert!(
                error.contains("local routing") || error.contains("本地路由"),
                "{error}"
            );
            assert_eq!(fs::read(&live_path).unwrap(), before);
            assert_eq!(fs::read(&staged).unwrap(), after);
            assert_eq!(fs::read(store.state_path()).unwrap(), pending_before);
            assert_eq!(fs::read(&settings_path).unwrap(), settings_before);
            assert_eq!(
                db.get_current_provider(app.as_str()).unwrap().as_deref(),
                Some("original")
            );
        }
        // The fixture is a real recoverable checkpoint, not an inert marker.
        cc_switch_lib::mode::operation::settle(&db, app.as_str()).unwrap();
        assert_eq!(fs::read(&live_path).unwrap(), after);
        assert_eq!(
            db.get_current_provider(app.as_str()).unwrap().as_deref(),
            Some("recovered")
        );
        assert!(state::pending(&store, app.as_str()).unwrap().is_none());
    }
}

#[test]
fn start_preflight_does_not_initialize_or_migrate_legacy_only_state() {
    let _guard = support::lock_test_mutex();
    support::reset_test_fs();
    let home = support::ensure_test_home();
    let config_dir = home.join(".cc-switch-tui");
    let legacy = config_dir.join("config.json");
    let mut config = MultiAppConfig::default();
    config.ensure_app(&AppType::Claude);
    config
        .get_manager_mut(&AppType::Claude)
        .unwrap()
        .providers
        .insert("needs-route".into(), provider("needs-route", true));
    let bytes = serde_json::to_vec(&config).unwrap();
    fs::write(&legacy, &bytes).unwrap();
    let output = rejected_start("claude", "needs-route");
    assert!(!output.status.success());
    assert_eq!(fs::read(&legacy).unwrap(), bytes);
    assert!(!config_dir.join("cc-switch-tui.db").exists());
    assert!(!home.join(".claude/settings.json").exists());
    assert!(!DeviceStore::for_device().state_path().exists());
}

#[test]
fn start_preflight_rejects_old_or_corrupt_database_without_repairing_it() {
    let _guard = support::lock_test_mutex();
    for corrupt in [false, true] {
        support::reset_test_fs();
        let db_path = support::ensure_test_home().join(".cc-switch-tui/cc-switch-tui.db");
        if corrupt {
            fs::write(&db_path, b"not a database; preserve these bytes").unwrap();
        } else {
            let db = rusqlite::Connection::open(&db_path).unwrap();
            db.execute_batch("PRAGMA user_version = 1; CREATE TABLE sentinel(value TEXT); INSERT INTO sentinel VALUES('preserve');").unwrap();
        }
        let before = fs::read(&db_path).unwrap();
        let output = rejected_start("codex", "needs-route");
        assert!(!output.status.success());
        assert_eq!(fs::read(&db_path).unwrap(), before);
        assert!(!support::ensure_test_home()
            .join(".codex/config.toml")
            .exists());
    }
}
