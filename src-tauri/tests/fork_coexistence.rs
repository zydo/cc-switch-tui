use std::{fs, path::Path, process::Command};

#[path = "support.rs"]
mod support;

fn run(home: &Path, args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_cc-switch-tui"))
        .args(args)
        .env("HOME", home)
        .env("USERPROFILE", home)
        .env("CC_SWITCH_TUI_TEST_HOME", home)
        .env("CC_SWITCH_TUI_CONFIG_DIR", home.join(".cc-switch-tui"))
        .env("CC_SWITCH_CONFIG_DIR", home.join(".cc-switch"))
        .env("CLAUDE_CONFIG_DIR", home.join(".claude"))
        .env("CODEX_HOME", home.join(".codex"))
        .env("XDG_CONFIG_HOME", home.join(".config"))
        .env("XDG_RUNTIME_DIR", home.join(".runtime"))
        .env("XDG_STATE_HOME", home.join(".state"))
        .output()
        .expect("run isolated fork")
}

#[test]
fn listing_providers_does_not_recover_another_managers_proxy() {
    let _lock = support::lock_test_mutex();
    support::reset_test_fs();
    for app in ["claude", "codex", "gemini", "grokbuild"] {
        let home = tempfile::tempdir().unwrap();
        fs::create_dir_all(home.path().join(".cc-switch")).unwrap();
        let sentinel = home.path().join(".cc-switch/settings.json");
        fs::write(&sentinel, b"{\"upstream\":true}").unwrap();
        let files: Vec<(&str, &str)> = match app {
            "claude" => vec![(".claude/settings.json", r#"{"env":{"ANTHROPIC_BASE_URL":"http://127.0.0.1:15721","ANTHROPIC_AUTH_TOKEN":"PROXY_MANAGED"},"permissions":{"allow":["Read"]}}"#)],
            "codex" => vec![(".codex/auth.json", r#"{"OPENAI_API_KEY":"PROXY_MANAGED"}"#), (".codex/config.toml", "model_provider = \"upstream\"\n[model_providers.upstream]\nname = \"upstream\"\nbase_url = \"http://127.0.0.1:15722/v1\"\nwire_api = \"responses\"\n")],
            "grokbuild" => vec![(".grok/config.toml", "[models]\ndefault = \"foreign\"\n[model.foreign]\nname = \"Foreign\"\nmodel = \"grok-4.7\"\nbase_url = \"http://127.0.0.1:15724/grokbuild/v1\"\napi_key = \"PROXY_MANAGED\"\napi_backend = \"responses\"\ncontext_window = 500000\n")],
            _ => vec![(".gemini/.env", "GEMINI_API_KEY=PROXY_MANAGED\nGOOGLE_GEMINI_BASE_URL=http://127.0.0.1:15723\nUSER_ENV=keep\n"), (".gemini/settings.json", r#"{"security":{"auth":{"selectedType":"gemini-api-key"}},"theme":"dark"}"#)],
        };
        for (path, content) in &files {
            let path = home.path().join(path);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, content).unwrap();
        }
        let output = run(home.path(), &["--app", app, "provider", "list"]);
        assert!(
            output.status.success(),
            "{app}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        for (path, content) in files {
            assert_eq!(
                fs::read(home.path().join(path)).unwrap(),
                content.as_bytes(),
                "{app}: foreign live file changed by read-only command: {path}"
            );
        }
        assert_eq!(fs::read(&sentinel).unwrap(), b"{\"upstream\":true}");
    }
}

const UP_START: &str = "# >>> cc-switch completions >>>";
const UP_END: &str = "# <<< cc-switch completions <<<";
const OUR_START: &str = "# >>> cc-switch-tui completions >>>";
const OUR_END: &str = "# <<< cc-switch-tui completions <<<";

// Model the unmodified upstream v5.11.4 activation lifecycle, not its binary.
fn upstream(home: &Path, install: bool) {
    let rc = home.join(".zshrc");
    let mut text = fs::read_to_string(&rc).unwrap_or_default();
    if let Some(start) = text.find(UP_START) {
        let end = start + text[start..].find(UP_END).unwrap() + UP_END.len();
        text.replace_range(start..end, "");
    }
    if install {
        let offset = text
            .split_inclusive('\n')
            .scan(0, |offset, line| {
                let start = *offset;
                *offset += line.len();
                Some((start, line))
            })
            .find(|(_, line)| !line.trim_start().starts_with('#') && line.contains("compinit"))
            .map(|(offset, _)| offset);
        let completion = home.join(".local/share/zsh/site-functions/_cc-switch");
        fs::create_dir_all(completion.parent().unwrap()).unwrap();
        fs::write(completion, "#compdef cc-switch\n_arguments '*:arg:'\n").unwrap();
        let init = if offset.is_none() {
            "autoload -Uz compinit\ncompinit\n"
        } else {
            ""
        };
        let block = format!("{UP_START}\nfpath=(\"$HOME/.local/share/zsh/site-functions\" $fpath)\n{init}{UP_END}\n");
        text.insert_str(offset.unwrap_or(text.len()), &block);
    }
    if !install {
        let _ = fs::remove_file(home.join(".local/share/zsh/site-functions/_cc-switch"));
    }
    fs::write(rc, text).unwrap();
}

#[cfg(unix)]
fn assert_zsh_registered(home: &Path, command: &str) {
    let output = Command::new("zsh")
        .args([
            "-f",
            "-c",
            "for dir in $fpath; do if [[ -f $dir/compinit ]]; then core=$dir; break; fi; done; [[ -n $core ]] || exit 1; fpath=(${(M)fpath:#$core*}); source \"$1\"; (( ${+_comps[$2]} ))",
            "coexistence-test",
        ])
        .arg(home.join(".zshrc"))
        .arg(command)
        .env("HOME", home)
        .env("ZDOTDIR", home)
        .output()
        .expect("zsh must be installed for native coexistence verification");
    assert!(
        output.status.success(),
        "{command}: {}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn zsh_activation_survives_either_managers_reinstall_and_uninstall() {
    let _lock = support::lock_test_mutex();
    support::reset_test_fs();
    for upstream_first in [true, false] {
        for reinstall_fork in [true, false] {
            let home = tempfile::tempdir().unwrap();
            fs::write(
                home.path().join(".zshrc"),
                "# user settings\nalias keep='echo keep'\n",
            )
            .unwrap();
            let install_fork = || {
                let out = run(
                    home.path(),
                    &["completions", "install", "--shell", "zsh", "--activate"],
                );
                assert!(
                    out.status.success(),
                    "{}",
                    String::from_utf8_lossy(&out.stderr)
                );
            };
            if upstream_first {
                upstream(home.path(), true);
            }
            install_fork();
            if !upstream_first {
                upstream(home.path(), true);
            }
            if reinstall_fork {
                install_fork();
            } else {
                upstream(home.path(), true);
            }
            let rc = fs::read_to_string(home.path().join(".zshrc")).unwrap();
            let ours = (rc.find(OUR_START).unwrap(), rc.find(OUR_END).unwrap());
            let theirs = (rc.find(UP_START).unwrap(), rc.find(UP_END).unwrap());
            assert!(
                ours.1 < theirs.0 || theirs.1 < ours.0,
                "managed blocks must not nest: {rc}"
            );
            upstream(home.path(), false);
            let rc = fs::read_to_string(home.path().join(".zshrc")).unwrap();
            assert!(rc.contains(OUR_START) && rc.contains("alias keep"));
            #[cfg(unix)]
            assert_zsh_registered(home.path(), "cc-switch-tui");
            upstream(home.path(), true);
            let out = run(home.path(), &["completions", "uninstall", "--shell", "zsh"]);
            assert!(
                out.status.success(),
                "{}",
                String::from_utf8_lossy(&out.stderr)
            );
            let rc = fs::read_to_string(home.path().join(".zshrc")).unwrap();
            assert!(rc.contains(UP_START) && rc.contains("alias keep") && !rc.contains(OUR_START));
            #[cfg(unix)]
            assert_zsh_registered(home.path(), "cc-switch");
        }
    }
}

#[test]
fn legacy_nested_or_malformed_shell_blocks_fail_without_removing_foreign_content() {
    let _lock = support::lock_test_mutex();
    support::reset_test_fs();
    for content in [
        format!("{OUR_START}\n{UP_START}\nfpath=(legacy $fpath)\n{UP_END}\nautoload -Uz compinit\ncompinit\n{OUR_END}\n"),
        format!("{OUR_START}\nalias keep=true\n"),
        format!("{OUR_END}\nalias keep=true\n{OUR_START}\n"),
    ] {
        for action in ["install", "uninstall"] {
            let home = tempfile::tempdir().unwrap();
            fs::write(home.path().join(".zshrc"), &content).unwrap();
            let mut args = vec!["completions", action, "--shell", "zsh"];
            if action == "install" { args.push("--activate"); }
            let output = run(home.path(), &args);
            assert!(!output.status.success(), "unsafe legacy layout must not be rewritten");
            assert_eq!(fs::read_to_string(home.path().join(".zshrc")).unwrap(), content);
        }
    }
}

#[tokio::test]
async fn stale_private_backup_is_not_authority_to_overwrite_foreign_or_direct_live_config() {
    let _lock = support::lock_test_mutex();
    support::reset_test_fs();
    let home = support::ensure_test_home();
    let state = cc_switch_lib::AppState::try_new().unwrap();
    let backup = r#"{"env":{"ANTHROPIC_AUTH_TOKEN":"private-original","ANTHROPIC_BASE_URL":"https://own.example"}}"#;
    state.db.save_live_backup("claude", backup).await.unwrap();
    for token in ["PROXY_MANAGED", "other-manager-direct-key"] {
        let path = home.join(".claude/settings.json");
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let foreign = serde_json::json!({"env":{"ANTHROPIC_AUTH_TOKEN":token,"ANTHROPIC_BASE_URL":"http://127.0.0.1:15721"},"permissions":{"allow":["Read"]}}).to_string();
        fs::write(&path, &foreign).unwrap();
        let mut config = state.db.get_proxy_config_for_app("claude").await.unwrap();
        config.enabled = true;
        state.db.update_proxy_config_for_app(config).await.unwrap();
        state
            .proxy_service
            .recover_takeovers_on_startup()
            .await
            .unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), foreign);
        assert!(!state
            .proxy_service
            .is_app_takeover_active(&cc_switch_lib::AppType::Claude)
            .await
            .unwrap());
        assert_eq!(
            state
                .db
                .get_live_backup("claude")
                .await
                .unwrap()
                .unwrap()
                .original_config,
            backup
        );
        state
            .proxy_service
            .set_takeover_for_app("claude", false)
            .await
            .unwrap();
        assert_eq!(fs::read_to_string(path).unwrap(), foreign);
    }
}

#[test]
fn editing_private_current_provider_preserves_foreign_takeover() {
    let _lock = support::lock_test_mutex();
    support::reset_test_fs();
    let home = support::ensure_test_home();
    let state = cc_switch_lib::AppState::try_new().unwrap();
    let app = cc_switch_lib::AppType::Claude;
    let mut provider = cc_switch_lib::Provider::with_id(
        "own".into(),
        "Own".into(),
        serde_json::json!({"env":{"ANTHROPIC_AUTH_TOKEN":"own-key","ANTHROPIC_BASE_URL":"https://own.example"}}),
        None,
    );
    state.db.save_provider("claude", &provider).unwrap();
    state
        .db
        .set_current_provider("claude", &provider.id)
        .unwrap();
    state.refresh_config_from_db().unwrap();
    let path = home.join(".claude/settings.json");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let foreign = r#"{"env":{"ANTHROPIC_AUTH_TOKEN":"PROXY_MANAGED","ANTHROPIC_BASE_URL":"http://127.0.0.1:15721"}}"#;
    fs::write(&path, foreign).unwrap();
    provider.settings_config["env"]["ANTHROPIC_BASE_URL"] = "https://edited.example".into();
    cc_switch_lib::ProviderService::update(&state, app, provider.clone()).unwrap();
    assert_eq!(fs::read_to_string(path).unwrap(), foreign);
    assert_eq!(
        state
            .db
            .get_provider_by_id(&provider.id, "claude")
            .unwrap()
            .unwrap()
            .settings_config,
        provider.settings_config
    );
}

#[tokio::test]
async fn explicit_provider_switch_with_inactive_backup_is_direct_not_a_stopped_proxy() {
    let _lock = support::lock_test_mutex();
    support::reset_test_fs();
    let home = support::ensure_test_home();
    let state = cc_switch_lib::AppState::try_new().unwrap();
    let provider = cc_switch_lib::Provider::with_id(
        "own-selected".into(),
        "Own selected".into(),
        serde_json::json!({"env":{"ANTHROPIC_AUTH_TOKEN":"own-selected-key","ANTHROPIC_BASE_URL":"https://own-selected.example"}}),
        None,
    );
    state.db.save_provider("claude", &provider).unwrap();
    state.refresh_config_from_db().unwrap();
    state.db.save_live_backup("claude", r#"{"env":{"ANTHROPIC_AUTH_TOKEN":"old-backup-key","ANTHROPIC_BASE_URL":"https://old.example"}}"#).await.unwrap();
    let path = home.join(".claude/settings.json");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, r#"{"env":{"ANTHROPIC_AUTH_TOKEN":"other-direct-key","ANTHROPIC_BASE_URL":"https://other.example"}}"#).unwrap();
    state
        .proxy_service
        .recover_takeovers_on_startup()
        .await
        .unwrap();
    cc_switch_lib::ProviderService::switch(&state, cc_switch_lib::AppType::Claude, &provider.id)
        .unwrap();
    let live: serde_json::Value = serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
    assert_eq!(
        live.pointer("/env/ANTHROPIC_AUTH_TOKEN")
            .and_then(|v| v.as_str()),
        Some("own-selected-key")
    );
    assert_eq!(
        live.pointer("/env/ANTHROPIC_BASE_URL")
            .and_then(|v| v.as_str()),
        Some("https://own-selected.example")
    );
}

#[cfg(unix)]
#[test]
fn zsh_activation_disables_dump_publication() {
    let _lock = support::lock_test_mutex();
    support::reset_test_fs();
    let home = tempfile::tempdir().unwrap();
    let out = run(
        home.path(),
        &["completions", "install", "--shell", "zsh", "--activate"],
    );
    assert!(out.status.success());
    let helper = home
        .path()
        .join(".local/share/cc-switch-tui/shell/activate.zsh");
    let dump = home.path().join("dump-must-not-be-created");
    let content = fs::read_to_string(&helper)
        .unwrap()
        .replace("/dev/null", &dump.to_string_lossy());
    fs::write(&helper, content).unwrap();
    assert_zsh_registered(home.path(), "cc-switch-tui");
    assert!(
        !dump.exists(),
        "initialization must not publish a dump, regardless of effective user"
    );
}

#[tokio::test]
async fn explicit_proxy_disable_restores_entirely_missing_owned_live_files() {
    let _lock = support::lock_test_mutex();
    support::reset_test_fs();
    let home = support::ensure_test_home();
    let state = cc_switch_lib::AppState::try_new().unwrap();
    let path = home.join(".claude/settings.json");
    let original = serde_json::json!({"env":{"ANTHROPIC_AUTH_TOKEN":"own-original-key","ANTHROPIC_BASE_URL":"https://own-original.example"}});
    state
        .db
        .save_live_backup("claude", &original.to_string())
        .await
        .unwrap();
    let mut config = state.db.get_proxy_config_for_app("claude").await.unwrap();
    config.enabled = true;
    state.db.update_proxy_config_for_app(config).await.unwrap();
    if path.exists() {
        fs::remove_file(&path).unwrap();
    }
    state
        .proxy_service
        .set_takeover_for_app("claude", false)
        .await
        .unwrap();
    let restored: serde_json::Value = serde_json::from_slice(
        &fs::read(path).expect("explicit disable recreates missing live file"),
    )
    .unwrap();
    assert_eq!(restored, original);
}

#[tokio::test]
async fn proxy_target_selection_may_refresh_private_backup_but_not_unowned_live_config() {
    let _lock = support::lock_test_mutex();
    support::reset_test_fs();
    let home = support::ensure_test_home();
    let state = cc_switch_lib::AppState::try_new().unwrap();
    let provider = cc_switch_lib::Provider::with_id(
        "proxy-selected".into(),
        "Proxy selected".into(),
        serde_json::json!({"env":{"ANTHROPIC_AUTH_TOKEN":"private-selected-key","ANTHROPIC_BASE_URL":"https://private-selected.example"}}),
        None,
    );
    state.db.save_provider("claude", &provider).unwrap();
    state
        .db
        .save_live_backup(
            "claude",
            r#"{"env":{"ANTHROPIC_AUTH_TOKEN":"old","ANTHROPIC_BASE_URL":"https://old.example"}}"#,
        )
        .await
        .unwrap();
    let path = home.join(".claude/settings.json");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let direct = r#"{"env":{"ANTHROPIC_AUTH_TOKEN":"external-direct-key","ANTHROPIC_BASE_URL":"https://external-direct.example"}}"#;
    fs::write(&path, direct).unwrap();
    state
        .proxy_service
        .hot_switch_provider("claude", &provider.id)
        .await
        .unwrap();
    assert_eq!(fs::read_to_string(path).unwrap(), direct);
    assert_eq!(
        state.db.get_current_provider("claude").unwrap().as_deref(),
        Some(provider.id.as_str())
    );
    assert!(state
        .db
        .get_live_backup("claude")
        .await
        .unwrap()
        .unwrap()
        .original_config
        .contains("private-selected-key"));
}
