use clap::{Args, Subcommand, ValueEnum};
use clap_complete::Shell;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use crate::config::{home_dir, write_text_file};
use crate::AppError;

const MANAGED_BLOCK_START: &str = "# >>> cc-switch-tui completions >>>";
const MANAGED_BLOCK_END: &str = "# <<< cc-switch-tui completions <<<";
const COMMAND_NAME: &str = "cc-switch-tui";

#[derive(Args, Debug, Clone)]
#[command(arg_required_else_help = true)]
pub struct CompletionsCommand {
    /// The shell to generate completions for
    #[arg(help = crate::t!("The shell to generate completions for", "要生成补全脚本的 Shell"), long_help = crate::t!("The shell to generate completions for", "要生成补全脚本的 Shell"))]
    #[arg(value_enum)]
    pub shell: Option<Shell>,

    #[command(subcommand)]
    pub action: Option<CompletionsAction>,
}

#[derive(Subcommand, Debug, Clone)]
pub enum CompletionsAction {
    /// Install managed shell completions for bash or zsh
    #[command(about = crate::t!("Install managed shell completions for bash or zsh", "为 bash 或 zsh 安装托管补全"), long_about = crate::t!("Install managed shell completions for bash or zsh", "为 bash 或 zsh 安装托管补全"))]
    Install(CompletionsInstallCommand),

    /// Show managed shell completions status for bash or zsh
    #[command(about = crate::t!("Show managed shell completions status for bash or zsh", "显示 bash 或 zsh 的托管补全状态"), long_about = crate::t!("Show managed shell completions status for bash or zsh", "显示 bash 或 zsh 的托管补全状态"))]
    Status(CompletionLifecycleCommand),

    /// Remove managed shell completions for bash or zsh
    #[command(about = crate::t!("Remove managed shell completions for bash or zsh", "移除 bash 或 zsh 的托管补全"), long_about = crate::t!("Remove managed shell completions for bash or zsh", "移除 bash 或 zsh 的托管补全"))]
    Uninstall(CompletionLifecycleCommand),
}

#[derive(Args, Debug, Clone)]
pub struct CompletionsInstallCommand {
    /// Shell to manage automatically
    #[arg(help = crate::t!("Shell to manage automatically", "要自动管理的 Shell"), long_help = crate::t!("Shell to manage automatically", "要自动管理的 Shell"))]
    #[arg(long, value_enum, default_value_t = ManagedShellSelection::Auto)]
    pub shell: ManagedShellSelection,

    /// Explicitly modify the shell rc file with a managed activation block
    #[arg(help = crate::t!("Explicitly modify the shell rc file with a managed activation block", "明确允许在 Shell 配置文件中添加托管激活区块"), long_help = crate::t!("Explicitly modify the shell rc file with a managed activation block", "明确允许在 Shell 配置文件中添加托管激活区块"))]
    #[arg(long)]
    pub activate: bool,
}

#[derive(Args, Debug, Clone)]
pub struct CompletionLifecycleCommand {
    /// Shell to inspect or uninstall
    #[arg(help = crate::t!("Shell to inspect or uninstall", "要检查或卸载补全的 Shell"), long_help = crate::t!("Shell to inspect or uninstall", "要检查或卸载补全的 Shell"))]
    #[arg(long, value_enum, default_value_t = ManagedShellSelection::Auto)]
    pub shell: ManagedShellSelection,
}

#[derive(ValueEnum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum ManagedShellSelection {
    Auto,
    Bash,
    Zsh,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ManagedShell {
    Bash,
    Zsh,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct CompletionPaths {
    completion_file: PathBuf,
    completion_dir: PathBuf,
    rc_file: PathBuf,
    activation_file: Option<PathBuf>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ActivationChange {
    Added,
    Updated,
    Unchanged,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct StatusSnapshot {
    shell: ManagedShell,
    shell_message: String,
    paths: CompletionPaths,
    completion_file_exists: bool,
    rc_file_exists: bool,
    activation_managed: bool,
    reload_recommended: bool,
    next_step: String,
}

pub fn execute(command: CompletionsCommand) -> Result<(), AppError> {
    match (command.shell, command.action) {
        (Some(shell), None) => {
            crate::cli::generate_completions(shell);
            Ok(())
        }
        (None, Some(CompletionsAction::Install(args))) => execute_install(args),
        (None, Some(CompletionsAction::Status(args))) => execute_status(args),
        (None, Some(CompletionsAction::Uninstall(args))) => execute_uninstall(args),
        (Some(_), Some(_)) => Err(AppError::InvalidInput(
            crate::t!(
                "shell generator path cannot be combined with lifecycle subcommands",
                "Shell 生成器路径不能与生命周期子命令同时使用"
            )
            .to_string(),
        )),
        (None, None) => Err(AppError::InvalidInput(
            crate::t!(
                "missing completions shell or lifecycle subcommand",
                "缺少补全 Shell 或生命周期子命令"
            )
            .to_string(),
        )),
    }
}

fn execute_install(args: CompletionsInstallCommand) -> Result<(), AppError> {
    let (shell, shell_message) = resolve_managed_shell(args.shell)?;
    let home = require_home_dir()?;
    let paths = completion_paths(shell, &home);
    let script = generated_completion_script(shell)?;
    if args.activate {
        validate_activation_block(&read_optional_text_file(&paths.rc_file)?)?;
    }
    if let Some(path) = &paths.activation_file {
        write_text_file(path, &zsh_activation_script())?;
    }

    write_text_file(&paths.completion_file, &script)?;
    if shell == ManagedShell::Zsh {
        invalidate_generated_zsh_dumps(&home);
    }

    println!("{shell_message}");
    println!(
        "{}",
        crate::t!(
            format!(
                "Installed completion file: {}",
                paths.completion_file.display()
            ),
            format!("已安装补全文件：{}", paths.completion_file.display())
        )
    );

    if args.activate {
        let activation_change = upsert_activation_block(shell, &paths)?;
        println!(
            "{}",
            crate::t!(
                format!(
                    "Managed activation block: {}",
                    match activation_change {
                        ActivationChange::Added => crate::t!(
                            format!("added to {}", paths.rc_file.display()),
                            format!("已添加到 {}", paths.rc_file.display())
                        ),
                        ActivationChange::Updated => crate::t!(
                            format!("updated in {}", paths.rc_file.display()),
                            format!("已在 {} 更新", paths.rc_file.display())
                        ),
                        ActivationChange::Unchanged => {
                            crate::t!(
                                format!("already present in {}", paths.rc_file.display()),
                                format!("已存在于 {}", paths.rc_file.display())
                            )
                        }
                    }
                ),
                format!(
                    "托管激活区块：{}",
                    match activation_change {
                        ActivationChange::Added => crate::t!(
                            format!("added to {}", paths.rc_file.display()),
                            format!("已添加到 {}", paths.rc_file.display())
                        ),
                        ActivationChange::Updated => crate::t!(
                            format!("updated in {}", paths.rc_file.display()),
                            format!("已在 {} 更新", paths.rc_file.display())
                        ),
                        ActivationChange::Unchanged => {
                            crate::t!(
                                format!("already present in {}", paths.rc_file.display()),
                                format!("已存在于 {}", paths.rc_file.display())
                            )
                        }
                    }
                )
            )
        );
        println!(
            "{}",
            crate::t!(
                format!(
                    "Next step: reload your shell or run `{}`",
                    reload_command(shell, &paths)
                ),
                format!(
                    "下一步：重新加载 Shell 或运行 `{}`",
                    reload_command(shell, &paths)
                )
            )
        );
    } else {
        println!("{}", crate::t!(format!("Managed activation block: not changed (use --activate to let cc-switch-tui edit {})",
            paths.rc_file.display()
        ), format!("托管激活区块：未更改（使用 --activate 允许 cc-switch-tui 编辑 {}）",
            paths.rc_file.display()
        )));
        println!("{}", crate::t!(format!("Next step: run `{COMMAND_NAME} completions install --shell {} --activate` to activate it automatically, or wire {} manually.",
            shell.as_str(),
            paths.rc_file.display()
        ), format!("下一步：运行 `{COMMAND_NAME} completions install --shell {} --activate` 自动激活，或手动配置 {}。",
            shell.as_str(),
            paths.rc_file.display()
        )));
    }

    Ok(())
}

fn execute_status(args: CompletionLifecycleCommand) -> Result<(), AppError> {
    let snapshot = completion_status(args.shell)?;

    println!("{}", snapshot.shell_message);
    println!(
        "{}",
        crate::t!(
            format!(
                "Completion file: {} ({})",
                snapshot.paths.completion_file.display(),
                if snapshot.completion_file_exists {
                    crate::t!("installed", "已安装")
                } else {
                    crate::t!("missing", "不存在")
                }
            ),
            format!(
                "补全文件：{}（{}）",
                snapshot.paths.completion_file.display(),
                if snapshot.completion_file_exists {
                    crate::t!("installed", "已安装")
                } else {
                    crate::t!("missing", "不存在")
                }
            )
        )
    );
    println!(
        "{}",
        crate::t!(
            format!(
                "RC file: {} ({})",
                snapshot.paths.rc_file.display(),
                if snapshot.rc_file_exists {
                    crate::t!("present", "存在")
                } else {
                    crate::t!("missing", "不存在")
                }
            ),
            format!(
                "Shell 配置文件：{}（{}）",
                snapshot.paths.rc_file.display(),
                if snapshot.rc_file_exists {
                    crate::t!("present", "存在")
                } else {
                    crate::t!("missing", "不存在")
                }
            )
        )
    );
    println!(
        "{}",
        crate::t!(
            format!(
                "Managed activation block: {}",
                if snapshot.activation_managed {
                    crate::t!("yes", "是")
                } else {
                    crate::t!("no", "否")
                }
            ),
            format!(
                "托管激活区块：{}",
                if snapshot.activation_managed {
                    crate::t!("yes", "是")
                } else {
                    crate::t!("no", "否")
                }
            )
        )
    );
    println!(
        "{}",
        crate::t!(
            format!(
                "Current shell likely needs reload: {}",
                if snapshot.reload_recommended {
                    crate::t!("yes", "是")
                } else {
                    crate::t!("no", "否")
                }
            ),
            format!(
                "当前 Shell 可能需要重新加载：{}",
                if snapshot.reload_recommended {
                    crate::t!("yes", "是")
                } else {
                    crate::t!("no", "否")
                }
            )
        )
    );
    println!(
        "{}",
        crate::t!(
            format!("Next step: {}", snapshot.next_step),
            format!("下一步：{}", snapshot.next_step)
        )
    );

    Ok(())
}

fn execute_uninstall(args: CompletionLifecycleCommand) -> Result<(), AppError> {
    let snapshot = completion_status(args.shell)?;
    validate_activation_block(&read_optional_text_file(&snapshot.paths.rc_file)?)?;

    if snapshot.completion_file_exists {
        fs::remove_file(&snapshot.paths.completion_file)
            .map_err(|err| AppError::io(&snapshot.paths.completion_file, err))?;
    }

    let activation_removed = remove_activation_block(&snapshot.paths)?;
    if let Some(path) = &snapshot.paths.activation_file {
        match fs::remove_file(path) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(AppError::io(path, error)),
        }
    }

    if snapshot.shell == ManagedShell::Zsh {
        if let Some(home) = snapshot.paths.rc_file.parent() {
            invalidate_generated_zsh_dumps(home);
        }
    }
    println!("{}", snapshot.shell_message);
    println!(
        "{}",
        crate::t!(
            format!(
                "Removed completion file: {}",
                if snapshot.completion_file_exists {
                    snapshot.paths.completion_file.display().to_string()
                } else {
                    crate::t!(
                        format!(
                            "{} (already absent)",
                            snapshot.paths.completion_file.display()
                        ),
                        format!(
                            "{}（原本就不存在）",
                            snapshot.paths.completion_file.display()
                        )
                    )
                }
            ),
            format!(
                "已移除补全文件：{}",
                if snapshot.completion_file_exists {
                    snapshot.paths.completion_file.display().to_string()
                } else {
                    crate::t!(
                        format!(
                            "{} (already absent)",
                            snapshot.paths.completion_file.display()
                        ),
                        format!(
                            "{}（原本就不存在）",
                            snapshot.paths.completion_file.display()
                        )
                    )
                }
            )
        )
    );
    println!(
        "{}",
        crate::t!(
            format!(
                "Managed activation block: {}",
                if activation_removed {
                    crate::t!(
                        format!("removed from {}", snapshot.paths.rc_file.display()),
                        format!("已从 {} 移除", snapshot.paths.rc_file.display())
                    )
                } else {
                    crate::t!(
                        format!("not present in {}", snapshot.paths.rc_file.display()),
                        format!("{} 中不存在", snapshot.paths.rc_file.display())
                    )
                }
            ),
            format!(
                "托管激活区块：{}",
                if activation_removed {
                    crate::t!(
                        format!("removed from {}", snapshot.paths.rc_file.display()),
                        format!("已从 {} 移除", snapshot.paths.rc_file.display())
                    )
                } else {
                    crate::t!(
                        format!("not present in {}", snapshot.paths.rc_file.display()),
                        format!("{} 中不存在", snapshot.paths.rc_file.display())
                    )
                }
            )
        )
    );
    println!("{}", crate::t!("Next step: reload your shell or restart it to drop any already-loaded completion definitions.".to_string(), "下一步：重新加载或重启 Shell，以清除已加载的补全定义。".to_string()));

    Ok(())
}

fn completion_status(selection: ManagedShellSelection) -> Result<StatusSnapshot, AppError> {
    let (shell, shell_message) = resolve_managed_shell(selection)?;
    let home = require_home_dir()?;
    let paths = completion_paths(shell, &home);
    let rc_content = read_optional_text_file(&paths.rc_file)?;
    let activation_managed = managed_block_range(&rc_content).is_some()
        && paths
            .activation_file
            .as_ref()
            .is_none_or(|path| path.is_file());
    let completion_file_exists = paths.completion_file.exists();

    Ok(StatusSnapshot {
        shell,
        shell_message,
        rc_file_exists: paths.rc_file.exists(),
        completion_file_exists,
        activation_managed,
        reload_recommended: completion_file_exists && activation_managed,
        next_step: next_step_for_status(shell, &paths, completion_file_exists, activation_managed),
        paths,
    })
}

fn next_step_for_status(
    shell: ManagedShell,
    paths: &CompletionPaths,
    completion_file_exists: bool,
    activation_managed: bool,
) -> String {
    if !completion_file_exists {
        return crate::t!(format!("Run `{COMMAND_NAME} completions install --shell {}` to install the completion file.",
            shell.as_str()
        ), format!("运行 `{COMMAND_NAME} completions install --shell {}` 安装补全文件。",
            shell.as_str()
        ));
    }

    if !activation_managed {
        return crate::t!(format!("Run `{COMMAND_NAME} completions install --shell {} --activate` to add a managed activation block to {}.",
            shell.as_str(),
            paths.rc_file.display()
        ), format!("运行 `{COMMAND_NAME} completions install --shell {} --activate`，将托管激活区块添加到 {}。",
            shell.as_str(),
            paths.rc_file.display()
        ));
    }

    crate::t!(
        format!(
            "Reload your shell or run `{}`.",
            reload_command(shell, paths)
        ),
        format!("重新加载 Shell 或运行 `{}`。", reload_command(shell, paths))
    )
}

fn resolve_managed_shell(
    selection: ManagedShellSelection,
) -> Result<(ManagedShell, String), AppError> {
    match selection {
        ManagedShellSelection::Bash => Ok((
            ManagedShell::Bash,
            crate::t!("Selected shell: bash", "已选择 Shell：bash").to_string(),
        )),
        ManagedShellSelection::Zsh => Ok((
            ManagedShell::Zsh,
            crate::t!("Selected shell: zsh", "已选择 Shell：zsh").to_string(),
        )),
        ManagedShellSelection::Auto => detect_shell_from_env(),
    }
}

fn detect_shell_from_env() -> Result<(ManagedShell, String), AppError> {
    let shell_env = env::var("SHELL").ok();
    let shell_name = shell_env
        .as_deref()
        .and_then(|value| Path::new(value).file_name())
        .and_then(|value| value.to_str());

    match shell_name {
        Some("bash") => Ok((
            ManagedShell::Bash,
            crate::t!(format!("Detected shell: bash{}",
                shell_env
                    .as_deref()
                    .map(|value| crate::t!(format!(" (from SHELL={value})"), format!("（来自 SHELL={value}）")))
                    .unwrap_or_default()
            ), format!("检测到 Shell：bash{}",
                shell_env
                    .as_deref()
                    .map(|value| crate::t!(format!(" (from SHELL={value})"), format!("（来自 SHELL={value}）")))
                    .unwrap_or_default()
            )),
        )),
        Some("zsh") => Ok((
            ManagedShell::Zsh,
            crate::t!(format!("Detected shell: zsh{}",
                shell_env
                    .as_deref()
                    .map(|value| crate::t!(format!(" (from SHELL={value})"), format!("（来自 SHELL={value}）")))
                    .unwrap_or_default()
            ), format!("检测到 Shell：zsh{}",
                shell_env
                    .as_deref()
                    .map(|value| crate::t!(format!(" (from SHELL={value})"), format!("（来自 SHELL={value}）")))
                    .unwrap_or_default()
            )),
        )),
        Some(other) => Err(AppError::Message(crate::t!(format!("Automatic completion lifecycle currently supports only bash and zsh. Detected SHELL={other}. Re-run with `--shell bash` or `--shell zsh`, or use raw generation via `{COMMAND_NAME} completions <shell>`."
        ), format!("自动补全生命周期目前仅支持 bash 和 zsh。检测到 SHELL={other}。请使用 `--shell bash` 或 `--shell zsh` 重新运行，或通过 `{COMMAND_NAME} completions <shell>` 直接生成补全。"
        )))),
        None => Err(AppError::Message(crate::t!(format!("Could not detect a supported shell from SHELL. Re-run with `--shell bash` or `--shell zsh`, or use raw generation via `{COMMAND_NAME} completions <shell>`."
        ), format!("无法从 SHELL 检测到受支持的 Shell。请使用 `--shell bash` 或 `--shell zsh` 重新运行，或通过 `{COMMAND_NAME} completions <shell>` 直接生成补全。"
        )))),
    }
}

fn require_home_dir() -> Result<PathBuf, AppError> {
    home_dir().ok_or_else(|| {
        AppError::Config(
            crate::t!(
                "Could not determine the user home directory",
                "无法获取用户主目录"
            )
            .to_string(),
        )
    })
}

fn completion_paths(shell: ManagedShell, home: &Path) -> CompletionPaths {
    match shell {
        ManagedShell::Bash => CompletionPaths {
            completion_file: home
                .join(".local/share/bash-completion/completions")
                .join(COMMAND_NAME),
            completion_dir: home.join(".local/share/bash-completion/completions"),
            rc_file: home.join(".bashrc"),
            activation_file: None,
        },
        ManagedShell::Zsh => CompletionPaths {
            completion_file: home
                .join(".local/share/zsh/site-functions")
                .join(format!("_{COMMAND_NAME}")),
            completion_dir: home.join(".local/share/zsh/site-functions"),
            rc_file: home.join(".zshrc"),
            activation_file: Some(home.join(".local/share/cc-switch-tui/shell/activate.zsh")),
        },
    }
}

fn generated_completion_script(shell: ManagedShell) -> Result<String, AppError> {
    let mut buffer = Vec::new();
    crate::cli::generate_completions_to(shell.generator_shell(), &mut buffer);
    String::from_utf8(buffer).map_err(|err| {
        AppError::Message(crate::t!(
            format!("Failed to decode generated completions: {err}"),
            format!("解码生成的补全内容失败：{err}")
        ))
    })
}

fn upsert_activation_block(
    shell: ManagedShell,
    paths: &CompletionPaths,
) -> Result<ActivationChange, AppError> {
    let existing = read_optional_text_file(&paths.rc_file)?;
    validate_activation_block(&existing)?;
    let (stripped, had_block) = remove_managed_block(&existing);
    let block = activation_block(shell);
    let updated = append_block(&stripped, &block);

    if updated != existing {
        write_text_file(&paths.rc_file, &updated)?;
    }

    Ok(match (had_block, updated == existing) {
        (false, _) => ActivationChange::Added,
        (true, true) => ActivationChange::Unchanged,
        (true, false) => ActivationChange::Updated,
    })
}

fn remove_activation_block(paths: &CompletionPaths) -> Result<bool, AppError> {
    let existing = read_optional_text_file(&paths.rc_file)?;
    let (updated, had_block) = remove_managed_block(&existing);

    if had_block && updated != existing {
        write_text_file(&paths.rc_file, &updated)?;
    }

    Ok(had_block)
}

fn read_optional_text_file(path: &Path) -> Result<String, AppError> {
    match fs::read_to_string(path) {
        Ok(content) => Ok(content),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(String::new()),
        Err(err) => Err(AppError::io(path, err)),
    }
}

fn managed_block_range(content: &str) -> Option<(usize, usize)> {
    let mut offset = 0;
    let mut start = None;
    for line in content.split_inclusive('\n') {
        if line.trim() == MANAGED_BLOCK_START && start.is_none() {
            start = Some(offset);
        } else if line.trim() == MANAGED_BLOCK_END {
            if let Some(start) = start {
                return Some((start, offset + line.len()));
            }
        }
        offset += line.len();
    }
    None
}

fn remove_managed_block(content: &str) -> (String, bool) {
    let Some((start, end)) = managed_block_range(content) else {
        return (content.to_string(), false);
    };

    let mut updated = String::with_capacity(content.len());
    updated.push_str(&content[..start]);
    updated.push_str(&content[end..]);

    (updated, true)
}

fn validate_activation_block(content: &str) -> Result<(), AppError> {
    let starts = content
        .lines()
        .filter(|line| line.trim() == MANAGED_BLOCK_START)
        .count();
    let ends = content
        .lines()
        .filter(|line| line.trim() == MANAGED_BLOCK_END)
        .count();
    if (starts != 0 || ends != 0)
        && (starts != 1 || ends != 1 || managed_block_range(content).is_none())
    {
        return Err(AppError::InvalidInput(
            crate::t!("Malformed cc-switch-tui activation markers; repair them before retrying. No shell configuration was removed.", "cc-switch-tui 激活标记格式错误，请修复后重试。未移除任何 Shell 配置。").into(),
        ));
    }
    if let Some((start, end)) = managed_block_range(content) {
        if content[start..end].lines().any(|line| {
            let line = line.trim();
            (line.starts_with("# >>> ") || line.starts_with("# <<< "))
                && line != MANAGED_BLOCK_START
                && line != MANAGED_BLOCK_END
        }) {
            return Err(AppError::InvalidInput(
                crate::t!("Nested shell activation blocks detected. Move the other manager's block outside the cc-switch-tui block before retrying; no shell configuration was removed.", "检测到嵌套的 Shell 激活区块。请将其他管理器的区块移到 cc-switch-tui 区块之外后重试；未移除任何 Shell 配置。").into(),
            ));
        }
    }
    Ok(())
}

fn append_block(content: &str, block: &str) -> String {
    let mut updated = content.to_string();
    if !updated.is_empty() && !updated.ends_with('\n') {
        updated.push('\n');
    }
    updated.push_str(block);
    if !updated.ends_with('\n') {
        updated.push('\n');
    }
    updated
}

fn activation_block(shell: ManagedShell) -> String {
    match shell {
        ManagedShell::Bash => format!(
            "{MANAGED_BLOCK_START}\nif [ -f \"$HOME/.local/share/bash-completion/completions/{COMMAND_NAME}\" ]; then\n  . \"$HOME/.local/share/bash-completion/completions/{COMMAND_NAME}\"\nfi\n{MANAGED_BLOCK_END}\n"
        ),
        ManagedShell::Zsh => format!(
            "{MANAGED_BLOCK_START}\nif [ -f \"$HOME/.local/share/cc-switch-tui/shell/activate.zsh\" ]; then\n  . \"$HOME/.local/share/cc-switch-tui/shell/activate.zsh\"\nfi\n{MANAGED_BLOCK_END}\n"
        ),
    }
}

fn zsh_activation_script() -> String {
    format!(
        r#"() {{
  local completion_dir="$HOME/.local/share/zsh/site-functions"
  if (( ! ${{fpath[(Ie)$completion_dir]}} )); then
    fpath=("$completion_dir" "${{fpath[@]}}")
  fi
  if (( $+functions[compdef] )); then
    autoload -Uz _{COMMAND_NAME}
    compdef _{COMMAND_NAME} {COMMAND_NAME}
  else
    autoload -Uz compinit
    compinit -d /dev/null -D
  fi
}}
"#
    )
}

fn invalidate_generated_zsh_dumps(home: &Path) {
    let Ok(entries) = fs::read_dir(home) else {
        return;
    };
    for entry in entries.flatten() {
        if !entry
            .file_name()
            .to_string_lossy()
            .starts_with(".zcompdump")
        {
            continue;
        }
        let Ok(metadata) = fs::symlink_metadata(entry.path()) else {
            continue;
        };
        if !metadata.is_file() || metadata.len() > 4 * 1024 * 1024 {
            continue;
        }
        let Ok(content) = fs::read_to_string(entry.path()) else {
            continue;
        };
        // Only zsh's generated cache, not arbitrary user shell configuration.
        if content
            .lines()
            .next()
            .is_some_and(|line| line.starts_with("#files:") && line.contains("version:"))
        {
            if let Err(error) = fs::remove_file(entry.path()) {
                eprintln!("{}", crate::t!(format!("Could not refresh zsh completion cache {}: {error}; rerun compinit after reloading the shell.", entry.path().display()), format!("无法刷新 zsh 补全缓存 {}：{error}；重新加载 Shell 后请再次运行 compinit。", entry.path().display())));
            }
        }
    }
}

fn reload_command(shell: ManagedShell, paths: &CompletionPaths) -> String {
    match shell {
        ManagedShell::Bash | ManagedShell::Zsh => format!("source {}", paths.rc_file.display()),
    }
}

impl ManagedShell {
    fn as_str(self) -> &'static str {
        match self {
            Self::Bash => "bash",
            Self::Zsh => "zsh",
        }
    }

    fn generator_shell(self) -> Shell {
        match self {
            Self::Bash => Shell::Bash,
            Self::Zsh => Shell::Zsh,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{lock_test_home_and_settings, set_test_home_override};
    use serial_test::serial;
    use std::ffi::OsString;

    struct ShellEnvGuard {
        original: Option<OsString>,
    }

    impl ShellEnvGuard {
        fn set(value: Option<&str>) -> Self {
            let original = env::var_os("SHELL");
            match value {
                Some(value) => unsafe { env::set_var("SHELL", value) },
                None => unsafe { env::remove_var("SHELL") },
            }
            Self { original }
        }
    }

    impl Drop for ShellEnvGuard {
        fn drop(&mut self) {
            match self.original.as_ref() {
                Some(value) => unsafe { env::set_var("SHELL", value) },
                None => unsafe { env::remove_var("SHELL") },
            }
        }
    }

    struct TestHomeGuard {
        _lock: crate::test_support::TestHomeSettingsLock,
        old_shell: ShellEnvGuard,
    }

    impl TestHomeGuard {
        fn new(home: &Path, shell: Option<&str>) -> Self {
            let lock = lock_test_home_and_settings();
            set_test_home_override(Some(home));
            let old_shell = ShellEnvGuard::set(shell);
            Self {
                _lock: lock,
                old_shell,
            }
        }
    }

    impl Drop for TestHomeGuard {
        fn drop(&mut self) {
            let _ = &self.old_shell;
            set_test_home_override(None);
        }
    }

    fn marker_count(content: &str) -> usize {
        content.matches(MANAGED_BLOCK_START).count()
    }

    #[test]
    fn explicit_shell_messages_follow_language_without_changing_shell() {
        for (language, expected) in [
            (crate::i18n::Language::English, "Selected shell: bash"),
            (crate::i18n::Language::Chinese, "已选择 Shell：bash"),
        ] {
            let _lang = crate::i18n::use_test_language(language);
            let (shell, message) = resolve_managed_shell(ManagedShellSelection::Bash).unwrap();
            assert_eq!(shell, ManagedShell::Bash);
            assert_eq!(message, expected);
        }
    }

    #[test]
    #[serial(home_settings)]
    fn detects_supported_shell_from_env() {
        let _guard = ShellEnvGuard::set(Some("/bin/bash"));
        let (shell, message) =
            resolve_managed_shell(ManagedShellSelection::Auto).expect("bash should resolve");
        assert_eq!(shell, ManagedShell::Bash);
        assert!(message.contains("Detected shell: bash"));
    }

    #[test]
    #[serial(home_settings)]
    fn auto_shell_detection_rejects_unsupported_shell() {
        let _guard = ShellEnvGuard::set(Some("/usr/bin/fish"));
        let err = resolve_managed_shell(ManagedShellSelection::Auto)
            .expect_err("fish should not be supported for managed lifecycle");
        assert!(err.to_string().contains("only bash and zsh"));
    }

    #[test]
    #[serial(home_settings)]
    fn auto_shell_detection_requires_shell_env() {
        let _guard = ShellEnvGuard::set(None);
        let err = resolve_managed_shell(ManagedShellSelection::Auto)
            .expect_err("missing SHELL should fail");
        assert!(err.to_string().contains("Could not detect"));
    }

    #[test]
    fn calculates_bash_and_zsh_completion_paths_under_home_override() {
        let home = PathBuf::from("/tmp/cc-switch-tui-home");

        let bash = completion_paths(ManagedShell::Bash, &home);
        assert_eq!(
            bash.completion_file,
            home.join(".local/share/bash-completion/completions/cc-switch-tui")
        );
        assert_eq!(bash.rc_file, home.join(".bashrc"));

        let zsh = completion_paths(ManagedShell::Zsh, &home);
        assert_eq!(
            zsh.completion_file,
            home.join(".local/share/zsh/site-functions/_cc-switch-tui")
        );
        assert_eq!(zsh.rc_file, home.join(".zshrc"));
    }

    #[test]
    #[serial(home_settings)]
    fn install_with_activate_creates_completion_file_and_managed_bash_block() {
        let temp = tempfile::tempdir().expect("create temp home");
        let _guard = TestHomeGuard::new(temp.path(), Some("/bin/bash"));

        execute_install(CompletionsInstallCommand {
            shell: ManagedShellSelection::Auto,
            activate: true,
        })
        .expect("install should succeed");

        let paths = completion_paths(ManagedShell::Bash, temp.path());
        let script = fs::read_to_string(&paths.completion_file).expect("read bash completion");
        let rc = fs::read_to_string(&paths.rc_file).expect("read bash rc");

        assert_eq!(
            script,
            generated_completion_script(ManagedShell::Bash)
                .expect("generate expected bash completion")
        );
        assert_eq!(marker_count(&rc), 1);
        assert!(rc.contains(". \"$HOME/.local/share/bash-completion/completions/cc-switch-tui\""));

        #[cfg(unix)]
        {
            let output = std::process::Command::new("/bin/bash")
                .env_clear()
                .env("HOME", temp.path())
                .args([
                    "--noprofile",
                    "--norc",
                    "-c",
                    ". \"$1\" && complete -p cc-switch-tui",
                    "completion-test",
                ])
                .arg(&paths.rc_file)
                .output()
                .expect("load installed completion in isolated bash");
            assert!(
                output.status.success(),
                "installed completion did not register: stdout={} stderr={}",
                String::from_utf8_lossy(&output.stdout),
                String::from_utf8_lossy(&output.stderr)
            );
        }
    }

    #[test]
    #[serial(home_settings)]
    fn activate_is_idempotent_for_bash() {
        let temp = tempfile::tempdir().expect("create temp home");
        let _guard = TestHomeGuard::new(temp.path(), Some("/bin/bash"));

        execute_install(CompletionsInstallCommand {
            shell: ManagedShellSelection::Auto,
            activate: true,
        })
        .expect("first install should succeed");
        execute_install(CompletionsInstallCommand {
            shell: ManagedShellSelection::Auto,
            activate: true,
        })
        .expect("second install should succeed");

        let paths = completion_paths(ManagedShell::Bash, temp.path());
        let rc = fs::read_to_string(&paths.rc_file).expect("read bash rc");
        assert_eq!(marker_count(&rc), 1);
    }

    #[test]
    #[serial(home_settings)]
    fn uninstall_removes_only_managed_block_and_keeps_surrounding_bash_content() {
        let temp = tempfile::tempdir().expect("create temp home");
        let _guard = TestHomeGuard::new(temp.path(), Some("/bin/bash"));
        let paths = completion_paths(ManagedShell::Bash, temp.path());
        write_text_file(
            &paths.rc_file,
            "export PATH=\"$HOME/.local/bin:$PATH\"\n\n# >>> cc-switch-tui completions >>>\nlegacy\n# <<< cc-switch-tui completions <<<\n\nalias ll='ls -al'\n",
        )
        .expect("write bash rc");

        execute_uninstall(CompletionLifecycleCommand {
            shell: ManagedShellSelection::Auto,
        })
        .expect("uninstall should succeed");

        let rc = fs::read_to_string(&paths.rc_file).expect("read bash rc");
        assert!(!rc.contains(MANAGED_BLOCK_START));
        assert!(rc.contains("export PATH=\"$HOME/.local/bin:$PATH\""));
        assert!(rc.contains("alias ll='ls -al'"));
    }

    #[test]
    #[serial(home_settings)]
    fn zsh_activate_keeps_existing_compinit_and_sources_owned_helper() {
        let temp = tempfile::tempdir().expect("create temp home");
        let _guard = TestHomeGuard::new(temp.path(), Some("/bin/zsh"));
        let paths = completion_paths(ManagedShell::Zsh, temp.path());
        write_text_file(
            &paths.rc_file,
            "export PATH=\"$HOME/.local/bin:$PATH\"\nautoload -Uz compinit\ncompinit\n",
        )
        .expect("seed zshrc");

        execute_install(CompletionsInstallCommand {
            shell: ManagedShellSelection::Auto,
            activate: true,
        })
        .expect("install should succeed");

        let rc = fs::read_to_string(&paths.rc_file).expect("read zshrc");
        let block_pos = rc.find(MANAGED_BLOCK_START).expect("managed block exists");
        let compinit_pos = rc.find("autoload -Uz compinit").expect("compinit exists");
        assert!(block_pos > compinit_pos);
        assert!(rc[block_pos..].contains("cc-switch-tui/shell/activate.zsh"));
        assert!(!rc[block_pos..].contains("compinit"));
        assert!(paths.activation_file.as_ref().unwrap().is_file());
    }

    #[test]
    #[serial(home_settings)]
    fn zsh_activate_bootstraps_compinit_when_missing() {
        let temp = tempfile::tempdir().expect("create temp home");
        let _guard = TestHomeGuard::new(temp.path(), Some("/bin/zsh"));

        execute_install(CompletionsInstallCommand {
            shell: ManagedShellSelection::Auto,
            activate: true,
        })
        .expect("install should succeed");

        let paths = completion_paths(ManagedShell::Zsh, temp.path());
        let rc = fs::read_to_string(&paths.rc_file).expect("read zshrc");
        assert!(rc.contains("cc-switch-tui/shell/activate.zsh"));
        assert!(!rc.contains("compinit"));
        let helper = fs::read_to_string(paths.activation_file.unwrap()).unwrap();
        assert!(helper.contains("autoload -Uz compinit"));
        assert!(helper.contains("    compinit -d /dev/null -D\n"));
    }

    #[test]
    #[serial(home_settings)]
    fn status_reports_missing_activation_when_install_did_not_edit_rc() {
        let temp = tempfile::tempdir().expect("create temp home");
        let _guard = TestHomeGuard::new(temp.path(), Some("/bin/bash"));

        execute_install(CompletionsInstallCommand {
            shell: ManagedShellSelection::Auto,
            activate: false,
        })
        .expect("install should succeed");

        let snapshot = completion_status(ManagedShellSelection::Auto).expect("status");
        assert!(snapshot.completion_file_exists);
        assert!(!snapshot.activation_managed);
        assert!(snapshot.next_step.contains("--activate"));
    }
}
