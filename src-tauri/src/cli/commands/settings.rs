use clap::{Subcommand, ValueEnum};
use serde_json::json;

use crate::app_config::AppType;
use crate::cli::i18n::{self, Language};
use crate::cli::ui::{highlight, info, success, to_json, warning};
use crate::error::AppError;

#[derive(Subcommand, Debug, Clone)]
pub enum SettingsCommand {
    /// Show persisted cc-switch-tui settings
    #[command(about = crate::t!("Show persisted cc-switch-tui settings", "显示已保存的 cc-switch-tui 设置"), long_about = crate::t!("Show persisted cc-switch-tui settings", "显示已保存的 cc-switch-tui 设置"))]
    Show {
        /// Print machine-readable JSON
        #[arg(help = crate::t!("Print machine-readable JSON", "输出机器可读的 JSON"), long_help = crate::t!("Print machine-readable JSON", "输出机器可读的 JSON"))]
        #[arg(long)]
        json: bool,
    },

    /// Get or set the TUI language
    #[command(about = crate::t!("Get or set the TUI language", "查看或设置 TUI 语言"), long_about = crate::t!("Get or set the TUI language", "查看或设置 TUI 语言"))]
    Language {
        /// Language to persist (en|zh)
        #[arg(help = crate::t!("Language to persist (en|zh)", "要保存的语言（en|zh）"), long_help = crate::t!("Language to persist (en|zh)", "要保存的语言（en|zh）"))]
        #[arg(value_enum)]
        language: Option<LanguageArg>,
    },

    /// Manage visible apps shown in the TUI
    #[command(about = crate::t!("Manage visible apps shown in the TUI", "管理 TUI 中的可见应用"), long_about = crate::t!("Manage visible apps shown in the TUI", "管理 TUI 中的可见应用"))]
    #[command(name = "visible-apps", subcommand)]
    VisibleApps(VisibleAppsCommand),

    /// Show, skip, or require Claude onboarding
    #[command(about = crate::t!("Show, skip, or require Claude onboarding", "查看、跳过或要求 Claude 首次使用引导"), long_about = crate::t!("Show, skip, or require Claude onboarding", "查看、跳过或要求 Claude 首次使用引导"))]
    #[command(name = "claude-onboarding", subcommand)]
    ClaudeOnboarding(ClaudeOnboardingCommand),

    /// Show, enable, or disable Claude plugin integration
    #[command(about = crate::t!("Show, enable, or disable Claude plugin integration", "查看、启用或禁用 Claude 插件集成"), long_about = crate::t!("Show, enable, or disable Claude plugin integration", "查看、启用或禁用 Claude 插件集成"))]
    #[command(name = "claude-plugin", subcommand)]
    ClaudePlugin(ClaudePluginCommand),

    /// Manage Codex official login preservation for direct provider switches
    #[command(about = crate::t!("Manage Codex official login preservation for direct provider switches", "管理直连切换供应商时的 Codex 官方登录保留设置"), long_about = crate::t!("Manage Codex official login preservation for direct provider switches", "管理直连切换供应商时的 Codex 官方登录保留设置"))]
    #[command(name = "codex-auth-preservation", subcommand)]
    CodexAuthPreservation(CodexAuthPreservationCommand),

    /// Manage unified Codex session history
    #[command(about = crate::t!("Manage unified Codex session history", "管理统一 Codex 会话历史"), long_about = crate::t!("Manage unified Codex session history", "管理统一 Codex 会话历史"))]
    #[command(name = "codex-history", subcommand)]
    CodexHistory(CodexHistoryCommand),

    /// Manage the persistent global outbound proxy
    #[command(about = crate::t!("Manage the persistent global outbound proxy", "管理持久化的全局出站代理"), long_about = crate::t!("Manage the persistent global outbound proxy", "管理持久化的全局出站代理"))]
    #[command(name = "outbound-proxy", subcommand)]
    OutboundProxy(OutboundProxyCommand),
}

#[derive(ValueEnum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum LanguageArg {
    En,
    Zh,
}

impl From<LanguageArg> for Language {
    fn from(value: LanguageArg) -> Self {
        match value {
            LanguageArg::En => Language::English,
            LanguageArg::Zh => Language::Chinese,
        }
    }
}

#[derive(Subcommand, Debug, Clone)]
pub enum VisibleAppsCommand {
    /// Show visible app settings
    #[command(about = crate::t!("Show visible app settings", "显示可见应用设置"), long_about = crate::t!("Show visible app settings", "显示可见应用设置"))]
    Show {
        /// Print machine-readable JSON
        #[arg(help = crate::t!("Print machine-readable JSON", "输出机器可读的 JSON"), long_help = crate::t!("Print machine-readable JSON", "输出机器可读的 JSON"))]
        #[arg(long)]
        json: bool,
    },

    /// Set visible apps mode
    #[command(about = crate::t!("Set visible apps mode", "设置可见应用模式"), long_about = crate::t!("Set visible apps mode", "设置可见应用模式"))]
    Mode {
        /// Mode to persist (auto|manual)
        #[arg(help = crate::t!("Mode to persist (auto|manual)", "要保存的模式（auto|manual）"), long_help = crate::t!("Mode to persist (auto|manual)", "要保存的模式（auto|manual）"))]
        #[arg(value_enum)]
        mode: VisibleAppsModeArg,
    },

    /// Enable one app and switch visibility to manual mode
    #[command(about = crate::t!("Enable one app and switch visibility to manual mode", "显示一个应用，并切换为手动可见性模式"), long_about = crate::t!("Enable one app and switch visibility to manual mode", "显示一个应用，并切换为手动可见性模式"))]
    Enable {
        /// App to show
        #[arg(help = crate::t!("App to show", "要显示的应用"), long_help = crate::t!("App to show", "要显示的应用"))]
        #[arg(value_enum)]
        app: AppType,
    },

    /// Disable one app and switch visibility to manual mode
    #[command(about = crate::t!("Disable one app and switch visibility to manual mode", "隐藏一个应用，并切换为手动可见性模式"), long_about = crate::t!("Disable one app and switch visibility to manual mode", "隐藏一个应用，并切换为手动可见性模式"))]
    Disable {
        /// App to hide
        #[arg(help = crate::t!("App to hide", "要隐藏的应用"), long_help = crate::t!("App to hide", "要隐藏的应用"))]
        #[arg(value_enum)]
        app: AppType,
    },

    /// Replace the visible app list and switch visibility to manual mode
    #[command(about = crate::t!("Replace the visible app list and switch visibility to manual mode", "替换可见应用列表，并切换为手动模式"), long_about = crate::t!("Replace the visible app list and switch visibility to manual mode", "替换可见应用列表，并切换为手动模式"))]
    Set {
        /// Apps to show; at least one app is required
        #[arg(help = crate::t!("Apps to show; at least one app is required", "要显示的应用；至少需要一个"), long_help = crate::t!("Apps to show; at least one app is required", "要显示的应用；至少需要一个"))]
        #[arg(value_enum, required = true)]
        apps: Vec<AppType>,
    },
}

#[derive(ValueEnum, Debug, Clone, Copy, PartialEq, Eq)]
pub enum VisibleAppsModeArg {
    Auto,
    Manual,
}

impl From<VisibleAppsModeArg> for crate::settings::VisibleAppsMode {
    fn from(value: VisibleAppsModeArg) -> Self {
        match value {
            VisibleAppsModeArg::Auto => crate::settings::VisibleAppsMode::Auto,
            VisibleAppsModeArg::Manual => crate::settings::VisibleAppsMode::Manual,
        }
    }
}

#[derive(Subcommand, Debug, Clone)]
pub enum ClaudeOnboardingCommand {
    /// Show current onboarding skip setting
    #[command(about = crate::t!("Show current onboarding skip setting", "显示当前首次使用引导跳过设置"), long_about = crate::t!("Show current onboarding skip setting", "显示当前首次使用引导跳过设置"))]
    Show,
    /// Mark Claude onboarding as completed and skip the first-run prompt
    #[command(about = crate::t!("Mark Claude onboarding as completed and skip the first-run prompt", "将 Claude 首次使用引导标为完成，并跳过首次运行提示"), long_about = crate::t!("Mark Claude onboarding as completed and skip the first-run prompt", "将 Claude 首次使用引导标为完成，并跳过首次运行提示"))]
    Skip,
    /// Clear the completed marker so Claude onboarding can run again
    #[command(about = crate::t!("Clear the completed marker so Claude onboarding can run again", "清除完成标记，让 Claude 重新显示首次使用引导"), long_about = crate::t!("Clear the completed marker so Claude onboarding can run again", "清除完成标记，让 Claude 重新显示首次使用引导"))]
    Require,
}

#[derive(Subcommand, Debug, Clone)]
pub enum ClaudePluginCommand {
    /// Show current Claude plugin integration setting
    #[command(about = crate::t!("Show current Claude plugin integration setting", "显示当前 Claude 插件集成设置"), long_about = crate::t!("Show current Claude plugin integration setting", "显示当前 Claude 插件集成设置"))]
    Show,
    /// Enable Claude plugin integration and sync current provider state
    #[command(about = crate::t!("Enable Claude plugin integration and sync current provider state", "启用 Claude 插件集成，并同步当前供应商状态"), long_about = crate::t!("Enable Claude plugin integration and sync current provider state", "启用 Claude 插件集成，并同步当前供应商状态"))]
    Enable,
    /// Disable Claude plugin integration and sync current provider state
    #[command(about = crate::t!("Disable Claude plugin integration and sync current provider state", "禁用 Claude 插件集成，并同步当前供应商状态"), long_about = crate::t!("Disable Claude plugin integration and sync current provider state", "禁用 Claude 插件集成，并同步当前供应商状态"))]
    Disable,
}

#[derive(Subcommand, Debug, Clone)]
pub enum CodexAuthPreservationCommand {
    /// Show whether direct third-party switches preserve the Codex official login
    #[command(about = crate::t!("Show whether direct third-party switches preserve the Codex official login", "显示直连切换到第三方时是否保留 Codex 官方登录"), long_about = crate::t!("Show whether direct third-party switches preserve the Codex official login", "显示直连切换到第三方时是否保留 Codex 官方登录"))]
    Show {
        /// Print machine-readable JSON
        #[arg(help = crate::t!("Print machine-readable JSON", "输出机器可读的 JSON"), long_help = crate::t!("Print machine-readable JSON", "输出机器可读的 JSON"))]
        #[arg(long)]
        json: bool,
    },
    /// Preserve the Codex official login on future direct third-party switches
    #[command(about = crate::t!("Preserve the Codex official login on future direct third-party switches", "之后直连切换到第三方时保留 Codex 官方登录"), long_about = crate::t!("Preserve the Codex official login on future direct third-party switches", "之后直连切换到第三方时保留 Codex 官方登录"))]
    Enable,
    /// Replace the Codex official login on future direct third-party switches
    #[command(about = crate::t!("Replace the Codex official login on future direct third-party switches", "之后直连切换到第三方时替换 Codex 官方登录"), long_about = crate::t!("Replace the Codex official login on future direct third-party switches", "之后直连切换到第三方时替换 Codex 官方登录"))]
    Disable,
}

#[derive(Subcommand, Debug, Clone)]
pub enum CodexHistoryCommand {
    /// Show unified Codex session history setting
    #[command(about = crate::t!("Show unified Codex session history setting", "显示统一 Codex 会话历史设置"), long_about = crate::t!("Show unified Codex session history setting", "显示统一 Codex 会话历史设置"))]
    Show {
        /// Print machine-readable JSON
        #[arg(help = crate::t!("Print machine-readable JSON", "输出机器可读的 JSON"), long_help = crate::t!("Print machine-readable JSON", "输出机器可读的 JSON"))]
        #[arg(long)]
        json: bool,
    },
    /// Enable unified Codex session history
    #[command(about = crate::t!("Enable unified Codex session history", "启用统一 Codex 会话历史"), long_about = crate::t!("Enable unified Codex session history", "启用统一 Codex 会话历史"))]
    Enable {
        /// Also migrate existing official Codex sessions into the shared history bucket
        #[arg(help = crate::t!("Also migrate existing official Codex sessions into the shared history bucket", "同时将已有 Codex 官方会话迁入共享历史目录"), long_help = crate::t!("Also migrate existing official Codex sessions into the shared history bucket", "同时将已有 Codex 官方会话迁入共享历史目录"))]
        #[arg(long)]
        migrate_existing: bool,
    },
    /// Disable unified Codex session history
    #[command(about = crate::t!("Disable unified Codex session history", "禁用统一 Codex 会话历史"), long_about = crate::t!("Disable unified Codex session history", "禁用统一 Codex 会话历史"))]
    Disable {
        /// Restore previously migrated official sessions from backups
        #[arg(help = crate::t!("Restore previously migrated official sessions from backups", "从备份恢复之前迁移的官方会话"), long_help = crate::t!("Restore previously migrated official sessions from backups", "从备份恢复之前迁移的官方会话"))]
        #[arg(long)]
        restore: bool,
    },
    /// Migrate existing official Codex sessions into the shared bucket
    #[command(about = crate::t!("Migrate existing official Codex sessions into the shared bucket", "将已有 Codex 官方会话迁入共享目录"), long_about = crate::t!("Migrate existing official Codex sessions into the shared bucket", "将已有 Codex 官方会话迁入共享目录"))]
    #[command(name = "migrate-existing")]
    MigrateExisting,
    /// Restore migrated official Codex sessions from backups
    #[command(about = crate::t!("Restore migrated official Codex sessions from backups", "从备份恢复已迁移的 Codex 官方会话"), long_about = crate::t!("Restore migrated official Codex sessions from backups", "从备份恢复已迁移的 Codex 官方会话"))]
    Restore,
}

#[derive(Subcommand, Clone)]
pub enum OutboundProxyCommand {
    /// Show the saved outbound proxy and effective source
    #[command(about = crate::t!("Show the saved outbound proxy and effective source", "显示已保存的出站代理及生效来源"), long_about = crate::t!("Show the saved outbound proxy and effective source", "显示已保存的出站代理及生效来源"))]
    Show {
        /// Print machine-readable JSON
        #[arg(help = crate::t!("Print machine-readable JSON", "输出机器可读的 JSON"), long_help = crate::t!("Print machine-readable JSON", "输出机器可读的 JSON"))]
        #[arg(long)]
        json: bool,
    },
    /// Save a global outbound proxy
    #[command(about = crate::t!("Save a global outbound proxy", "保存全局出站代理"), long_about = crate::t!("Save a global outbound proxy", "保存全局出站代理"))]
    Set {
        /// Proxy URL (http, https, socks5, or socks5h)
        #[arg(help = crate::t!("Proxy URL (http, https, socks5, or socks5h)", "代理 URL（http、https、socks5 或 socks5h）"), long_help = crate::t!("Proxy URL (http, https, socks5, or socks5h)", "代理 URL（http、https、socks5 或 socks5h）"))]
        url: String,
        /// Optional proxy username
        #[arg(help = crate::t!("Optional proxy username", "可选的代理用户名"), long_help = crate::t!("Optional proxy username", "可选的代理用户名"))]
        #[arg(long)]
        username: Option<String>,
        /// Optional proxy password
        #[arg(help = crate::t!("Optional proxy password", "可选的代理密码"), long_help = crate::t!("Optional proxy password", "可选的代理密码"))]
        #[arg(long)]
        password: Option<String>,
    },
    /// Clear the saved proxy and fall back to environment proxy variables
    #[command(about = crate::t!("Clear the saved proxy and fall back to environment proxy variables", "清除已保存的代理，回退到代理环境变量"), long_about = crate::t!("Clear the saved proxy and fall back to environment proxy variables", "清除已保存的代理，回退到代理环境变量"))]
    Clear,
}

impl std::fmt::Debug for OutboundProxyCommand {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Show { json } => formatter.debug_struct("Show").field("json", json).finish(),
            Self::Set {
                url,
                username,
                password,
            } => formatter
                .debug_struct("Set")
                .field("url", &crate::proxy::http_client::mask_url(url))
                .field("username", &username.as_ref().map(|_| "***"))
                .field("password", &password.as_ref().map(|_| "***"))
                .finish(),
            Self::Clear => formatter.write_str("Clear"),
        }
    }
}

pub fn execute(cmd: SettingsCommand) -> Result<(), AppError> {
    match cmd {
        SettingsCommand::Show { json } => show_settings(json),
        SettingsCommand::Language { language } => language_cmd(language),
        SettingsCommand::VisibleApps(cmd) => visible_apps_cmd(cmd),
        SettingsCommand::ClaudeOnboarding(cmd) => claude_onboarding_cmd(cmd),
        SettingsCommand::ClaudePlugin(cmd) => claude_plugin_cmd(cmd),
        SettingsCommand::CodexAuthPreservation(cmd) => codex_auth_preservation_cmd(cmd),
        SettingsCommand::CodexHistory(cmd) => codex_history_cmd(cmd),
        SettingsCommand::OutboundProxy(cmd) => outbound_proxy_cmd(cmd),
    }
}

fn outbound_proxy_cmd(cmd: OutboundProxyCommand) -> Result<(), AppError> {
    match cmd {
        OutboundProxyCommand::Show { json } => show_outbound_proxy(json),
        OutboundProxyCommand::Set {
            url,
            username,
            password,
        } => set_outbound_proxy(url, username, password),
        OutboundProxyCommand::Clear => clear_outbound_proxy(),
    }
}

fn show_outbound_proxy(json_output: bool) -> Result<(), AppError> {
    let state = crate::AppState::try_new()?;
    let saved = crate::services::global_proxy::load(&state.db)?;
    let environment_variables = crate::services::global_proxy::configured_environment_variables();
    let effective_source = if saved.is_some() {
        "saved"
    } else if environment_variables.is_empty() {
        "direct"
    } else {
        "environment"
    };

    if json_output {
        let payload = json!({
            "configured": saved.is_some(),
            "url": saved.as_ref().map(|config| config.url.as_str()),
            "username": saved.as_ref().map(|config| config.username.as_str()),
            "password": saved.as_ref().map(|config| config.password.as_str()),
            "effectiveSource": effective_source,
            "environmentVariables": environment_variables,
        });
        println!(
            "{}",
            to_json(&payload).map_err(|error| AppError::Message(error.to_string()))?
        );
        return Ok(());
    }

    let effective_source = match effective_source {
        "saved" => crate::t!("saved", "已保存的配置"),
        "direct" => crate::t!("direct", "直连"),
        _ => crate::t!("environment", "环境变量"),
    };
    println!(
        "{}",
        highlight(crate::t!("Global Outbound Proxy", "全局出站代理"))
    );
    match saved {
        Some(config) => {
            println!("URL: {}", config.url);
            println!(
                "{}",
                crate::t!(
                    format!("Username: {}", config.username),
                    format!("用户名：{}", config.username)
                )
            );
            println!(
                "{}",
                crate::t!(
                    format!("Password: {}", config.password),
                    format!("密码：{}", config.password)
                )
            );
        }
        None => println!(
            "{}",
            crate::t!(
                format!("Saved proxy: (not set)"),
                format!("已保存的代理：（未设置）")
            )
        ),
    }
    println!(
        "{}",
        crate::t!(
            format!("Effective source: {effective_source}"),
            format!("生效来源：{effective_source}")
        )
    );
    if !environment_variables.is_empty() {
        println!(
            "{}",
            crate::t!(
                format!(
                    "Environment variables: {}",
                    environment_variables.join(", ")
                ),
                format!("环境变量：{}", environment_variables.join(", "))
            )
        );
    }
    Ok(())
}

fn set_outbound_proxy(
    url: String,
    username: Option<String>,
    password: Option<String>,
) -> Result<(), AppError> {
    let state = crate::AppState::try_new()?;
    let config = outbound_proxy_config(url, username, password)?;
    if config.to_full_url()?.is_empty() {
        return clear_outbound_proxy_with_state(&state);
    }
    let environment_variables = crate::services::global_proxy::configured_environment_variables();
    if !environment_variables.is_empty() {
        println!(
            "{}",
            warning(&crate::t!(format!("Environment proxy variables are set ({}). The saved outbound proxy takes precedence.",
                environment_variables.join(", ")
            ), format!("已设置代理环境变量（{}）；已保存的出站代理优先生效。",
                environment_variables.join(", ")
            )))
        );
    }

    let daemon_warning = crate::services::global_proxy::set(&state, &config)?;
    println!(
        "{}",
        success(crate::t!(
            "Global outbound proxy saved",
            "已保存全局出站代理"
        ))
    );
    print_daemon_reload_warning(daemon_warning);
    Ok(())
}

fn clear_outbound_proxy() -> Result<(), AppError> {
    let state = crate::AppState::try_new()?;
    clear_outbound_proxy_with_state(&state)
}

fn clear_outbound_proxy_with_state(state: &crate::AppState) -> Result<(), AppError> {
    let daemon_warning = crate::services::global_proxy::clear(state)?;
    println!(
        "{}",
        success(crate::t!(
            "Global outbound proxy cleared",
            "已清除全局出站代理"
        ))
    );
    let environment_variables = crate::services::global_proxy::configured_environment_variables();
    if !environment_variables.is_empty() {
        println!(
            "{}",
            info(&crate::t!(
                format!(
                    "Environment proxy variables remain active: {}",
                    environment_variables.join(", ")
                ),
                format!("代理环境变量仍在生效：{}", environment_variables.join(", "))
            ))
        );
    }
    print_daemon_reload_warning(daemon_warning);
    Ok(())
}

fn outbound_proxy_config(
    url: String,
    username: Option<String>,
    password: Option<String>,
) -> Result<crate::services::GlobalOutboundProxyConfig, AppError> {
    let mut config = crate::services::GlobalOutboundProxyConfig::from_full_url(&url)?;
    if let Some(username) = username {
        config.username = username;
    }
    if let Some(password) = password {
        config.password = password;
    }
    config.to_full_url()?;
    Ok(config)
}

fn print_daemon_reload_warning(message: Option<String>) {
    if let Some(message) = message {
        println!("{}", warning(&message));
    }
}

fn show_settings(json_output: bool) -> Result<(), AppError> {
    let settings = crate::settings::get_settings();
    if json_output {
        let payload = json!({
            "language": settings.language.as_deref().unwrap_or(Language::English.code()),
            "visibleApps": settings.visible_apps,
            "visibleAppsMode": settings.visible_apps_settings.mode,
            "skipClaudeOnboarding": settings.skip_claude_onboarding,
            "enableClaudePluginIntegration": settings.enable_claude_plugin_integration,
            "preserveCodexOfficialAuthOnSwitch": settings.preserve_codex_official_auth_on_switch,
            "unifyCodexSessionHistory": settings.unify_codex_session_history,
            "unifyCodexMigrateExisting": settings.unify_codex_migrate_existing.unwrap_or(false),
            "hasCodexHistoryUnifyBackup": crate::codex_history_migration::has_codex_official_history_unify_backup(),
            "openclawConfigDir": settings.openclaw_config_dir,
            "piConfigDir": settings.pi_config_dir,
            "preferredEditor": settings.preferred_editor,
        });
        println!(
            "{}",
            to_json(&payload).map_err(|err| AppError::Message(err.to_string()))?
        );
        return Ok(());
    }

    println!("{}", highlight(crate::t!("Settings", "设置")));
    println!(
        "{}",
        crate::t!(
            format!("Language: {}", i18n::current_language().code()),
            format!("语言：{}", i18n::current_language().code())
        )
    );
    print_visible_apps_summary();
    println!(
        "{}",
        crate::t!(
            format!(
                "Skip Claude onboarding: {}",
                yes_no(settings.skip_claude_onboarding)
            ),
            format!(
                "跳过 Claude 首次使用引导：{}",
                yes_no(settings.skip_claude_onboarding)
            )
        )
    );
    println!(
        "{}",
        crate::t!(
            format!(
                "Claude plugin integration: {}",
                yes_no(settings.enable_claude_plugin_integration)
            ),
            format!(
                "Claude 插件集成：{}",
                yes_no(settings.enable_claude_plugin_integration)
            )
        )
    );
    println!(
        "{}",
        crate::t!(
            format!(
                "Preserve Codex official login: {}",
                yes_no(settings.preserve_codex_official_auth_on_switch)
            ),
            format!(
                "保留 Codex 官方登录：{}",
                yes_no(settings.preserve_codex_official_auth_on_switch)
            )
        )
    );
    println!(
        "{}",
        crate::t!(
            format!(
                "Unified Codex session history: {}",
                yes_no(settings.unify_codex_session_history)
            ),
            format!(
                "统一 Codex 会话历史：{}",
                yes_no(settings.unify_codex_session_history)
            )
        )
    );
    println!(
        "{}",
        crate::t!(
            format!(
                "OpenClaw config dir: {}",
                settings
                    .openclaw_config_dir
                    .as_deref()
                    .unwrap_or("(default)")
            ),
            format!(
                "OpenClaw 配置目录：{}",
                settings
                    .openclaw_config_dir
                    .as_deref()
                    .unwrap_or("(default)")
            )
        )
    );
    println!(
        "{}",
        crate::t!(
            format!(
                "Pi config dir: {}",
                settings.pi_config_dir.as_deref().unwrap_or("(default)")
            ),
            format!(
                "Pi 配置目录：{}",
                settings.pi_config_dir.as_deref().unwrap_or("(default)")
            )
        )
    );
    println!(
        "{}",
        crate::t!(
            format!(
                "Preferred editor: {}",
                settings
                    .preferred_editor
                    .as_deref()
                    .unwrap_or(crate::t!("(not set)", "（未设置）"))
            ),
            format!(
                "首选编辑器：{}",
                settings
                    .preferred_editor
                    .as_deref()
                    .unwrap_or(crate::t!("(not set)", "（未设置）"))
            )
        )
    );
    Ok(())
}

fn language_cmd(language: Option<LanguageArg>) -> Result<(), AppError> {
    let Some(language) = language else {
        println!(
            "{}",
            crate::t!(
                format!("Language: {}", i18n::current_language().code()),
                format!("语言：{}", i18n::current_language().code())
            )
        );
        return Ok(());
    };

    let language = Language::from(language);
    i18n::set_language(language)?;
    println!(
        "{}",
        success(&crate::t!(
            format!("Language set to {}", language.display_name()),
            format!("语言已设为 {}", language.display_name())
        ))
    );
    Ok(())
}

fn visible_apps_cmd(cmd: VisibleAppsCommand) -> Result<(), AppError> {
    match cmd {
        VisibleAppsCommand::Show { json } => show_visible_apps(json),
        VisibleAppsCommand::Mode { mode } => set_visible_apps_mode(mode.into()),
        VisibleAppsCommand::Enable { app } => mutate_visible_app(app, true),
        VisibleAppsCommand::Disable { app } => mutate_visible_app(app, false),
        VisibleAppsCommand::Set { apps } => set_visible_apps_list(apps),
    }
}

fn show_visible_apps(json_output: bool) -> Result<(), AppError> {
    let settings = crate::settings::get_settings();
    if json_output {
        let payload = json!({
            "mode": settings.visible_apps_settings.mode,
            "apps": settings.visible_apps,
            "enabled": enabled_app_labels(&settings.visible_apps),
        });
        println!(
            "{}",
            to_json(&payload).map_err(|err| AppError::Message(err.to_string()))?
        );
        return Ok(());
    }

    print_visible_apps_summary();
    Ok(())
}

fn set_visible_apps_mode(mode: crate::settings::VisibleAppsMode) -> Result<(), AppError> {
    crate::settings::set_visible_apps_mode(mode)?;
    if mode == crate::settings::VisibleAppsMode::Auto {
        let detection = crate::services::visible_apps::detect_visible_app_installation();
        let outcome = crate::services::visible_apps::apply_startup_policy(&detection)?;
        for notice in outcome.notices {
            println!(
                "{}",
                info(&crate::services::visible_apps::notice_message(&notice))
            );
        }
    }

    println!(
        "{}",
        success(&crate::t!(
            format!("Visible apps mode set to {}", visible_apps_mode_label(mode)),
            format!("可见应用模式已设为 {}", visible_apps_mode_label(mode))
        ))
    );
    Ok(())
}

fn mutate_visible_app(app: AppType, enabled: bool) -> Result<(), AppError> {
    let mut visible_apps = crate::settings::get_visible_apps();
    visible_apps.set_enabled_for(&app, enabled);
    save_manual_visible_apps(visible_apps)?;
    println!(
        "{}",
        success(&format!(
            "{} {}",
            if enabled {
                crate::t!("Enabled", "已启用")
            } else {
                crate::t!("Disabled", "已禁用")
            },
            app.as_str()
        ))
    );
    Ok(())
}

fn set_visible_apps_list(apps: Vec<AppType>) -> Result<(), AppError> {
    let mut visible_apps = crate::settings::VisibleApps {
        claude: false,
        codex: false,
        gemini: false,
        grokbuild: false,
        agy: false,
        opencode: false,
        hermes: false,
        openclaw: false,
        pi: false,
    };
    for app in apps {
        visible_apps.set_enabled_for(&app, true);
    }
    save_manual_visible_apps(visible_apps)?;
    println!(
        "{}",
        success(crate::t!("Visible apps updated", "已更新可见应用"))
    );
    Ok(())
}

fn save_manual_visible_apps(visible_apps: crate::settings::VisibleApps) -> Result<(), AppError> {
    visible_apps.validate()?;
    let mut settings = crate::settings::get_settings();
    settings.visible_apps = visible_apps;
    settings.visible_apps_settings.mode = crate::settings::VisibleAppsMode::Manual;
    settings.visible_apps_settings.auto_prompt_decided = true;
    crate::settings::update_settings(settings)
}

fn claude_onboarding_cmd(cmd: ClaudeOnboardingCommand) -> Result<(), AppError> {
    match cmd {
        ClaudeOnboardingCommand::Show => {
            println!(
                "{}",
                crate::t!(
                    format!(
                        "Skip Claude onboarding: {}",
                        yes_no(crate::settings::get_skip_claude_onboarding())
                    ),
                    format!(
                        "跳过 Claude 首次使用引导：{}",
                        yes_no(crate::settings::get_skip_claude_onboarding())
                    )
                )
            );
            Ok(())
        }
        ClaudeOnboardingCommand::Skip => set_skip_claude_onboarding(true),
        ClaudeOnboardingCommand::Require => set_skip_claude_onboarding(false),
    }
}

fn set_skip_claude_onboarding(enabled: bool) -> Result<(), AppError> {
    crate::settings::set_skip_claude_onboarding(enabled)?;
    println!(
        "{}",
        success(&crate::t!(
            format!("Skip Claude onboarding {}", enabled_state_label(enabled)),
            format!("跳过 Claude 首次使用引导：{}", enabled_state_label(enabled))
        ))
    );
    Ok(())
}

fn claude_plugin_cmd(cmd: ClaudePluginCommand) -> Result<(), AppError> {
    match cmd {
        ClaudePluginCommand::Show => {
            println!(
                "{}",
                crate::t!(
                    format!(
                        "Claude plugin integration: {}",
                        yes_no(crate::settings::get_enable_claude_plugin_integration())
                    ),
                    format!(
                        "Claude 插件集成：{}",
                        yes_no(crate::settings::get_enable_claude_plugin_integration())
                    )
                )
            );
            Ok(())
        }
        ClaudePluginCommand::Enable => set_claude_plugin_integration(true),
        ClaudePluginCommand::Disable => set_claude_plugin_integration(false),
    }
}

fn set_claude_plugin_integration(enabled: bool) -> Result<(), AppError> {
    crate::settings::set_enable_claude_plugin_integration(enabled)?;
    if let Err(err) = crate::claude_plugin::sync_claude_plugin_on_settings_toggle(enabled) {
        println!(
            "{}",
            warning(&crate::t!(
                format!("Claude plugin integration setting saved, but plugin sync failed: {err}"),
                format!("Claude 插件集成设置已保存，但同步失败：{err}")
            ))
        );
    }
    println!(
        "{}",
        success(&crate::t!(
            format!("Claude plugin integration {}", enabled_state_label(enabled)),
            format!("Claude 插件集成：{}", enabled_state_label(enabled))
        ))
    );
    Ok(())
}

fn codex_auth_preservation_cmd(cmd: CodexAuthPreservationCommand) -> Result<(), AppError> {
    match cmd {
        CodexAuthPreservationCommand::Show { json } => show_codex_auth_preservation(json),
        CodexAuthPreservationCommand::Enable => set_codex_auth_preservation(true),
        CodexAuthPreservationCommand::Disable => set_codex_auth_preservation(false),
    }
}

fn show_codex_auth_preservation(json_output: bool) -> Result<(), AppError> {
    let enabled = crate::settings::preserve_codex_official_auth_on_switch();
    if json_output {
        let payload = json!({
            "preserveCodexOfficialAuthOnSwitch": enabled,
        });
        println!(
            "{}",
            to_json(&payload).map_err(|err| AppError::Message(err.to_string()))?
        );
        return Ok(());
    }

    println!(
        "{}",
        crate::t!(
            format!(
                "Preserve Codex official login on direct switch: {}",
                yes_no(enabled)
            ),
            format!("直连切换时保留 Codex 官方登录：{}", yes_no(enabled))
        )
    );
    println!(
        "{}",
        info(crate::t!(
            "Proxy takeover always preserves the Codex official login.",
            "代理接管始终保留 Codex 官方登录。"
        ))
    );
    Ok(())
}

fn set_codex_auth_preservation(enabled: bool) -> Result<(), AppError> {
    crate::settings::set_preserve_codex_official_auth_on_switch(enabled)?;
    println!(
        "{}",
        success(&crate::t!(
            format!(
                "Codex official login preservation {}",
                enabled_state_label(enabled)
            ),
            format!("保留 Codex 官方登录：{}", enabled_state_label(enabled))
        ))
    );
    println!(
        "{}",
        info(
            crate::t!("Applies to future direct third-party switches; proxy takeover always preserves the Codex official login.", "适用于之后直连切换到第三方的操作；代理接管始终保留 Codex 官方登录。"),
        )
    );
    Ok(())
}

fn codex_history_cmd(cmd: CodexHistoryCommand) -> Result<(), AppError> {
    match cmd {
        CodexHistoryCommand::Show { json } => show_codex_history(json),
        CodexHistoryCommand::Enable { migrate_existing } => {
            set_codex_history_enabled(true, migrate_existing, false)
        }
        CodexHistoryCommand::Disable { restore } => {
            set_codex_history_enabled(false, false, restore)
        }
        CodexHistoryCommand::MigrateExisting => migrate_codex_history_existing(),
        CodexHistoryCommand::Restore => restore_codex_history(),
    }
}

fn show_codex_history(json_output: bool) -> Result<(), AppError> {
    let settings = crate::settings::get_settings();
    let has_backup = crate::codex_history_migration::has_codex_official_history_unify_backup();
    let migration = settings
        .local_migrations
        .as_ref()
        .and_then(|migrations| migrations.codex_official_history_unify_v1.as_ref());

    if json_output {
        let payload = json!({
            "enabled": settings.unify_codex_session_history,
            "migrateExistingRequested": settings.unify_codex_migrate_existing.unwrap_or(false),
            "hasBackup": has_backup,
            "migration": migration,
        });
        println!(
            "{}",
            to_json(&payload).map_err(|err| AppError::Message(err.to_string()))?
        );
        return Ok(());
    }

    println!("{}", highlight(crate::t!("Codex History", "Codex 历史")));
    println!(
        "{}",
        crate::t!(
            format!(
                "Unified session history: {}",
                yes_no(settings.unify_codex_session_history)
            ),
            format!(
                "统一会话历史：{}",
                yes_no(settings.unify_codex_session_history)
            )
        )
    );
    println!(
        "{}",
        crate::t!(
            format!(
                "Migrate existing requested: {}",
                yes_no(settings.unify_codex_migrate_existing.unwrap_or(false))
            ),
            format!(
                "已请求迁移已有会话：{}",
                yes_no(settings.unify_codex_migrate_existing.unwrap_or(false))
            )
        )
    );
    println!(
        "{}",
        crate::t!(
            format!("Restore backup available: {}", yes_no(has_backup)),
            format!("存在可恢复的备份：{}", yes_no(has_backup))
        )
    );
    if let Some(migration) = migration {
        println!(
            "{}",
            crate::t!(
                format!(
                    "Last migration: jsonl_files={}, state_rows={}",
                    migration.migrated_jsonl_files, migration.migrated_state_rows
                ),
                format!(
                    "上次迁移：JSONL 文件数={}，状态行数={}",
                    migration.migrated_jsonl_files, migration.migrated_state_rows
                )
            )
        );
    }
    Ok(())
}

fn set_codex_history_enabled(
    enabled: bool,
    migrate_existing: bool,
    restore: bool,
) -> Result<(), AppError> {
    let state = crate::store::AppState::try_new()?;
    let outcome = crate::services::codex_history::set_unified_session_history_enabled(
        &state,
        enabled,
        migrate_existing,
    )?;
    if !outcome.changed {
        println!(
            "{}",
            info(&crate::t!(
                format!(
                    "Unified Codex session history already {}",
                    enabled_state_label(enabled)
                ),
                format!("统一 Codex 会话历史已为 {}", enabled_state_label(enabled))
            ))
        );
        return Ok(());
    }

    if enabled {
        if migrate_existing {
            let migration =
                crate::codex_history_migration::maybe_migrate_codex_official_history_to_unified_bucket(
                )?;
            print_codex_history_migration_outcome(&migration);
        }
        println!(
            "{}",
            success(crate::t!(
                "Unified Codex session history enabled",
                "已启用统一 Codex 会话历史"
            ))
        );
    } else {
        if restore {
            let restore =
                crate::codex_history_migration::restore_codex_official_history_from_backups()?;
            print_codex_history_restore_outcome(&restore);
        }
        println!(
            "{}",
            success(crate::t!(
                "Unified Codex session history disabled",
                "已禁用统一 Codex 会话历史"
            ))
        );
    }

    Ok(())
}

fn migrate_codex_history_existing() -> Result<(), AppError> {
    let mut settings = crate::settings::get_settings();
    if !settings.unify_codex_session_history {
        return Err(AppError::InvalidInput(
            crate::t!(
                "Enable unified Codex session history before migrating existing sessions",
                "迁移已有会话前，请先启用统一 Codex 会话历史"
            )
            .to_string(),
        ));
    }
    settings.unify_codex_migrate_existing = Some(true);
    crate::settings::update_settings(settings)?;

    let state = crate::store::AppState::try_new()?;
    crate::services::provider::reapply_current_codex_official_live(&state)?;
    let outcome =
        crate::codex_history_migration::maybe_migrate_codex_official_history_to_unified_bucket()?;
    print_codex_history_migration_outcome(&outcome);
    Ok(())
}

fn restore_codex_history() -> Result<(), AppError> {
    let outcome = crate::codex_history_migration::restore_codex_official_history_from_backups()?;
    print_codex_history_restore_outcome(&outcome);
    Ok(())
}

fn print_codex_history_restore_outcome(
    outcome: &crate::codex_history_migration::CodexOfficialHistoryRestoreOutcome,
) {
    if let Some(reason) = &outcome.skipped_reason {
        println!(
            "{}",
            info(&crate::t!(
                format!("Codex official history restore skipped: {reason}"),
                format!("已跳过 Codex 官方历史恢复：{reason}")
            ))
        );
    } else {
        println!(
            "{}",
            success(&crate::t!(
                format!(
                    "Codex official history restored: jsonl_files={}, state_rows={}",
                    outcome.restored_jsonl_files, outcome.restored_state_rows
                ),
                format!(
                    "已恢复 Codex 官方历史：JSONL 文件数={}，状态行数={}",
                    outcome.restored_jsonl_files, outcome.restored_state_rows
                )
            ))
        );
    }
}

fn print_codex_history_migration_outcome(
    outcome: &crate::codex_history_migration::CodexHistoryProviderBucketMigrationOutcome,
) {
    if let Some(reason) = outcome.skipped_reason.as_deref() {
        println!(
            "{}",
            info(&crate::t!(
                format!("Codex official history migration skipped: {reason}"),
                format!("已跳过 Codex 官方历史迁移：{reason}")
            ))
        );
    } else {
        println!(
            "{}",
            success(&crate::t!(
                format!(
                    "Codex official history migrated: jsonl_files={}, state_rows={}",
                    outcome.migrated_jsonl_files, outcome.migrated_state_rows
                ),
                format!(
                    "已迁移 Codex 官方历史：JSONL 文件数={}，状态行数={}",
                    outcome.migrated_jsonl_files, outcome.migrated_state_rows
                )
            ))
        );
    }
}

fn print_visible_apps_summary() {
    let settings = crate::settings::get_settings();
    println!(
        "{}",
        crate::t!(
            format!(
                "Visible apps mode: {}",
                visible_apps_mode_label(settings.visible_apps_settings.mode)
            ),
            format!(
                "可见应用模式：{}",
                visible_apps_mode_label(settings.visible_apps_settings.mode)
            )
        )
    );
    println!(
        "{}",
        crate::t!(
            format!(
                "Visible apps: {}",
                enabled_app_labels(&settings.visible_apps).join(", ")
            ),
            format!(
                "可见应用：{}",
                enabled_app_labels(&settings.visible_apps).join(", ")
            )
        )
    );
}

fn visible_apps_mode_label(mode: crate::settings::VisibleAppsMode) -> &'static str {
    match mode {
        crate::settings::VisibleAppsMode::Auto => crate::t!("auto", "自动"),
        crate::settings::VisibleAppsMode::Manual => crate::t!("manual", "手动"),
    }
}

fn enabled_app_labels(visible_apps: &crate::settings::VisibleApps) -> Vec<&'static str> {
    AppType::all()
        .filter(|app| visible_apps.is_enabled_for(app))
        .map(|app| app.as_str())
        .collect()
}

fn yes_no(value: bool) -> &'static str {
    if value {
        crate::t!("yes", "是")
    } else {
        crate::t!("no", "否")
    }
}

fn enabled_state_label(enabled: bool) -> &'static str {
    if enabled {
        crate::t!("enabled", "已启用")
    } else {
        crate::t!("disabled", "已禁用")
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn settings_cli_language_labels_and_help_preserve_machine_values() {
        use super::{enabled_state_label, visible_apps_mode_label, yes_no, SettingsCommand};
        use crate::i18n::{use_test_language, Language};
        for (language, yes, enabled, automatic, help_text) in [
            (
                Language::English,
                "yes",
                "enabled",
                "auto",
                "Show persisted cc-switch-tui settings",
            ),
            (
                Language::Chinese,
                "是",
                "已启用",
                "自动",
                "显示已保存的 cc-switch-tui 设置",
            ),
        ] {
            let _language = use_test_language(language);
            assert_eq!(yes_no(true), yes);
            assert_eq!(enabled_state_label(true), enabled);
            assert_eq!(
                visible_apps_mode_label(crate::settings::VisibleAppsMode::Auto),
                automatic
            );
            assert_eq!(
                serde_json::to_value(crate::settings::VisibleAppsMode::Auto).unwrap(),
                serde_json::json!("auto")
            );
            let mut command = <SettingsCommand as clap::Subcommand>::augment_subcommands(
                clap::Command::new("settings"),
            );
            assert!(command.render_long_help().to_string().contains(help_text));
            assert!(command
                .find_subcommand_mut("show")
                .unwrap()
                .render_long_help()
                .to_string()
                .contains("--json"));
        }
    }

    use super::{save_manual_visible_apps, set_codex_auth_preservation, OutboundProxyCommand};
    use crate::settings::{VisibleApps, VisibleAppsMode};
    use crate::test_support::TestEnvGuard;
    use serial_test::serial;
    use std::fs;
    use tempfile::TempDir;

    struct SettingsTestGuard {
        _env: TestEnvGuard,
        _temp: TempDir,
    }

    #[test]
    fn outbound_proxy_command_debug_redacts_credentials() {
        let command = OutboundProxyCommand::Set {
            url: "http://embedded:secret@127.0.0.1:7890".to_string(),
            username: Some("alice".to_string()),
            password: Some("other-secret".to_string()),
        };

        let debug = format!("{command:?}");
        assert!(!debug.contains("embedded"), "{debug}");
        assert!(!debug.contains("alice"), "{debug}");
        assert!(!debug.contains("secret"), "{debug}");
    }

    impl SettingsTestGuard {
        fn new() -> Self {
            let temp = tempfile::tempdir().expect("create temp dir");
            let env = TestEnvGuard::isolated(temp.path());
            Self {
                _env: env,
                _temp: temp,
            }
        }
    }

    #[test]
    #[serial(home_settings)]
    fn settings_visible_apps_manual_save_switches_mode_and_marks_prompt_decided() {
        let _guard = SettingsTestGuard::new();
        crate::settings::set_visible_apps_mode(VisibleAppsMode::Auto).expect("set auto mode");

        save_manual_visible_apps(VisibleApps {
            claude: true,
            codex: false,
            gemini: true,
            grokbuild: false,
            agy: false,
            opencode: false,
            hermes: false,
            openclaw: false,
            pi: false,
        })
        .expect("save manual visible apps");

        let settings = crate::settings::get_settings();
        assert_eq!(settings.visible_apps_settings.mode, VisibleAppsMode::Manual);
        assert!(settings.visible_apps_settings.auto_prompt_decided);
        assert!(settings.visible_apps.claude);
        assert!(settings.visible_apps.gemini);
        assert!(!settings.visible_apps.codex);
    }

    #[test]
    #[serial(home_settings)]
    fn settings_visible_apps_manual_save_rejects_empty_selection() {
        let _guard = SettingsTestGuard::new();

        let err = save_manual_visible_apps(VisibleApps {
            claude: false,
            codex: false,
            gemini: false,
            grokbuild: false,
            agy: false,
            opencode: false,
            hermes: false,
            openclaw: false,
            pi: false,
        })
        .expect_err("empty visible apps should be rejected");

        assert!(err.to_string().contains("At least one app"));
    }

    #[test]
    #[serial(home_settings)]
    fn codex_auth_preservation_updates_only_the_setting() {
        let _guard = SettingsTestGuard::new();
        let mut settings = crate::settings::get_settings();
        settings.skip_claude_onboarding = true;
        crate::settings::update_settings(settings).expect("seed unrelated setting");

        let codex_dir = crate::codex_config::get_codex_config_dir();
        fs::create_dir_all(&codex_dir).expect("create Codex config dir");
        let auth_path = crate::codex_config::get_codex_auth_path();
        let config_path = crate::codex_config::get_codex_config_path();
        fs::write(&auth_path, b"{\n  \"auth_mode\": \"chatgpt\"\n}\n").expect("seed auth.json");
        fs::write(&config_path, b"model_provider = \"custom\"\n").expect("seed config.toml");
        let auth_before = fs::read(&auth_path).expect("read auth.json before setting change");
        let config_before = fs::read(&config_path).expect("read config.toml before setting change");

        set_codex_auth_preservation(true).expect("enable preservation");

        let settings = crate::settings::get_settings();
        assert!(settings.preserve_codex_official_auth_on_switch);
        assert!(settings.skip_claude_onboarding);
        assert_eq!(
            fs::read(&auth_path).expect("read auth.json after enabling"),
            auth_before
        );
        assert_eq!(
            fs::read(&config_path).expect("read config.toml after enabling"),
            config_before
        );

        set_codex_auth_preservation(false).expect("disable preservation");

        let settings = crate::settings::get_settings();
        assert!(!settings.preserve_codex_official_auth_on_switch);
        assert!(settings.skip_claude_onboarding);
        assert_eq!(
            fs::read(&auth_path).expect("read auth.json after disabling"),
            auth_before
        );
        assert_eq!(
            fs::read(&config_path).expect("read config.toml after disabling"),
            config_before
        );
    }
}
