use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use cc_switch_lib::{
    parse_deeplink_url, Database, ProxyConfig, S3SyncSettings, WebDavSyncSettings,
};

#[path = "support.rs"]
mod support;
use support::{ensure_test_home, lock_test_mutex, reset_test_fs};

fn command(home: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_cc-switch-tui"));
    command
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("CC_SWITCH_TUI_TEST_HOME", home)
        .env_remove("CC_SWITCH_TUI_CONFIG_DIR")
        .env_remove("CC_SWITCH_TUI_DAEMON_SOCKET")
        .env("CLAUDE_CONFIG_DIR", home.join(".claude"))
        .env("CODEX_HOME", home.join(".codex"))
        .env("XDG_CONFIG_HOME", home.join(".config"))
        .env("XDG_RUNTIME_DIR", home.join(".runtime"))
        .env("XDG_STATE_HOME", home.join(".state"))
        .env("NO_COLOR", "1");
    command
}

fn assert_success(output: &Output) {
    assert!(
        output.status.success(),
        "stdout:\n{}\nstderr:\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

fn files(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    fn collect(root: &Path, current: &Path, result: &mut BTreeMap<PathBuf, Vec<u8>>) {
        for entry in fs::read_dir(current).expect("read sentinel directory") {
            let path = entry.expect("directory entry").path();
            if path.is_dir() {
                collect(root, &path, result);
            } else {
                result.insert(
                    path.strip_prefix(root).unwrap().into(),
                    fs::read(path).unwrap(),
                );
            }
        }
    }
    let mut result = BTreeMap::new();
    collect(root, root, &mut result);
    result
}

fn seed_upstream(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    fs::create_dir_all(root.join("skills")).unwrap();
    for name in [
        "settings.json",
        "config.json",
        "skills.json",
        "cc-switch.db",
    ] {
        fs::write(
            root.join(name),
            b"upstream sentinel: deliberately invalid data",
        )
        .unwrap();
    }
    fs::write(root.join("skills/SKILL.md"), b"upstream skill sentinel").unwrap();
    files(root)
}

#[test]
fn startup_ignores_upstream_state_and_environment() {
    let _lock = lock_test_mutex();
    reset_test_fs();
    let home = ensure_test_home();
    let original = tempfile::tempdir_in(home).unwrap();
    let old_override = seed_upstream(original.path());
    let old_default_path = home.join(".cc-switch");
    let old_default = seed_upstream(&old_default_path);
    let fork_root = home.join(".cc-switch-tui");
    fs::remove_dir_all(&fork_root).unwrap();

    let output = command(home)
        .args(["provider", "list"])
        .env("CC_SWITCH_CONFIG_DIR", original.path())
        .env("CC_SWITCH_TEST_HOME", original.path())
        .env(
            "CC_SWITCH_DAEMON_SOCKET",
            original.path().join("upstream.sock"),
        )
        .output()
        .unwrap();
    assert_success(&output);
    assert!(fork_root.join("cc-switch-tui.db").is_file());
    assert_eq!(files(original.path()), old_override);
    assert_eq!(files(&old_default_path), old_default);
    assert!(!home.join(".runtime/cc-switch").exists());
    assert!(!home.join(".state/cc-switch").exists());
    fs::remove_dir_all(old_default_path).unwrap();
}

#[test]
fn fork_override_is_used_without_reading_upstream_settings() {
    let _lock = lock_test_mutex();
    reset_test_fs();
    let home = ensure_test_home();
    let original = tempfile::tempdir_in(home).unwrap();
    let before = seed_upstream(original.path());
    let fork = tempfile::tempdir_in(home).unwrap();
    let output = command(home)
        .args(["settings", "language", "en"])
        .env("CC_SWITCH_CONFIG_DIR", original.path())
        .env("CC_SWITCH_TUI_CONFIG_DIR", fork.path())
        .output()
        .unwrap();
    assert_success(&output);
    let settings: serde_json::Value =
        serde_json::from_slice(&fs::read(fork.path().join("settings.json")).unwrap()).unwrap();
    assert_eq!(settings["language"], "en");
    assert_eq!(files(original.path()), before);
}

#[test]
fn command_and_completions_do_not_claim_upstream_identity() {
    let _lock = lock_test_mutex();
    reset_test_fs();
    let home = ensure_test_home();
    let version = command(home).arg("--version").output().unwrap();
    assert_success(&version);
    assert_eq!(
        String::from_utf8(version.stdout).unwrap().trim(),
        format!("cc-switch-tui {}", env!("CARGO_PKG_VERSION"))
    );
    let completion = command(home)
        .args(["completions", "bash"])
        .output()
        .unwrap();
    assert_success(&completion);
    let completion = String::from_utf8(completion.stdout).unwrap();
    assert!(completion.contains("cc-switch-tui"));
    assert!(!completion
        .lines()
        .any(|line| line.trim_end().ends_with(" cc-switch")));
}

#[tokio::test]
async fn proxy_and_sync_defaults_use_fork_namespace() {
    let _lock = lock_test_mutex();
    reset_test_fs();
    let database = Database::memory().unwrap();
    assert_eq!(ProxyConfig::default().listen_port, 15821);
    assert_eq!(
        database
            .get_global_proxy_config()
            .await
            .unwrap()
            .listen_port,
        15821
    );
    for (app, port) in [
        ("claude", 15821),
        ("codex", 15822),
        ("gemini", 15823),
        ("opencode", 15824),
    ] {
        assert_eq!(database.get_app_proxy_preferred_port(app).unwrap(), port);
    }
    assert_eq!(
        WebDavSyncSettings::default().remote_root,
        "cc-switch-tui-sync"
    );
    assert_eq!(S3SyncSettings::default().remote_root, "cc-switch-tui-sync");
}

#[test]
fn fork_scheme_accepts_only_its_own_resource_imports() {
    let request =
        parse_deeplink_url("ccswitch-tui://v1/import?resource=provider&app=claude&name=Example")
            .unwrap();
    assert_eq!(request.app.as_deref(), Some("claude"));
    assert_eq!(request.name.as_deref(), Some("Example"));
    assert!(
        parse_deeplink_url("ccswitch://v1/import?resource=provider&app=claude&name=Example")
            .is_err(),
        "upstream ccswitch:// links are no longer imported"
    );
    let plist = include_str!("../Info.plist");
    assert!(plist.contains("<string>ccswitch-tui</string>"));
    assert!(!plist.contains("<string>ccswitch</string>"));
}

#[test]
fn installer_and_tap_documentation_target_only_the_fork() {
    let installer = include_str!("../../install.sh");
    assert!(installer.contains("REPO=\"zydo/cc-switch-tui\""));
    assert!(installer.contains("BIN_NAME=\"cc-switch-tui\""));
    assert!(!installer.contains("SaladDay/cc-switch-cli"));
    let documentation = include_str!("../../README.md");
    assert!(documentation.contains("https://github.com/zydo/homebrew-tap"));
    assert!(documentation.contains("zydo/tap/cc-switch-tui"));
}

#[test]
fn own_sql_backup_is_explicitly_importable() {
    let _lock = lock_test_mutex();
    reset_test_fs();
    let source = Database::memory().unwrap();
    source
        .set_setting("fork_import_marker", "explicit-source")
        .unwrap();
    let sql = source.export_sql_string().unwrap();
    assert!(sql.starts_with("-- CC Switch TUI SQLite export"));
    let target = Database::memory().unwrap();
    target
        .import_sql_string(&sql)
        .expect("explicit own-format import");
    assert_eq!(
        target.get_setting("fork_import_marker").unwrap().as_deref(),
        Some("explicit-source")
    );
}
