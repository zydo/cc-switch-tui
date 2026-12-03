//! Process-boundary checks: saved locale must apply before startup state exists.
use std::fs;
use std::process::{Command, Output};
use tempfile::TempDir;

fn run(home: &TempDir, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_cc-switch-tui"))
        .args(args)
        .env_clear()
        .env("PATH", "/usr/bin:/bin")
        .env("HOME", home.path())
        .env("USERPROFILE", home.path())
        .env("CC_SWITCH_TUI_CONFIG_DIR", home.path().join("manager"))
        .env("CLAUDE_CONFIG_DIR", home.path().join("claude"))
        .env("CODEX_HOME", home.path().join("codex"))
        .env("NO_COLOR", "1")
        .output()
        .expect("run isolated CLI")
}

fn home(language: &str) -> TempDir {
    let home = TempDir::new().unwrap();
    fs::create_dir(home.path().join("manager")).unwrap();
    fs::write(
        home.path().join("manager/settings.json"),
        serde_json::json!({"language":language}).to_string(),
    )
    .unwrap();
    home
}

#[test]
fn saved_language_controls_parser_errors_before_database_startup() {
    let cases: &[(&[&str], &str, &str)] = &[
        (
            &["--untouched-option"],
            "无法识别的参数",
            "--untouched-option",
        ),
        (&["provider", "switch"], "缺少必填参数", "<ID>"),
        (
            &["--app", "UntouchedValue_123"],
            "值无效",
            "UntouchedValue_123",
        ),
        (&["providr"], "无法识别的子命令", "providr"),
        (
            &["update", "--check", "--version", "v1.2.3"],
            "不能与",
            "--version",
        ),
    ];
    for language in ["en", "zh"] {
        let home = home(language);
        for (args, chinese, token) in cases {
            let result = run(&home, args);
            assert_eq!(result.status.code(), Some(2), "{args:?}");
            let error = String::from_utf8_lossy(&result.stderr);
            assert!(error.contains(token), "{args:?}: {error}");
            if language == "zh" {
                assert!(error.contains(chinese), "{args:?}: {error}");
                assert!(error.starts_with("错误："), "{error}");
            } else {
                assert!(error.starts_with("error:"), "{error}");
                assert!(!error.contains(chinese), "{error}");
            }
            assert!(!home.path().join("manager/cc-switch-tui.db").exists());
        }
    }
}

#[test]
fn saved_language_help_and_version_exit_successfully_without_database_startup() {
    for language in ["en", "zh"] {
        let home = home(language);
        let result = run(&home, &["--help"]);
        assert!(result.status.success());
        let output = String::from_utf8_lossy(&result.stdout);
        assert!(
            output.contains(if language == "zh" {
                "统一管理"
            } else {
                "Unified management"
            }),
            "{output}"
        );
        let result = run(&home, &["--version"]);
        assert!(result.status.success());
        assert!(String::from_utf8_lossy(&result.stdout).contains("cc-switch-tui"));
        assert!(!home.path().join("manager/cc-switch-tui.db").exists());
    }
}
