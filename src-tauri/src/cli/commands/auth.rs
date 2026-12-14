use clap::Subcommand;
use serde::Serialize;
use std::time::{Duration, Instant};

use crate::cli::ui::{create_table, highlight, info, success, to_json, warning};
use crate::error::AppError;
use crate::services::{AuthService, ManagedAuthAccount, ManagedAuthDeviceCodeResponse};

const AUTH_PROVIDER_CODEX_OAUTH: &str = "codex_oauth";
const AUTH_PROVIDER_XAI_OAUTH: &str = "xai_oauth";

#[derive(Subcommand, Debug, Clone)]
pub enum AuthCommand {
    /// Manage Antigravity native Google subscription accounts
    #[command(about = crate::t!("Manage Antigravity native Google subscription accounts", "管理 Antigravity 原生 Google 订阅账号"), long_about = crate::t!("Manage Antigravity native Google subscription accounts", "管理 Antigravity 原生 Google 订阅账号"))]
    #[command(alias = "antigravity")]
    Agy {
        #[command(subcommand)]
        cmd: AgyAuthCommand,
    },
    /// Show ChatGPT Codex OAuth authentication status
    #[command(about = crate::t!("Show ChatGPT Codex OAuth authentication status", "显示 ChatGPT Codex OAuth 认证状态"), long_about = crate::t!("Show ChatGPT Codex OAuth authentication status", "显示 ChatGPT Codex OAuth 认证状态"))]
    Status {
        /// Print machine-readable JSON
        #[arg(help = crate::t!("Print machine-readable JSON", "输出机器可读的 JSON"), long_help = crate::t!("Print machine-readable JSON", "输出机器可读的 JSON"))]
        #[arg(long)]
        json: bool,
    },
    /// List signed-in ChatGPT accounts
    #[command(about = crate::t!("List signed-in ChatGPT accounts", "列出已登录的 ChatGPT 账号"), long_about = crate::t!("List signed-in ChatGPT accounts", "列出已登录的 ChatGPT 账号"))]
    List {
        /// Print machine-readable JSON
        #[arg(help = crate::t!("Print machine-readable JSON", "输出机器可读的 JSON"), long_help = crate::t!("Print machine-readable JSON", "输出机器可读的 JSON"))]
        #[arg(long)]
        json: bool,
    },
    /// Sign in to ChatGPT with the Codex OAuth device flow
    #[command(about = crate::t!("Sign in to ChatGPT with the Codex OAuth device flow", "使用 Codex OAuth 设备流程登录 ChatGPT"), long_about = crate::t!("Sign in to ChatGPT with the Codex OAuth device flow", "使用 Codex OAuth 设备流程登录 ChatGPT"))]
    Login {
        /// Reauthenticate this local account while preserving provider bindings
        #[arg(help = crate::t!("Reauthenticate this local account while preserving provider bindings", "重新认证此本地账号，同时保留供应商绑定"), long_help = crate::t!("Reauthenticate this local account while preserving provider bindings", "重新认证此本地账号，同时保留供应商绑定"))]
        #[arg(long)]
        account_id: Option<String>,
        /// Print machine-readable JSON
        #[arg(help = crate::t!("Print machine-readable JSON", "输出机器可读的 JSON"), long_help = crate::t!("Print machine-readable JSON", "输出机器可读的 JSON"))]
        #[arg(long)]
        json: bool,
    },
    /// Set the default ChatGPT account
    #[command(about = crate::t!("Set the default ChatGPT account", "设置默认 ChatGPT 账号"), long_about = crate::t!("Set the default ChatGPT account", "设置默认 ChatGPT 账号"))]
    Default {
        /// Account id to make default
        #[arg(help = crate::t!("Account id to make default", "要设为默认值的账号 ID"), long_help = crate::t!("Account id to make default", "要设为默认值的账号 ID"))]
        account_id: String,
    },
    /// Remove a ChatGPT account
    #[command(about = crate::t!("Remove a ChatGPT account", "移除 ChatGPT 账号"), long_about = crate::t!("Remove a ChatGPT account", "移除 ChatGPT 账号"))]
    Remove {
        /// Account id to remove
        #[arg(help = crate::t!("Account id to remove", "要移除的账号 ID"), long_help = crate::t!("Account id to remove", "要移除的账号 ID"))]
        account_id: String,
        /// Confirm removal without prompting
        #[arg(help = crate::t!("Confirm removal without prompting", "直接确认移除，不再询问"), long_help = crate::t!("Confirm removal without prompting", "直接确认移除，不再询问"))]
        #[arg(long)]
        yes: bool,
    },
    /// Remove all ChatGPT Codex OAuth authentication data
    #[command(about = crate::t!("Remove all ChatGPT Codex OAuth authentication data", "移除所有 ChatGPT Codex OAuth 认证数据"), long_about = crate::t!("Remove all ChatGPT Codex OAuth authentication data", "移除所有 ChatGPT Codex OAuth 认证数据"))]
    Logout {
        /// Confirm logout without prompting
        #[arg(help = crate::t!("Confirm logout without prompting", "直接确认退出登录，不再询问"), long_help = crate::t!("Confirm logout without prompting", "直接确认退出登录，不再询问"))]
        #[arg(long)]
        yes: bool,
    },
    /// Reset Codex rate limit quota using a banked reset credit
    #[command(about = crate::t!("Reset Codex rate limit quota using a banked reset credit", "使用已存的重置额度重置 Codex 速率限制配额"), long_about = crate::t!("Reset Codex rate limit quota using a banked reset credit", "使用已存的重置额度重置 Codex 速率限制配额"))]
    ResetQuota {
        /// Account ID (defaults to active account)
        #[arg(help = crate::t!("Account ID (defaults to active account)", "账号 ID（默认为当前账号）"), long_help = crate::t!("Account ID (defaults to active account)", "账号 ID（默认为当前账号）"))]
        #[arg(long)]
        account_id: Option<String>,
        /// Specific credit ID to consume (defaults to earliest expiring)
        #[arg(help = crate::t!("Specific credit ID to consume (defaults to earliest expiring)", "要消耗的额度 ID（默认选择最早到期的额度）"), long_help = crate::t!("Specific credit ID to consume (defaults to earliest expiring)", "要消耗的额度 ID（默认选择最早到期的额度）"))]
        #[arg(long)]
        credit_id: Option<String>,
        /// Confirm consumption (safety gate; without this, runs in dry-run mode)
        #[arg(help = crate::t!("Confirm consumption (safety gate; without this, runs in dry-run mode)", "确认消耗额度（未指定时仅预演，不执行兑换）"), long_help = crate::t!("Confirm consumption (safety gate; without this, runs in dry-run mode)", "确认消耗额度（未指定时仅预演，不执行兑换）"))]
        #[arg(long)]
        confirm: bool,
        /// Print machine-readable JSON
        #[arg(help = crate::t!("Print machine-readable JSON", "输出机器可读的 JSON"), long_help = crate::t!("Print machine-readable JSON", "输出机器可读的 JSON"))]
        #[arg(long)]
        json: bool,
    },
    /// Manage ChatGPT Codex OAuth accounts (same as the bare `auth` subcommands)
    #[command(about = crate::t!("Manage ChatGPT Codex OAuth accounts (same as the bare `auth` subcommands)", "管理 ChatGPT Codex OAuth 账号（与直接使用 `auth` 子命令相同）"), long_about = crate::t!("Manage ChatGPT Codex OAuth accounts (same as the bare `auth` subcommands)", "管理 ChatGPT Codex OAuth 账号（与直接使用 `auth` 子命令相同）"))]
    #[command(alias = "openai")]
    Codex {
        #[command(subcommand)]
        cmd: CodexAuthCommand,
    },
    /// Manage xAI (Grok) OAuth accounts
    #[command(about = crate::t!("Manage xAI (Grok) OAuth accounts", "管理 xAI (Grok) OAuth 账号"), long_about = crate::t!("Manage xAI (Grok) OAuth accounts", "管理 xAI (Grok) OAuth 账号"))]
    Xai {
        #[command(subcommand)]
        cmd: XaiAuthCommand,
    },
}

#[derive(Subcommand, Debug, Clone)]
pub enum AgyAuthCommand {
    /// Show native Antigravity sign-in status without importing it
    #[command(about = crate::t!("Show native Antigravity sign-in status without importing it", "查看 Antigravity 原生登录状态，不自动导入"), long_about = crate::t!("Show native Antigravity sign-in status without importing it", "查看 Antigravity 原生登录状态，不自动导入"))]
    Status {
        #[arg(long)]
        json: bool,
    },
    /// List explicitly collected Google accounts
    #[command(about = crate::t!("List explicitly collected Google accounts", "列出已显式收录的 Google 账号"), long_about = crate::t!("List explicitly collected Google accounts", "列出已显式收录的 Google 账号"))]
    List {
        #[arg(long)]
        json: bool,
    },
    /// Sign in through the installed agy CLI's own Google OAuth flow
    #[command(about = crate::t!("Sign in through the installed agy CLI's own Google OAuth flow", "通过已安装的 agy CLI 原生 Google OAuth 流程登录"), long_about = crate::t!("Sign in through the installed agy CLI's own Google OAuth flow", "通过已安装的 agy CLI 原生 Google OAuth 流程登录"))]
    Login,
    /// Collect the account already signed in through Antigravity CLI or Desktop
    #[command(about = crate::t!("Collect the account already signed in through Antigravity CLI or Desktop", "收录 Antigravity CLI 或桌面端当前已登录的账号"), long_about = crate::t!("Collect the account already signed in through Antigravity CLI or Desktop", "收录 Antigravity CLI 或桌面端当前已登录的账号"))]
    ImportCurrent,
    /// Switch Antigravity's native sign-in; restart existing Desktop sessions afterwards
    #[command(about = crate::t!("Switch Antigravity's native sign-in; restart existing Desktop sessions afterwards", "切换 Antigravity 原生登录；切换后请重启已有桌面会话"), long_about = crate::t!("Switch Antigravity's native sign-in; restart existing Desktop sessions afterwards", "切换 Antigravity 原生登录；切换后请重启已有桌面会话"))]
    Switch { account_id: String },
    /// Remove only this manager's copy, leaving Antigravity signed in
    #[command(about = crate::t!("Remove only this manager's copy, leaving Antigravity signed in", "仅删除本管理器的账号副本，保留 Antigravity 原生登录"), long_about = crate::t!("Remove only this manager's copy, leaving Antigravity signed in", "仅删除本管理器的账号副本，保留 Antigravity 原生登录"))]
    Remove {
        account_id: String,
        #[arg(long)]
        yes: bool,
    },
}

#[derive(Subcommand, Debug, Clone)]
pub enum CodexAuthCommand {
    /// Show ChatGPT Codex OAuth authentication status
    #[command(about = crate::t!("Show ChatGPT Codex OAuth authentication status", "显示 ChatGPT Codex OAuth 认证状态"), long_about = crate::t!("Show ChatGPT Codex OAuth authentication status", "显示 ChatGPT Codex OAuth 认证状态"))]
    Status {
        /// Print machine-readable JSON
        #[arg(help = crate::t!("Print machine-readable JSON", "输出机器可读的 JSON"), long_help = crate::t!("Print machine-readable JSON", "输出机器可读的 JSON"))]
        #[arg(long)]
        json: bool,
    },
    /// List signed-in ChatGPT accounts
    #[command(about = crate::t!("List signed-in ChatGPT accounts", "列出已登录的 ChatGPT 账号"), long_about = crate::t!("List signed-in ChatGPT accounts", "列出已登录的 ChatGPT 账号"))]
    List {
        /// Print machine-readable JSON
        #[arg(help = crate::t!("Print machine-readable JSON", "输出机器可读的 JSON"), long_help = crate::t!("Print machine-readable JSON", "输出机器可读的 JSON"))]
        #[arg(long)]
        json: bool,
    },
    /// Sign in to ChatGPT with the Codex OAuth device flow
    #[command(about = crate::t!("Sign in to ChatGPT with the Codex OAuth device flow", "使用 Codex OAuth 设备流程登录 ChatGPT"), long_about = crate::t!("Sign in to ChatGPT with the Codex OAuth device flow", "使用 Codex OAuth 设备流程登录 ChatGPT"))]
    Login {
        /// Reauthenticate this local account while preserving provider bindings
        #[arg(help = crate::t!("Reauthenticate this local account while preserving provider bindings", "重新认证此本地账号，同时保留供应商绑定"), long_help = crate::t!("Reauthenticate this local account while preserving provider bindings", "重新认证此本地账号，同时保留供应商绑定"))]
        #[arg(long)]
        account_id: Option<String>,
        /// Print machine-readable JSON
        #[arg(help = crate::t!("Print machine-readable JSON", "输出机器可读的 JSON"), long_help = crate::t!("Print machine-readable JSON", "输出机器可读的 JSON"))]
        #[arg(long)]
        json: bool,
    },
    /// Set the default ChatGPT account
    #[command(about = crate::t!("Set the default ChatGPT account", "设置默认 ChatGPT 账号"), long_about = crate::t!("Set the default ChatGPT account", "设置默认 ChatGPT 账号"))]
    Default {
        /// Account id to make default
        #[arg(help = crate::t!("Account id to make default", "要设为默认值的账号 ID"), long_help = crate::t!("Account id to make default", "要设为默认值的账号 ID"))]
        account_id: String,
    },
    /// Remove a ChatGPT account
    #[command(about = crate::t!("Remove a ChatGPT account", "移除 ChatGPT 账号"), long_about = crate::t!("Remove a ChatGPT account", "移除 ChatGPT 账号"))]
    Remove {
        /// Account id to remove
        #[arg(help = crate::t!("Account id to remove", "要移除的账号 ID"), long_help = crate::t!("Account id to remove", "要移除的账号 ID"))]
        account_id: String,
        /// Confirm removal without prompting
        #[arg(help = crate::t!("Confirm removal without prompting", "直接确认移除，不再询问"), long_help = crate::t!("Confirm removal without prompting", "直接确认移除，不再询问"))]
        #[arg(long)]
        yes: bool,
    },
    /// Remove all ChatGPT Codex OAuth authentication data
    #[command(about = crate::t!("Remove all ChatGPT Codex OAuth authentication data", "移除所有 ChatGPT Codex OAuth 认证数据"), long_about = crate::t!("Remove all ChatGPT Codex OAuth authentication data", "移除所有 ChatGPT Codex OAuth 认证数据"))]
    Logout {
        /// Confirm logout without prompting
        #[arg(help = crate::t!("Confirm logout without prompting", "直接确认退出登录，不再询问"), long_help = crate::t!("Confirm logout without prompting", "直接确认退出登录，不再询问"))]
        #[arg(long)]
        yes: bool,
    },
    /// Reset Codex rate limit quota using a banked reset credit
    #[command(about = crate::t!("Reset Codex rate limit quota using a banked reset credit", "使用已存的重置额度重置 Codex 速率限制配额"), long_about = crate::t!("Reset Codex rate limit quota using a banked reset credit", "使用已存的重置额度重置 Codex 速率限制配额"))]
    ResetQuota {
        /// Account ID (defaults to active account)
        #[arg(help = crate::t!("Account ID (defaults to active account)", "账号 ID（默认为当前账号）"), long_help = crate::t!("Account ID (defaults to active account)", "账号 ID（默认为当前账号）"))]
        #[arg(long)]
        account_id: Option<String>,
        /// Specific credit ID to consume (defaults to earliest expiring credit)
        #[arg(help = crate::t!("Specific credit ID to consume (defaults to earliest expiring credit)", "要消耗的额度 ID（默认选择最早到期的额度）"), long_help = crate::t!("Specific credit ID to consume (defaults to earliest expiring credit)", "要消耗的额度 ID（默认选择最早到期的额度）"))]
        #[arg(long)]
        credit_id: Option<String>,
        /// Confirm consumption (safety gate; without this, runs in dry-run mode)
        #[arg(help = crate::t!("Confirm consumption (safety gate; without this, runs in dry-run mode)", "确认消耗额度（未指定时仅预演，不执行兑换）"), long_help = crate::t!("Confirm consumption (safety gate; without this, runs in dry-run mode)", "确认消耗额度（未指定时仅预演，不执行兑换）"))]
        #[arg(long)]
        confirm: bool,
        /// Print machine-readable JSON
        #[arg(help = crate::t!("Print machine-readable JSON", "输出机器可读的 JSON"), long_help = crate::t!("Print machine-readable JSON", "输出机器可读的 JSON"))]
        #[arg(long)]
        json: bool,
    },
}

#[derive(Subcommand, Debug, Clone)]
pub enum XaiAuthCommand {
    /// Show xAI OAuth authentication status
    #[command(about = crate::t!("Show xAI OAuth authentication status", "显示 xAI OAuth 认证状态"), long_about = crate::t!("Show xAI OAuth authentication status", "显示 xAI OAuth 认证状态"))]
    Status {
        /// Print machine-readable JSON
        #[arg(help = crate::t!("Print machine-readable JSON", "输出机器可读的 JSON"), long_help = crate::t!("Print machine-readable JSON", "输出机器可读的 JSON"))]
        #[arg(long)]
        json: bool,
    },
    /// List signed-in xAI accounts
    #[command(about = crate::t!("List signed-in xAI accounts", "列出已登录的 xAI 账号"), long_about = crate::t!("List signed-in xAI accounts", "列出已登录的 xAI 账号"))]
    List {
        /// Print machine-readable JSON
        #[arg(help = crate::t!("Print machine-readable JSON", "输出机器可读的 JSON"), long_help = crate::t!("Print machine-readable JSON", "输出机器可读的 JSON"))]
        #[arg(long)]
        json: bool,
    },
    /// Sign in to xAI with the OAuth device flow (opens a verification URL)
    #[command(about = crate::t!("Sign in to xAI with the OAuth device flow (opens a verification URL)", "使用 OAuth 设备流程登录 xAI（打开验证网址）"), long_about = crate::t!("Sign in to xAI with the OAuth device flow (opens a verification URL)", "使用 OAuth 设备流程登录 xAI（打开验证网址）"))]
    Login,
    /// Set the default xAI account
    #[command(about = crate::t!("Set the default xAI account", "设置默认 xAI 账号"), long_about = crate::t!("Set the default xAI account", "设置默认 xAI 账号"))]
    Default {
        /// Account id to make default
        #[arg(help = crate::t!("Account id to make default", "要设为默认值的账号 ID"), long_help = crate::t!("Account id to make default", "要设为默认值的账号 ID"))]
        account_id: String,
    },
    /// Remove an xAI account
    #[command(about = crate::t!("Remove an xAI account", "移除 xAI 账号"), long_about = crate::t!("Remove an xAI account", "移除 xAI 账号"))]
    Remove {
        /// Account id to remove
        #[arg(help = crate::t!("Account id to remove", "要移除的账号 ID"), long_help = crate::t!("Account id to remove", "要移除的账号 ID"))]
        account_id: String,
        /// Skip the confirmation prompt
        #[arg(help = crate::t!("Skip the confirmation prompt", "跳过确认提示"), long_help = crate::t!("Skip the confirmation prompt", "跳过确认提示"))]
        #[arg(long)]
        yes: bool,
    },
    /// Remove all xAI OAuth authentication data
    #[command(about = crate::t!("Remove all xAI OAuth authentication data", "移除所有 xAI OAuth 认证数据"), long_about = crate::t!("Remove all xAI OAuth authentication data", "移除所有 xAI OAuth 认证数据"))]
    Logout {
        /// Confirm logout without prompting
        #[arg(help = crate::t!("Confirm logout without prompting", "直接确认退出登录，不再询问"), long_help = crate::t!("Confirm logout without prompting", "直接确认退出登录，不再询问"))]
        #[arg(long)]
        yes: bool,
    },
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct LoginCompleted {
    device: ManagedAuthDeviceCodeResponse,
    account: ManagedAuthAccount,
}

pub fn execute(cmd: AuthCommand) -> Result<(), AppError> {
    crate::services::global_proxy::initialize_http_client_from_disk_best_effort();
    let runtime = create_runtime()?;
    match cmd {
        AuthCommand::Status { json } => status(&runtime, json),
        AuthCommand::List { json } => list_accounts(&runtime, json),
        AuthCommand::Login { json, account_id } => login(&runtime, json, account_id.as_deref()),
        AuthCommand::Default { account_id } => set_default(&runtime, &account_id),
        AuthCommand::Remove { account_id, yes } => remove_account(&runtime, &account_id, yes),
        AuthCommand::Logout { yes } => logout(&runtime, yes),
        AuthCommand::ResetQuota {
            account_id,
            credit_id,
            confirm,
            json,
        } => reset_quota(&runtime, account_id, credit_id, confirm, json),
        AuthCommand::Codex { cmd } => execute_codex(&runtime, cmd),
        AuthCommand::Xai { cmd } => execute_xai(&runtime, cmd),
        AuthCommand::Agy { cmd } => execute_agy(&runtime, cmd),
    }
}

fn execute_agy(runtime: &tokio::runtime::Runtime, command: AgyAuthCommand) -> Result<(), AppError> {
    const PROVIDER: &str = "agy_oauth";
    let manager = crate::services::agy_account::AgyAccountManager::shared();
    match command {
        AgyAuthCommand::Status { json } => {
            let status = runtime.block_on(manager.status())?;
            if json {
                println!(
                    "{}",
                    to_json(&status).map_err(|source| AppError::JsonSerialize { source })?
                );
            } else {
                println!(
                    "{}: {}",
                    crate::t!("Current Antigravity account", "当前 Antigravity 账号"),
                    status
                        .current_account_id
                        .as_deref()
                        .unwrap_or(crate::t!("not collected / not signed in", "未收录或未登录"))
                );
                if let Some(login) = status.uncollected_login {
                    println!(
                        "{}", crate::t!(format!("Native sign-in: {login}. Use `auth agy import-current` to collect it."), format!("原生登录：{login}。使用 `auth agy import-current` 收录此账号。"))
                    );
                }
                list_for(runtime, PROVIDER, false)?;
            }
            Ok(())
        }
        AgyAuthCommand::List { json } => list_for(runtime, PROVIDER, json),
        AgyAuthCommand::ImportCurrent => {
            let account = runtime.block_on(manager.import_current())?;
            println!(
                "{}",
                success(&crate::t!(
                    format!("Collected {} ({})", account.label(), account.id),
                    format!("已收录 {} ({})", account.label(), account.id)
                ))
            );
            Ok(())
        }
        AgyAuthCommand::Switch { account_id } => {
            runtime.block_on(manager.switch_to(normalize_account_id(&account_id)?))?;
            println!("{}",success(crate::t!("Antigravity account switched. Restart Antigravity Desktop and existing CLI sessions.", "Antigravity 账号已切换。请重启 Antigravity 桌面应用和已有 CLI 会话。")));
            Ok(())
        }
        AgyAuthCommand::Remove { account_id, yes } => {
            remove_for(runtime, PROVIDER, &account_id, yes)
        }
        AgyAuthCommand::Login => {
            let device = runtime
                .block_on(AuthService::start_login(PROVIDER))
                .map_err(AppError::Message)?;
            println!(
                "{}:\n{}",
                crate::t!(
                    "Open this Google authorization URL",
                    "打开以下 Google 授权链接"
                ),
                device.verification_uri
            );
            let response = inquire::Password::new(crate::t!(
                "Paste the authorization code or callback URL",
                "粘贴授权码或回调 URL"
            ))
            .without_confirmation()
            .prompt();
            let result = match response {
                Ok(response) => runtime
                    .block_on(AuthService::submit_agy_login(
                        &device.device_code,
                        &response,
                    ))
                    .map_err(AppError::Message)
                    .and_then(|_| poll_until_authorized(runtime, &device)),
                Err(error) => Err(AppError::Message(error.to_string())),
            };
            runtime.block_on(AuthService::cancel_agy_login(&device.device_code));
            let account = result?;
            println!(
                "{}",
                success(&crate::t!(
                    format!("Signed in as {} ({})", account.login, account.id),
                    format!("已登录 {} ({})", account.login, account.id)
                ))
            );
            Ok(())
        }
    }
}

fn execute_codex(runtime: &tokio::runtime::Runtime, cmd: CodexAuthCommand) -> Result<(), AppError> {
    match cmd {
        CodexAuthCommand::Status { json } => status(runtime, json),
        CodexAuthCommand::List { json } => list_accounts(runtime, json),
        CodexAuthCommand::Login { json, account_id } => login(runtime, json, account_id.as_deref()),
        CodexAuthCommand::Default { account_id } => set_default(runtime, &account_id),
        CodexAuthCommand::Remove { account_id, yes } => remove_account(runtime, &account_id, yes),
        CodexAuthCommand::Logout { yes } => logout(runtime, yes),
        CodexAuthCommand::ResetQuota {
            account_id,
            credit_id,
            confirm,
            json,
        } => reset_quota(runtime, account_id, credit_id, confirm, json),
    }
}

fn execute_xai(runtime: &tokio::runtime::Runtime, cmd: XaiAuthCommand) -> Result<(), AppError> {
    match cmd {
        XaiAuthCommand::Status { json } => status_for(runtime, AUTH_PROVIDER_XAI_OAUTH, json),
        XaiAuthCommand::List { json } => list_for(runtime, AUTH_PROVIDER_XAI_OAUTH, json),
        XaiAuthCommand::Login => login_for(runtime, AUTH_PROVIDER_XAI_OAUTH),
        XaiAuthCommand::Default { account_id } => {
            set_default_for(runtime, AUTH_PROVIDER_XAI_OAUTH, &account_id)
        }
        XaiAuthCommand::Remove { account_id, yes } => {
            remove_for(runtime, AUTH_PROVIDER_XAI_OAUTH, &account_id, yes)
        }
        XaiAuthCommand::Logout { yes } => logout_for(runtime, AUTH_PROVIDER_XAI_OAUTH, yes),
    }
}

fn status_for(
    runtime: &tokio::runtime::Runtime,
    provider: &str,
    json: bool,
) -> Result<(), AppError> {
    let status = runtime
        .block_on(AuthService::get_status(provider))
        .map_err(AppError::Message)?;
    if json {
        println!(
            "{}",
            to_json(&status).map_err(|source| AppError::JsonSerialize { source })?
        );
    } else {
        println!(
            "{}: {}",
            info(crate::t!("Provider", "供应商")),
            match provider {
                AUTH_PROVIDER_XAI_OAUTH => "xAI (Grok) OAuth",
                _ => provider,
            }
        );
        if let Some(default_id) = status.default_account_id.as_ref() {
            println!(
                "{}: {}",
                info(crate::t!("Default account", "默认账号")),
                default_id
            );
        }
        if let Some(error) = status
            .migration_error
            .as_deref()
            .filter(|value| !value.trim().is_empty())
        {
            println!(
                "{}",
                warning(&crate::t!(
                    format!("Credential store error: {error}"),
                    format!("凭据存储错误：{error}")
                ))
            );
        } else if status.accounts.is_empty() {
            println!(
                "{}",
                info(crate::t!(
                    "No accounts signed in. Use `auth xai login`.",
                    "尚未登录账号。请使用 `auth xai login`。"
                ))
            );
        }
        print_accounts(&status.accounts);
    }
    Ok(())
}

fn list_for(runtime: &tokio::runtime::Runtime, provider: &str, json: bool) -> Result<(), AppError> {
    let accounts = runtime
        .block_on(AuthService::list_accounts(provider))
        .map_err(AppError::Message)?;
    if json {
        println!(
            "{}",
            to_json(&accounts).map_err(|source| AppError::JsonSerialize { source })?
        );
    } else {
        print_accounts(&accounts);
    }
    Ok(())
}

fn login_for(runtime: &tokio::runtime::Runtime, provider: &str) -> Result<(), AppError> {
    let device = runtime
        .block_on(AuthService::start_login(provider))
        .map_err(AppError::Message)?;
    print_device_instructions(&device);
    println!();
    println!(
        "{}",
        info(crate::t!("Waiting for authorization...", "正在等待授权…"))
    );
    let account = poll_until_authorized(runtime, &device)?;
    add_subscription_cards(provider);
    println!(
        "{}",
        success(&crate::t!(
            format!("Signed in as {} ({}).", account.login, account.id),
            format!("已登录为 {}（{}）。", account.login, account.id)
        ))
    );
    if provider == AUTH_PROVIDER_CODEX_OAUTH {
        // Store the account's peer catalog now, so the first route enable does
        // not depend on a separate Codex CLI login cache.
        if let Err(error) = runtime.block_on(crate::services::CodexOAuthService::get_models(Some(
            &account.id,
        ))) {
            log::debug!("refresh Codex model catalog after login failed: {error}");
        }
    }
    Ok(())
}

fn set_default_for(
    runtime: &tokio::runtime::Runtime,
    provider: &str,
    account_id: &str,
) -> Result<(), AppError> {
    let account_id = normalize_account_id(account_id)?;
    runtime
        .block_on(AuthService::set_default_account(provider, account_id))
        .map_err(AppError::Message)?;
    println!(
        "{}",
        success(&crate::t!(
            format!("Default xAI account: {account_id}"),
            format!("默认 xAI 账号：{account_id}")
        ))
    );
    Ok(())
}

fn remove_for(
    runtime: &tokio::runtime::Runtime,
    provider: &str,
    account_id: &str,
    yes: bool,
) -> Result<(), AppError> {
    let account_id = normalize_account_id(account_id)?;
    if !yes && !confirm(crate::t!("Remove this account?", "是否移除此账号？"))? {
        println!("{}", info(crate::t!("Aborted.", "已中止。")));
        return Ok(());
    }
    runtime
        .block_on(AuthService::remove_account(provider, account_id))
        .map_err(AppError::Message)?;
    println!(
        "{}",
        success(&crate::t!(
            format!("Removed account {account_id}."),
            format!("已移除账号 {account_id}。")
        ))
    );
    Ok(())
}

fn create_runtime() -> Result<tokio::runtime::Runtime, AppError> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|error| {
            AppError::Message(crate::t!(
                format!("failed to create async runtime: {error}"),
                format!("创建异步运行时失败：{error}")
            ))
        })
}

fn status(runtime: &tokio::runtime::Runtime, json: bool) -> Result<(), AppError> {
    let status = runtime
        .block_on(AuthService::get_status(AUTH_PROVIDER_CODEX_OAUTH))
        .map_err(AppError::Message)?;

    if json {
        println!(
            "{}",
            to_json(&status).map_err(|source| AppError::JsonSerialize { source })?
        );
        return Ok(());
    }

    println!(
        "{}",
        crate::t!(
            "Provider:      ChatGPT (Codex OAuth)".to_string(),
            "供应商：      ChatGPT (Codex OAuth)".to_string()
        )
    );
    println!(
        "{}",
        crate::t!(
            format!(
                "Authenticated: {}",
                if status.authenticated {
                    crate::t!("yes", "是")
                } else {
                    crate::t!("no", "否")
                }
            ),
            format!(
                "已认证：      {}",
                if status.authenticated {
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
                "Default:       {}",
                status.default_account_id.as_deref().unwrap_or("-")
            ),
            format!(
                "默认账号：    {}",
                status.default_account_id.as_deref().unwrap_or("-")
            )
        )
    );
    if let Some(error) = status
        .migration_error
        .as_deref()
        .filter(|value| !value.trim().is_empty())
    {
        println!(
            "{}",
            crate::t!(
                format!("Migration:     {error}"),
                format!("迁移：        {error}")
            )
        );
    }
    println!(
        "{}",
        crate::t!(
            format!("Accounts:      {}", status.accounts.len()),
            format!("账号数：      {}", status.accounts.len())
        )
    );

    if !status.accounts.is_empty() {
        println!();
        print_accounts(&status.accounts);
    }

    Ok(())
}

fn list_accounts(runtime: &tokio::runtime::Runtime, json: bool) -> Result<(), AppError> {
    let accounts = runtime
        .block_on(AuthService::list_accounts(AUTH_PROVIDER_CODEX_OAUTH))
        .map_err(AppError::Message)?;

    if json {
        println!(
            "{}",
            to_json(&accounts).map_err(|source| AppError::JsonSerialize { source })?
        );
        return Ok(());
    }

    if accounts.is_empty() {
        println!(
            "{}",
            info(crate::t!(
                "No ChatGPT accounts are signed in.",
                "尚未登录任何 ChatGPT 账号。"
            ))
        );
        return Ok(());
    }

    print_accounts(&accounts);
    Ok(())
}

fn login(
    runtime: &tokio::runtime::Runtime,
    json: bool,
    account_id: Option<&str>,
) -> Result<(), AppError> {
    let device = runtime
        .block_on(AuthService::start_login_for_account(
            AUTH_PROVIDER_CODEX_OAUTH,
            account_id,
        ))
        .map_err(AppError::Message)?;

    if json {
        eprintln!(
            "{}",
            crate::t!(
                format!(
                    "Open {} and enter code {}.",
                    device.verification_uri, device.user_code
                ),
                format!(
                    "打开 {} 并输入验证码 {}。",
                    device.verification_uri, device.user_code
                )
            )
        );
    } else {
        print_device_instructions(&device);
        println!();
        println!(
            "{}",
            info(crate::t!("Waiting for authorization...", "正在等待授权…"))
        );
    }

    let account = poll_until_authorized(runtime, &device)?;
    add_subscription_cards(AUTH_PROVIDER_CODEX_OAUTH);

    if json {
        let completed = LoginCompleted { device, account };
        println!(
            "{}",
            to_json(&completed).map_err(|source| AppError::JsonSerialize { source })?
        );
    } else {
        println!(
            "{}",
            success(&crate::t!(
                format!("Signed in as {} ({}).", account.login, account.id),
                format!("已登录为 {}（{}）。", account.login, account.id)
            ))
        );
    }

    Ok(())
}

/// A subscription other apps can use gets a card in each of them.
fn add_subscription_cards(provider: &str) {
    let Some(kind) = crate::domain::OAuthKind::from_legacy_provider_type(provider) else {
        return;
    };
    match crate::store::AppState::try_new()
        .and_then(|state| crate::services::ProviderService::add_subscription_cards(&state, kind))
    {
        Ok(apps) if !apps.is_empty() => {
            let names = apps.iter().map(|app| app.as_str()).collect::<Vec<_>>();
            eprintln!(
                "{}",
                info(&crate::t!(
                    format!("Added this subscription to: {}.", names.join(", ")),
                    format!("已在这些应用中添加此订阅：{}。", names.join(", "))
                ))
            );
        }
        Ok(_) => {}
        Err(error) => log::warn!("subscription cards: {error}"),
    }
}

fn poll_until_authorized(
    runtime: &tokio::runtime::Runtime,
    device: &ManagedAuthDeviceCodeResponse,
) -> Result<ManagedAuthAccount, AppError> {
    let expires_at = Instant::now() + Duration::from_secs(device.expires_in);
    let interval = Duration::from_secs(poll_interval_seconds(device.interval));

    loop {
        match runtime
            .block_on(AuthService::poll_for_account(
                &device.provider,
                &device.device_code,
            ))
            .map_err(AppError::Message)?
        {
            Some(account) => return Ok(account),
            None if Instant::now() >= expires_at => {
                return Err(AppError::Message(
                    crate::t!(
                        "Device code expired. Please try again.",
                        "设备验证码已过期，请重试。"
                    )
                    .to_string(),
                ));
            }
            None => runtime.block_on(sleep_for_next_poll(interval)),
        }
    }
}

async fn sleep_for_next_poll(interval: Duration) {
    tokio::time::sleep(interval).await;
}

fn poll_interval_seconds(server_interval: u64) -> u64 {
    server_interval.max(1)
}

fn set_default(runtime: &tokio::runtime::Runtime, account_id: &str) -> Result<(), AppError> {
    let account_id = normalize_account_id(account_id)?;
    runtime
        .block_on(AuthService::set_default_account(
            AUTH_PROVIDER_CODEX_OAUTH,
            account_id,
        ))
        .map_err(AppError::Message)?;
    println!(
        "{}",
        success(crate::t!(
            "Default ChatGPT account updated.",
            "已更新默认 ChatGPT 账号。"
        ))
    );
    Ok(())
}

fn remove_account(
    runtime: &tokio::runtime::Runtime,
    account_id: &str,
    yes: bool,
) -> Result<(), AppError> {
    let account_id = normalize_account_id(account_id)?;
    if !yes
        && !confirm(&crate::t!(
            format!("Remove ChatGPT account '{account_id}'?"),
            format!("是否移除 ChatGPT 账号“{account_id}”？")
        ))?
    {
        println!("{}", info(crate::t!("Cancelled.", "已取消。")));
        return Ok(());
    }

    runtime
        .block_on(AuthService::remove_account(
            AUTH_PROVIDER_CODEX_OAUTH,
            account_id,
        ))
        .map_err(AppError::Message)?;
    println!(
        "{}",
        success(crate::t!(
            "ChatGPT account removed.",
            "已移除 ChatGPT 账号。"
        ))
    );
    Ok(())
}

fn logout(runtime: &tokio::runtime::Runtime, yes: bool) -> Result<(), AppError> {
    logout_for(runtime, AUTH_PROVIDER_CODEX_OAUTH, yes)
}

fn logout_for(
    runtime: &tokio::runtime::Runtime,
    provider: &str,
    yes: bool,
) -> Result<(), AppError> {
    let (label, prompt) = if provider == AUTH_PROVIDER_XAI_OAUTH {
        (
            "xAI OAuth",
            crate::t!(
                "Remove all xAI OAuth authentication data?",
                "是否移除所有 xAI OAuth 认证数据？"
            ),
        )
    } else {
        (
            "ChatGPT Codex OAuth",
            crate::t!(
                "Remove all ChatGPT Codex OAuth authentication data?",
                "是否移除所有 ChatGPT Codex OAuth 认证数据？"
            ),
        )
    };
    if !yes && !confirm(prompt)? {
        println!("{}", info(crate::t!("Cancelled.", "已取消。")));
        return Ok(());
    }

    runtime
        .block_on(AuthService::logout(provider))
        .map_err(AppError::Message)?;
    println!(
        "{}",
        success(&crate::t!(
            format!("{label} authentication data removed."),
            format!("已移除 {label} 认证数据。")
        ))
    );
    Ok(())
}

fn normalize_account_id(account_id: &str) -> Result<&str, AppError> {
    let account_id = account_id.trim();
    if account_id.is_empty() {
        return Err(AppError::InvalidInput(
            crate::t!("account id cannot be empty", "账号 ID 不能为空").to_string(),
        ));
    }
    Ok(account_id)
}

fn confirm(message: &str) -> Result<bool, AppError> {
    inquire::Confirm::new(message)
        .with_default(false)
        .prompt()
        .map_err(|error| match error {
            inquire::error::InquireError::OperationCanceled
            | inquire::error::InquireError::OperationInterrupted => {
                AppError::Message("__cc_switch_auth_cancelled__".to_string())
            }
            other => AppError::Message(crate::t!(
                format!("Prompt failed: {other}"),
                format!("交互提示失败：{other}")
            )),
        })
        .or_else(|error| match error {
            AppError::Message(message) if message == "__cc_switch_auth_cancelled__" => Ok(false),
            other => Err(other),
        })
}

fn print_device_instructions(device: &ManagedAuthDeviceCodeResponse) {
    println!(
        "{}",
        crate::t!(
            format!("Open this URL: {}", device.verification_uri),
            format!("打开此网址：  {}", device.verification_uri)
        )
    );
    println!(
        "{}",
        crate::t!(
            format!("Enter code:    {}", device.user_code),
            format!("输入验证码：  {}", device.user_code)
        )
    );
    println!(
        "{}",
        crate::t!(
            format!("Expires in:    {} seconds", device.expires_in),
            format!("有效期：      {} 秒", device.expires_in)
        )
    );
}

fn print_accounts(accounts: &[ManagedAuthAccount]) {
    let mut table = create_table();
    table.set_header(vec![
        crate::t!("Default", "默认"),
        crate::t!("Login", "登录账号"),
        crate::t!("Account ID", "账号 ID"),
        crate::t!("Authenticated At", "认证时间"),
        crate::t!("Status", "状态"),
    ]);
    for account in accounts {
        table.add_row(vec![
            if account.is_default {
                crate::t!("yes", "是")
            } else {
                ""
            }
            .to_string(),
            account.login.clone(),
            account.id.clone(),
            account.authenticated_at.to_string(),
            if account.reauth_required {
                crate::t!("Reauthentication required", "需要重新认证")
            } else {
                crate::t!("Ready", "就绪")
            }
            .to_string(),
        ]);
    }
    println!("{table}");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn account_validation_error_follows_language() {
        for (language, expected) in [
            (crate::i18n::Language::English, "account id cannot be empty"),
            (crate::i18n::Language::Chinese, "账号 ID 不能为空"),
        ] {
            let _lang = crate::i18n::use_test_language(language);
            let AppError::InvalidInput(message) = normalize_account_id(" ").unwrap_err() else {
                panic!("invalid input");
            };
            assert_eq!(message, expected);
            assert_eq!(normalize_account_id(" acc-id ").unwrap(), "acc-id");
        }
    }

    #[test]
    fn poll_interval_uses_managed_auth_interval_without_extra_backoff() {
        assert_eq!(poll_interval_seconds(0), 1);
        assert_eq!(poll_interval_seconds(5), 5);
        assert_eq!(poll_interval_seconds(8), 8);
        assert_eq!(poll_interval_seconds(10), 10);
    }

    #[test]
    fn poll_sleep_runs_inside_cli_runtime() {
        let runtime = create_runtime().expect("create runtime");
        runtime.block_on(sleep_for_next_poll(Duration::from_millis(1)));
    }

    #[test]
    fn normalize_account_id_rejects_blank_values() {
        assert!(normalize_account_id("  \n").is_err());
        assert_eq!(normalize_account_id(" acc-123 ").unwrap(), "acc-123");
    }
}

fn reset_quota(
    runtime: &tokio::runtime::Runtime,
    account_id: Option<String>,
    credit_id: Option<String>,
    confirm: bool,
    json: bool,
) -> Result<(), AppError> {
    // Resolve the default exactly once: inspection and consumption must target the same account.
    let account_id = match account_id {
        Some(id) => normalize_account_id(&id)?.to_string(),
        None => runtime
            .block_on(AuthService::get_status(AUTH_PROVIDER_CODEX_OAUTH))
            .map_err(AppError::Message)?
            .default_account_id
            .ok_or_else(|| {
                AppError::localized(
                    "quota.reset.no_account",
                    "没有可用的 ChatGPT 账号",
                    "No ChatGPT account available",
                )
            })?,
    };
    let quota = runtime
        .block_on(AuthService::get_quota(
            AUTH_PROVIDER_CODEX_OAUTH,
            Some(&account_id),
        ))
        .map_err(AppError::Message)?;
    let selected_credit = super::quota_reset::select_credit(&quota, credit_id.as_deref())?;
    let available_count = quota
        .reset_credits
        .as_ref()
        .map(|s| s.available_count)
        .unwrap_or(0);
    let command = super::quota_reset::auth_confirmation(&account_id, &selected_credit.id)?;

    if !confirm {
        if json {
            let dry_run = serde_json::json!({
                "dryRun": true,
                "accountId": account_id,
                "confirmationCommand": command,
                "targetCredit": selected_credit,
                "availableCount": available_count,
                "message": crate::t!("To redeem this credit and reset rate limits, run again with --confirm.", "如需兑换此额度并重置速率限制，请加上 --confirm 再次运行。"),
            });
            println!(
                "{}",
                to_json(&dry_run).map_err(|source| AppError::JsonSerialize { source })?
            );
            return Ok(());
        }

        println!(
            "{}",
            highlight(crate::t!(
                "=== Rate Limit Reset Credit (Dry Run) ===",
                "=== 速率限制重置额度（预演） ==="
            ))
        );
        println!(
            "{}: {}",
            if crate::cli::i18n::is_chinese() {
                "账号 ID"
            } else {
                crate::t!("Account ID", "账号 ID")
            },
            account_id
        );
        println!(
            "{}",
            crate::t!(
                format!("Credit ID:       {}", selected_credit.id),
                format!("额度 ID：       {}", selected_credit.id)
            )
        );
        if let Some(title) = &selected_credit.title {
            println!(
                "{}",
                crate::t!(
                    format!("Title:           {}", title),
                    format!("标题：          {}", title)
                )
            );
        }
        if let Some(expires) = &selected_credit.expires_at {
            println!(
                "{}",
                crate::t!(
                    format!("Expires at:      {}", expires),
                    format!("到期时间：      {}", expires)
                )
            );
        }
        println!(
            "{}",
            crate::t!(
                format!("Available Cards: {}", available_count),
                format!("可用重置卡：    {}", available_count)
            )
        );
        println!();
        println!(
            "{}",
            warning(crate::t!(
                "⚠ Consuming a reset credit is permanent and cannot be undone.",
                "⚠ 消耗重置额度后无法撤销。"
            ))
        );
        println!(
            "{}",
            info(&format!(
                "{}\n  {command}",
                if crate::cli::i18n::is_chinese() {
                    "确认兑换此卡，请执行："
                } else {
                    "To consume this credit, run:"
                }
            ))
        );
        return Ok(());
    }

    let result = runtime
        .block_on(AuthService::reset_quota(
            AUTH_PROVIDER_CODEX_OAUTH,
            Some(&account_id),
            Some(&selected_credit.id),
        ))
        .map_err(AppError::Message)?;

    if json {
        println!(
            "{}",
            to_json(&result).map_err(|source| AppError::JsonSerialize { source })?
        );
        return Ok(());
    }

    println!(
        "{}",
        success(crate::t!(
            "✓ Rate limit reset credit successfully redeemed!",
            "✓ 速率限制重置额度兑换成功！"
        ))
    );
    println!(
        "{}",
        crate::t!(
            format!("Credit ID:         {}", result.credit_id),
            format!("额度 ID：         {}", result.credit_id)
        )
    );
    println!(
        "{}",
        crate::t!(
            format!("Redeem Request ID: {}", result.redeem_request_id),
            format!("兑换请求 ID：     {}", result.redeem_request_id)
        )
    );
    println!(
        "{}",
        crate::t!(
            format!("Upstream Code:     {}", result.code),
            format!("上游响应码：      {}", result.code)
        )
    );
    if let Some(win) = result.windows_reset {
        println!(
            "{}",
            crate::t!(
                format!("Windows Reset:     {}", win),
                format!("已重置窗口：      {}", win)
            )
        );
    }
    super::quota_reset::print_updated_quota(result.new_quota.as_ref());
    Ok(())
}
