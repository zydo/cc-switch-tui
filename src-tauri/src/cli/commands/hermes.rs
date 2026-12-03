//! Hermes-specific CLI commands: memory / user profile management.
//!
//! Mirrors the memory subset of upstream `cc-switch-tui/src-tauri/src/commands/hermes.rs`.
//! The web UI / dashboard launcher lives in the GUI; the CLI only exposes
//! the local-file interactions.

use std::io::{self, Read};
use std::path::Path;
use std::process::Command;

use clap::Subcommand;

use crate::cli::ui::{info, success, warning};
use crate::error::AppError;
use crate::hermes_config::{
    self, get_hermes_dir, read_memory, read_memory_limits, set_memory_enabled, write_memory,
    MemoryKind,
};

#[derive(Subcommand)]
pub enum HermesCommand {
    /// Hermes memory blob (MEMORY.md / USER.md) operations
    #[command(about = crate::t!("Hermes memory blob (MEMORY.md / USER.md) operations", "操作 Hermes 记忆文件（MEMORY.md / USER.md）"), long_about = crate::t!("Hermes memory blob (MEMORY.md / USER.md) operations", "操作 Hermes 记忆文件（MEMORY.md / USER.md）"))]
    #[command(subcommand)]
    Memory(MemoryCommand),
}

#[derive(Subcommand)]
pub enum MemoryCommand {
    /// Print the content of a memory file to stdout
    #[command(about = crate::t!("Print the content of a memory file to stdout", "将记忆文件内容输出到标准输出"), long_about = crate::t!("Print the content of a memory file to stdout", "将记忆文件内容输出到标准输出"))]
    Show {
        /// Memory kind to read
        #[arg(help = crate::t!("Memory kind to read", "要读取的记忆类型"), long_help = crate::t!("Memory kind to read", "要读取的记忆类型"))]
        #[arg(value_enum, default_value_t = MemoryKindArg::Memory)]
        kind: MemoryKindArg,
    },
    /// Write content into a memory file
    ///
    /// If `--content` is omitted, the new content is read from stdin.
    #[command(about = crate::t!("Write content into a memory file\n\nIf `--content` is omitted, the new content is read from stdin.", "向记忆文件写入内容\n\n省略 `--content` 时，从标准输入读取新内容。"), long_about = crate::t!("Write content into a memory file\n\nIf `--content` is omitted, the new content is read from stdin.", "向记忆文件写入内容\n\n省略 `--content` 时，从标准输入读取新内容。"))]
    Set {
        /// Memory kind to write
        #[arg(help = crate::t!("Memory kind to write", "要写入的记忆类型"), long_help = crate::t!("Memory kind to write", "要写入的记忆类型"))]
        #[arg(value_enum)]
        kind: MemoryKindArg,
        /// Inline content (takes precedence over stdin)
        #[arg(help = crate::t!("Inline content (takes precedence over stdin)", "内联内容（优先于标准输入）"), long_help = crate::t!("Inline content (takes precedence over stdin)", "内联内容（优先于标准输入）"))]
        #[arg(long)]
        content: Option<String>,
    },
    /// Clear a memory file (writes empty content)
    #[command(about = crate::t!("Clear a memory file (writes empty content)", "清空记忆文件（写入空内容）"), long_about = crate::t!("Clear a memory file (writes empty content)", "清空记忆文件（写入空内容）"))]
    Clear {
        /// Memory kind to clear
        #[arg(help = crate::t!("Memory kind to clear", "要清空的记忆类型"), long_help = crate::t!("Memory kind to clear", "要清空的记忆类型"))]
        #[arg(value_enum)]
        kind: MemoryKindArg,
        /// Confirm the destructive operation
        #[arg(help = crate::t!("Confirm the destructive operation", "确认此删除操作"), long_help = crate::t!("Confirm the destructive operation", "确认此删除操作"))]
        #[arg(long)]
        yes: bool,
    },
    /// Enable a memory blob (writes `memory_enabled` / `user_profile_enabled = true`)
    #[command(about = crate::t!("Enable a memory blob (writes `memory_enabled` / `user_profile_enabled = true`)", "启用记忆文件（写入 `memory_enabled` / `user_profile_enabled = true`）"), long_about = crate::t!("Enable a memory blob (writes `memory_enabled` / `user_profile_enabled = true`)", "启用记忆文件（写入 `memory_enabled` / `user_profile_enabled = true`）"))]
    Enable {
        /// Memory kind to enable
        #[arg(help = crate::t!("Memory kind to enable", "要启用的记忆类型"), long_help = crate::t!("Memory kind to enable", "要启用的记忆类型"))]
        #[arg(value_enum)]
        kind: MemoryKindArg,
    },
    /// Disable a memory blob (writes the corresponding `*_enabled = false`)
    #[command(about = crate::t!("Disable a memory blob (writes the corresponding `*_enabled = false`)", "禁用记忆文件（写入对应的 `*_enabled = false`）"), long_about = crate::t!("Disable a memory blob (writes the corresponding `*_enabled = false`)", "禁用记忆文件（写入对应的 `*_enabled = false`）"))]
    Disable {
        /// Memory kind to disable
        #[arg(help = crate::t!("Memory kind to disable", "要禁用的记忆类型"), long_help = crate::t!("Memory kind to disable", "要禁用的记忆类型"))]
        #[arg(value_enum)]
        kind: MemoryKindArg,
    },
    /// Show character limits and enable flags for both memory blobs
    #[command(about = crate::t!("Show character limits and enable flags for both memory blobs", "显示两类记忆的字符限制和启用状态"), long_about = crate::t!("Show character limits and enable flags for both memory blobs", "显示两类记忆的字符限制和启用状态"))]
    Limits,
    /// Open the Hermes memories directory in the system file manager
    #[command(about = crate::t!("Open the Hermes memories directory in the system file manager", "在系统文件管理器中打开 Hermes 记忆目录"), long_about = crate::t!("Open the Hermes memories directory in the system file manager", "在系统文件管理器中打开 Hermes 记忆目录"))]
    #[command(name = "open-dir")]
    OpenDir,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, clap::ValueEnum)]
pub enum MemoryKindArg {
    Memory,
    User,
}

impl From<MemoryKindArg> for MemoryKind {
    fn from(value: MemoryKindArg) -> Self {
        match value {
            MemoryKindArg::Memory => MemoryKind::Memory,
            MemoryKindArg::User => MemoryKind::User,
        }
    }
}

pub fn execute(cmd: HermesCommand) -> Result<(), AppError> {
    match cmd {
        HermesCommand::Memory(memory_cmd) => execute_memory(memory_cmd),
    }
}

fn execute_memory(cmd: MemoryCommand) -> Result<(), AppError> {
    match cmd {
        MemoryCommand::Show { kind } => show_memory(kind.into()),
        MemoryCommand::Set { kind, content } => set_memory_cmd(kind.into(), content),
        MemoryCommand::Clear { kind, yes } => clear_memory(kind.into(), yes),
        MemoryCommand::Enable { kind } => toggle_memory(kind.into(), true),
        MemoryCommand::Disable { kind } => toggle_memory(kind.into(), false),
        MemoryCommand::Limits => print_limits(),
        MemoryCommand::OpenDir => open_memory_dir(),
    }
}

fn show_memory(kind: MemoryKind) -> Result<(), AppError> {
    let content = read_memory(kind)?;
    if content.is_empty() {
        println!(
            "{}",
            info(&crate::t!(
                format!(
                    "Hermes {} memory is empty (file not created yet)",
                    kind.as_str()
                ),
                format!("Hermes {} 记忆为空（文件尚未创建）", kind.as_str())
            ))
        );
    } else {
        print!("{content}");
        if !content.ends_with('\n') {
            println!();
        }
    }
    Ok(())
}

fn set_memory_cmd(kind: MemoryKind, content: Option<String>) -> Result<(), AppError> {
    let content = match content {
        Some(value) => value,
        None => {
            let mut buf = String::new();
            io::stdin().read_to_string(&mut buf).map_err(|e| {
                AppError::Config(crate::t!(
                    format!("Failed to read stdin: {e}"),
                    format!("读取标准输入失败：{e}")
                ))
            })?;
            buf
        }
    };

    write_memory(kind, &content)?;
    println!(
        "{}",
        success(&crate::t!(
            format!(
                "✓ Wrote {} bytes to Hermes {} memory",
                content.len(),
                kind.as_str()
            ),
            format!(
                "✓ 已写入 {} 字节到 Hermes {} 记忆",
                content.len(),
                kind.as_str()
            )
        ))
    );
    Ok(())
}

fn clear_memory(kind: MemoryKind, yes: bool) -> Result<(), AppError> {
    if !yes {
        println!(
            "{}",
            warning(&crate::t!(
                format!(
                    "Refusing to clear Hermes {} memory without --yes",
                    kind.as_str()
                ),
                format!("未提供 --yes，拒绝清除 Hermes {} 记忆", kind.as_str())
            ))
        );
        return Ok(());
    }
    write_memory(kind, "")?;
    println!(
        "{}",
        success(&crate::t!(
            format!("✓ Cleared Hermes {} memory", kind.as_str()),
            format!("✓ 已清除 Hermes {} 记忆", kind.as_str())
        ))
    );
    Ok(())
}

fn toggle_memory(kind: MemoryKind, enabled: bool) -> Result<(), AppError> {
    set_memory_enabled(kind, enabled)?;
    let verb = if enabled {
        crate::t!("Enabled", "已启用")
    } else {
        crate::t!("Disabled", "已禁用")
    };
    println!(
        "{}",
        success(&crate::t!(
            format!("✓ {verb} Hermes {} memory", kind.as_str()),
            format!("✓ {verb} Hermes {} 记忆", kind.as_str())
        ))
    );
    Ok(())
}

fn print_limits() -> Result<(), AppError> {
    let limits = read_memory_limits()?;
    println!(
        "{}",
        crate::t!(
            "Hermes memory limits:".to_string(),
            "Hermes 记忆限制：".to_string()
        )
    );
    println!(
        "{}",
        crate::t!(
            format!(
                "  memory:  {} chars  (enabled: {})",
                limits.memory,
                crate::t!(
                    if limits.memory_enabled { "yes" } else { "no" },
                    if limits.memory_enabled { "是" } else { "否" }
                )
            ),
            format!(
                "  memory： {} 字符（已启用：{}）",
                limits.memory,
                crate::t!(
                    if limits.memory_enabled { "yes" } else { "no" },
                    if limits.memory_enabled { "是" } else { "否" }
                )
            )
        )
    );
    println!(
        "{}",
        crate::t!(
            format!(
                "  user:    {} chars  (enabled: {})",
                limits.user,
                crate::t!(
                    if limits.user_enabled { "yes" } else { "no" },
                    if limits.user_enabled { "是" } else { "否" }
                )
            ),
            format!(
                "  user：   {} 字符（已启用：{}）",
                limits.user,
                crate::t!(
                    if limits.user_enabled { "yes" } else { "no" },
                    if limits.user_enabled { "是" } else { "否" }
                )
            )
        )
    );

    let memory_len = read_memory(MemoryKind::Memory)
        .map(|s| s.len())
        .unwrap_or(0);
    let user_len = read_memory(MemoryKind::User).map(|s| s.len()).unwrap_or(0);

    println!();
    println!(
        "{}",
        crate::t!(
            "Current usage (file size in bytes; Hermes truncates at character budget on load):"
                .to_string(),
            "当前用量（文件大小，单位字节；Hermes 加载时会按字符预算截断）：".to_string()
        )
    );
    println!(
        "{}",
        crate::t!(
            format!("  memory:  {memory_len} bytes"),
            format!("  memory： {memory_len} 字节")
        )
    );
    println!(
        "{}",
        crate::t!(
            format!("  user:    {user_len} bytes"),
            format!("  user：   {user_len} 字节")
        )
    );

    // Avoid `unused import` if the helper isn't used elsewhere in this file.
    let _ = hermes_config::get_hermes_config_path();
    Ok(())
}

fn open_memory_dir() -> Result<(), AppError> {
    let target_dir = get_hermes_dir().join("memories");
    std::fs::create_dir_all(&target_dir).map_err(|e| AppError::io(&target_dir, e))?;
    open_directory(&target_dir).map_err(AppError::Message)?;
    println!(
        "{}",
        success(crate::t!(
            "Opened Hermes memories directory.",
            "已打开 Hermes 记忆目录。"
        ))
    );
    Ok(())
}

fn open_directory(path: &Path) -> Result<bool, String> {
    if std::env::var_os("CC_SWITCH_TUI_TEST_DISABLE_OPEN").is_some() {
        return Ok(true);
    }

    #[cfg(target_os = "macos")]
    let mut command = Command::new("open");

    #[cfg(target_os = "linux")]
    let mut command = Command::new("xdg-open");

    #[cfg(target_os = "windows")]
    let mut command = Command::new("explorer");

    #[cfg(target_os = "android")]
    let mut command = Command::new("termux-open");

    let status = command.arg(path).status().map_err(|error| {
        crate::t!(
            format!("Failed to open directory {}: {error}", path.display()),
            format!("打开目录 {} 失败：{error}", path.display())
        )
    })?;

    if status.success() {
        Ok(true)
    } else {
        Err(crate::t!(
            format!(
                "Failed to open directory {}: opener exited with status {status}",
                path.display()
            ),
            format!(
                "打开目录 {} 失败：打开程序退出，状态为 {status}",
                path.display()
            )
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{
        lock_test_home_and_settings, set_test_home_override, TestHomeSettingsLock,
    };
    use std::ffi::OsString;
    use std::path::Path;
    use tempfile::{tempdir, TempDir};

    struct EnvGuard {
        _lock: TestHomeSettingsLock,
        old_home: Option<OsString>,
        old_userprofile: Option<OsString>,
        old_config_dir: Option<OsString>,
        old_hermes_home: Option<OsString>,
        old_localappdata: Option<OsString>,
        old_disable_open: Option<OsString>,
        home: TempDir,
    }

    impl EnvGuard {
        fn new() -> Self {
            let lock = lock_test_home_and_settings();
            let home = tempdir().expect("create temp home");
            let old_home = std::env::var_os("HOME");
            let old_userprofile = std::env::var_os("USERPROFILE");
            let old_config_dir = std::env::var_os("CC_SWITCH_TUI_CONFIG_DIR");
            let old_hermes_home = std::env::var_os("HERMES_HOME");
            let old_localappdata = std::env::var_os("LOCALAPPDATA");
            let old_disable_open = std::env::var_os("CC_SWITCH_TUI_TEST_DISABLE_OPEN");
            std::env::set_var("HERMES_HOME", home.path().join(".hermes"));
            std::env::set_var("LOCALAPPDATA", home.path().join("AppData").join("Local"));
            std::env::set_var("HOME", home.path());
            std::env::set_var("USERPROFILE", home.path());
            std::env::set_var(
                "CC_SWITCH_TUI_CONFIG_DIR",
                home.path().join(".cc-switch-tui"),
            );
            std::env::set_var("CC_SWITCH_TUI_TEST_DISABLE_OPEN", "1");
            set_test_home_override(Some(home.path()));
            crate::settings::reload_test_settings();
            Self {
                _lock: lock,
                old_home,
                old_userprofile,
                old_config_dir,
                old_hermes_home,
                old_localappdata,
                old_disable_open,
                home,
            }
        }

        fn hermes_memories_dir(&self) -> std::path::PathBuf {
            self.home.path().join(".hermes").join("memories")
        }

        fn hermes_config_path(&self) -> std::path::PathBuf {
            self.home.path().join(".hermes").join("config.yaml")
        }
    }

    impl Drop for EnvGuard {
        fn drop(&mut self) {
            crate::test_support::restore_env("HERMES_HOME", &self.old_hermes_home);
            crate::test_support::restore_env("LOCALAPPDATA", &self.old_localappdata);
            match &self.old_home {
                Some(value) => std::env::set_var("HOME", value),
                None => std::env::remove_var("HOME"),
            }
            match &self.old_userprofile {
                Some(value) => std::env::set_var("USERPROFILE", value),
                None => std::env::remove_var("USERPROFILE"),
            }
            match &self.old_config_dir {
                Some(value) => std::env::set_var("CC_SWITCH_TUI_CONFIG_DIR", value),
                None => std::env::remove_var("CC_SWITCH_TUI_CONFIG_DIR"),
            }
            match &self.old_disable_open {
                Some(value) => std::env::set_var("CC_SWITCH_TUI_TEST_DISABLE_OPEN", value),
                None => std::env::remove_var("CC_SWITCH_TUI_TEST_DISABLE_OPEN"),
            }
            set_test_home_override(self.old_home.as_deref().map(Path::new));
            crate::settings::reload_test_settings();
        }
    }

    #[test]
    fn hermes_memory_open_dir_creates_memories_directory() {
        let env = EnvGuard::new();

        execute_memory(MemoryCommand::OpenDir).expect("open Hermes memories dir");

        assert!(env.hermes_memories_dir().is_dir());
    }

    #[test]
    fn hermes_memory_show_works_without_existing_hermes_dir() {
        let env = EnvGuard::new();

        execute_memory(MemoryCommand::Show {
            kind: MemoryKindArg::Memory,
        })
        .expect("show Hermes memory");

        assert!(!env.hermes_memories_dir().exists());
    }

    #[test]
    fn hermes_memory_set_creates_memories_directory_without_existing_hermes_dir() {
        let env = EnvGuard::new();

        execute_memory(MemoryCommand::Set {
            kind: MemoryKindArg::User,
            content: Some("user profile".to_string()),
        })
        .expect("set Hermes user memory");

        assert_eq!(
            read_memory(MemoryKind::User).expect("read user memory"),
            "user profile"
        );
        assert!(env.hermes_memories_dir().is_dir());
    }

    #[test]
    fn hermes_memory_toggle_creates_config_without_existing_hermes_dir() {
        let env = EnvGuard::new();

        execute_memory(MemoryCommand::Disable {
            kind: MemoryKindArg::Memory,
        })
        .expect("disable Hermes memory");

        let limits = read_memory_limits().expect("read memory limits");
        assert!(!limits.memory_enabled);
        assert!(env.hermes_config_path().is_file());
    }

    #[test]
    fn hermes_memory_limits_works_without_existing_hermes_dir() {
        let env = EnvGuard::new();

        execute_memory(MemoryCommand::Limits).expect("print Hermes limits");

        assert!(!env.hermes_config_path().exists());
    }
}
