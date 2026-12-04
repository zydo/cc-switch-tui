use crate::app_config::AppType;
use crate::cli::ui::{create_table, error, highlight, info, success};
use crate::database::Database;
use crate::error::AppError;
use crate::services::env_checker;
use crate::services::local_env_check::{check_local_environment, ToolCheckStatus};
use clap::Subcommand;
use serde_json::Value;
use std::path::Path;

#[derive(Subcommand)]
pub enum EnvCommand {
    /// Check for environment variable conflicts
    #[command(about = crate::t!("Check for environment variable conflicts", "检查环境变量冲突"), long_about = crate::t!("Check for environment variable conflicts", "检查环境变量冲突"))]
    Check,
    /// List all relevant environment variables
    #[command(about = crate::t!("List all relevant environment variables", "列出所有相关环境变量"), long_about = crate::t!("List all relevant environment variables", "列出所有相关环境变量"))]
    List,
    /// Check whether supported app CLIs are installed locally
    #[command(about = crate::t!("Check whether supported app CLIs are installed locally", "检查受支持应用的 CLI 是否已在本地安装"), long_about = crate::t!("Check whether supported app CLIs are installed locally", "检查受支持应用的 CLI 是否已在本地安装"))]
    Tools,
}

pub fn execute(cmd: EnvCommand, app: Option<AppType>) -> Result<(), AppError> {
    let app_type = app.unwrap_or(AppType::Claude);

    match cmd {
        EnvCommand::Check => check_conflicts(app_type),
        EnvCommand::List => list_env_vars(app_type),
        EnvCommand::Tools => check_local_tools(),
    }
}

fn check_conflicts(app_type: AppType) -> Result<(), AppError> {
    let app_str = app_type.as_str();

    println!(
        "\n{}",
        highlight(&crate::t!(
            format!("Checking Environment Variables for {}", app_str),
            format!("检查 {} 的环境变量", app_str)
        ))
    );
    println!("{}", "═".repeat(60));

    // 检测冲突
    let conflicts = env_checker::check_env_conflicts(app_str).map_err(|e| {
        AppError::Message(crate::t!(
            format!("Failed to check environment variables: {}", e),
            format!("检查环境变量失败：{}", e)
        ))
    })?;

    if conflicts.is_empty() {
        println!(
            "\n{}",
            success(crate::t!(
                "✓ No environment variable conflicts detected",
                "✓ 未发现环境变量冲突"
            ))
        );
    } else {
        // 显示冲突
        println!(
            "\n{}",
            error(&crate::t!(
                format!(
                    "⚠ Found {} environment variable(s) that may conflict:",
                    conflicts.len()
                ),
                format!("⚠ 发现 {} 个可能冲突的环境变量：", conflicts.len())
            ))
        );
        println!();

        let mut table = create_table();
        table.set_header(vec![
            crate::t!("Variable", "变量"),
            crate::t!("Value", "值"),
            crate::t!("Source Type", "来源类型"),
            crate::t!("Source Location", "来源位置"),
        ]);

        for conflict in &conflicts {
            let value_display = truncate_value(&conflict.var_value, 30);

            table.add_row(vec![
                conflict.var_name.as_str(),
                &value_display,
                source_type_label(&conflict.source_type),
                conflict.source_path.as_str(),
            ]);
        }

        println!("{}", table);
        println!();
        println!(
            "{}",
            info(crate::t!(
                "These environment variables may override CC-Switch TUI's configuration.",
                "这些环境变量可能覆盖 CC-Switch TUI 的配置。"
            ))
        );
        println!(
            "{}",
            info(crate::t!(
                "Please manually remove them from your shell config files or system settings.",
                "请从 shell 配置文件或系统设置中手动移除这些变量。"
            ))
        );
    }

    run_app_doctor(&app_type)?;

    Ok(())
}

fn run_app_doctor(app_type: &AppType) -> Result<(), AppError> {
    println!(
        "\n{}",
        highlight(crate::t!("Configuration Doctor", "配置诊断"))
    );
    println!("{}", "─".repeat(60));

    match app_type {
        AppType::Claude => check_claude_doctor(),
        AppType::Codex => check_codex_doctor(),
        AppType::Gemini => check_gemini_doctor(),
        AppType::OpenCode
        | AppType::Hermes
        | AppType::OpenClaw
        | AppType::Agy
        | AppType::GrokBuild
        | AppType::Pi => {
            println!(
                "{}",
                info(&crate::t!(
                    format!(
                        "No app-specific doctor checks are implemented for {} yet.",
                        app_type.as_str()
                    ),
                    format!("暂未实现 {} 的专用配置检查。", app_type.as_str())
                ))
            );
            Ok(())
        }
    }
}

fn check_claude_doctor() -> Result<(), AppError> {
    let db = Database::open_readonly_current_schema()?;
    let current = crate::settings::get_effective_current_provider(&db, &AppType::Claude)?;
    let live_path = crate::config::get_claude_settings_path();
    let mcp_path = crate::config::get_claude_mcp_path();

    let mut rows = Vec::new();
    rows.push(check_file_exists("Claude settings.json", &live_path));
    rows.push(check_claude_onboarding(&mcp_path));

    match current {
        Some(provider_id) => {
            rows.push(ok_row(
                crate::t!("Current provider", "当前供应商"),
                provider_id.clone(),
            ));
            match db.get_provider_by_id(&provider_id, AppType::Claude.as_str())? {
                Some(provider) => {
                    rows.extend(check_claude_provider_settings(&provider.settings_config));
                }
                None => rows.push(warn_row(
                    crate::t!("Provider record", "供应商记录"),
                    crate::t!(
                        format!("current provider '{provider_id}' is missing from database"),
                        format!("数据库中缺少当前供应商“{provider_id}”")
                    ),
                )),
            }
        }
        None => rows.push(warn_row(
            crate::t!("Current provider", "当前供应商"),
            crate::t!(
                "no current Claude provider selected",
                "尚未选择 Claude 供应商"
            )
            .to_string(),
        )),
    }

    print_doctor_rows(rows);
    Ok(())
}

fn check_codex_doctor() -> Result<(), AppError> {
    let db = Database::open_readonly_current_schema()?;
    let current = crate::settings::get_effective_current_provider(&db, &AppType::Codex)?;
    let auth_path = crate::codex_config::get_codex_auth_path();
    let config_path = crate::codex_config::get_codex_config_path();

    let mut rows = vec![
        check_file_exists("Codex auth.json", &auth_path),
        check_file_exists("Codex config.toml", &config_path),
    ];

    match current {
        Some(provider_id) => rows.push(ok_row(
            crate::t!("Current provider", "当前供应商"),
            provider_id,
        )),
        None => rows.push(warn_row(
            crate::t!("Current provider", "当前供应商"),
            crate::t!(
                "no current Codex provider selected",
                "尚未选择 Codex 供应商"
            )
            .to_string(),
        )),
    }

    print_doctor_rows(rows);
    Ok(())
}

fn check_gemini_doctor() -> Result<(), AppError> {
    let db = Database::open_readonly_current_schema()?;
    let current = crate::settings::get_effective_current_provider(&db, &AppType::Gemini)?;
    let env_path = crate::gemini_config::get_gemini_env_path();
    let settings_path = crate::gemini_config::get_gemini_settings_path();

    let mut rows = vec![
        check_file_exists("Gemini .env", &env_path),
        check_file_exists("Gemini settings.json", &settings_path),
    ];

    match current {
        Some(provider_id) => rows.push(ok_row(
            crate::t!("Current provider", "当前供应商"),
            provider_id,
        )),
        None => rows.push(warn_row(
            crate::t!("Current provider", "当前供应商"),
            crate::t!(
                "no current Gemini provider selected",
                "尚未选择 Gemini 供应商"
            )
            .to_string(),
        )),
    }

    print_doctor_rows(rows);
    Ok(())
}

fn check_file_exists(label: &'static str, path: &Path) -> DoctorRow {
    if path.exists() {
        ok_row(label, path.display().to_string())
    } else {
        warn_row(
            label,
            crate::t!(
                format!("missing: {}", path.display()),
                format!("不存在：{}", path.display())
            ),
        )
    }
}

fn check_claude_onboarding(path: &Path) -> DoctorRow {
    if !path.exists() {
        return warn_row(
            crate::t!("Claude onboarding", "Claude 首次使用引导"),
            crate::t!(
                format!("{} is missing; first-run prompt may appear", path.display()),
                format!("{} 不存在；可能出现首次使用提示", path.display())
            ),
        );
    }

    match crate::config::read_json_file::<Value>(path) {
        Ok(value) if value.get("hasCompletedOnboarding").and_then(Value::as_bool) == Some(true) => {
            ok_row(
                crate::t!("Claude onboarding", "Claude 首次使用引导"),
                "hasCompletedOnboarding=true".to_string(),
            )
        }
        Ok(_) => warn_row(
            crate::t!("Claude onboarding", "Claude 首次使用引导"),
            crate::t!(
                "hasCompletedOnboarding is not true; first-run prompt may appear",
                "hasCompletedOnboarding 未设为 true；可能出现首次使用提示"
            )
            .to_string(),
        ),
        Err(error) => warn_row(
            crate::t!("Claude onboarding", "Claude 首次使用引导"),
            crate::t!(
                format!("cannot read {}: {error}", path.display()),
                format!("无法读取 {}：{error}", path.display())
            ),
        ),
    }
}

fn check_claude_provider_settings(settings: &Value) -> Vec<DoctorRow> {
    let mut rows = Vec::new();
    let env = settings.get("env").and_then(Value::as_object);
    let auth_token = env
        .and_then(|env| env.get("ANTHROPIC_AUTH_TOKEN"))
        .and_then(Value::as_str)
        .unwrap_or("");
    let api_key = env
        .and_then(|env| env.get("ANTHROPIC_API_KEY"))
        .and_then(Value::as_str)
        .unwrap_or("");
    let base_url = env
        .and_then(|env| env.get("ANTHROPIC_BASE_URL"))
        .and_then(Value::as_str)
        .unwrap_or("");

    if auth_token.trim().is_empty() && api_key.trim().is_empty() {
        rows.push(warn_row(
            crate::t!("Claude auth env", "Claude 认证环境变量"),
            crate::t!(
                "ANTHROPIC_AUTH_TOKEN/ANTHROPIC_API_KEY are empty; Claude may ask to login",
                "ANTHROPIC_AUTH_TOKEN/ANTHROPIC_API_KEY 为空；Claude 可能要求登录"
            )
            .to_string(),
        ));
    } else if auth_token.trim().is_empty()
        && env.is_some_and(|env| env.contains_key("ANTHROPIC_AUTH_TOKEN"))
    {
        rows.push(warn_row(
            crate::t!("Claude auth env", "Claude 认证环境变量"),
            crate::t!(
                "ANTHROPIC_AUTH_TOKEN is present but empty; remove it or set a token",
                "ANTHROPIC_AUTH_TOKEN 已设置但值为空；请移除或填入令牌"
            )
            .to_string(),
        ));
    } else {
        rows.push(ok_row(
            crate::t!("Claude auth env", "Claude 认证环境变量"),
            crate::t!("token/key is configured", "已配置令牌或密钥").to_string(),
        ));
    }

    if base_url.trim().is_empty() {
        rows.push(warn_row(
            crate::t!("Claude base URL", "Claude 基础 URL"),
            crate::t!(
                "ANTHROPIC_BASE_URL is empty; official Claude endpoint/auth will be used",
                "ANTHROPIC_BASE_URL 为空；将使用 Claude 官方端点和认证"
            )
            .to_string(),
        ));
    } else if is_probably_url(base_url) {
        rows.push(ok_row(
            crate::t!("Claude base URL", "Claude 基础 URL"),
            base_url.to_string(),
        ));
    } else {
        rows.push(warn_row(
            crate::t!("Claude base URL", "Claude 基础 URL"),
            crate::t!(
                format!("ANTHROPIC_BASE_URL does not look like a URL: {base_url}"),
                format!("ANTHROPIC_BASE_URL 不是有效的 URL：{base_url}")
            ),
        ));
    }

    rows
}

#[derive(Debug)]
struct DoctorRow {
    status: &'static str,
    check: &'static str,
    detail: String,
}

fn ok_row(check: &'static str, detail: String) -> DoctorRow {
    DoctorRow {
        status: crate::t!("ok", "正常"),
        check,
        detail,
    }
}

fn warn_row(check: &'static str, detail: String) -> DoctorRow {
    DoctorRow {
        status: crate::t!("warn", "警告"),
        check,
        detail,
    }
}

fn print_doctor_rows(rows: Vec<DoctorRow>) {
    let mut table = create_table();
    table.set_header(vec![
        crate::t!("Status", "状态"),
        crate::t!("Check", "检查项"),
        crate::t!("Detail", "详情"),
    ]);
    for row in rows {
        table.add_row(vec![row.status, row.check, row.detail.as_str()]);
    }
    println!("{}", table);
}

fn is_probably_url(value: &str) -> bool {
    value.starts_with("http://") || value.starts_with("https://")
}

fn truncate_value(value: &str, max_len: usize) -> String {
    if value.chars().count() > max_len {
        let prefix: String = value.chars().take(max_len.saturating_sub(3)).collect();
        format!("{prefix}...")
    } else {
        value.to_string()
    }
}

fn list_env_vars(app_type: AppType) -> Result<(), AppError> {
    let app_str = app_type.as_str();

    println!(
        "\n{}",
        highlight(&crate::t!(
            format!("Environment Variables for {}", app_str),
            format!("{} 的环境变量", app_str)
        ))
    );
    println!("{}", "═".repeat(60));

    // 获取所有相关环境变量
    let conflicts = env_checker::check_env_conflicts(app_str).map_err(|e| {
        AppError::Message(crate::t!(
            format!("Failed to list environment variables: {}", e),
            format!("列出环境变量失败：{}", e)
        ))
    })?;

    if conflicts.is_empty() {
        println!(
            "\n{}",
            info(crate::t!(
                "No related environment variables found.",
                "未发现相关环境变量。"
            ))
        );
        return Ok(());
    }

    println!(
        "{}",
        crate::t!(
            format!("\n{} environment variable(s) found:\n", conflicts.len()),
            format!("\n发现 {} 个环境变量：\n", conflicts.len())
        )
    );

    let mut table = create_table();
    table.set_header(vec![
        crate::t!("Variable", "变量"),
        crate::t!("Value", "值"),
        crate::t!("Source Type", "来源类型"),
        crate::t!("Source Location", "来源位置"),
    ]);

    for conflict in &conflicts {
        table.add_row(vec![
            conflict.var_name.as_str(),
            conflict.var_value.as_str(),
            source_type_label(&conflict.source_type),
            conflict.source_path.as_str(),
        ]);
    }

    println!("{}", table);

    Ok(())
}

fn check_local_tools() -> Result<(), AppError> {
    let results = check_local_environment();

    println!(
        "\n{}",
        highlight(crate::t!("Local CLI Tools", "本地 CLI 工具"))
    );
    println!("{}", "═".repeat(60));

    let mut table = create_table();
    table.set_header(vec![crate::t!("Tool", "工具"), crate::t!("Status", "状态")]);
    for result in results {
        table.add_row(vec![
            result.display_name.to_string(),
            tool_status_summary(&result.status),
        ]);
    }

    println!("{}", table);

    Ok(())
}

fn source_type_label(source: &str) -> &str {
    match source {
        "system" => crate::t!("system", "系统"),
        "file" => crate::t!("file", "文件"),
        other => other,
    }
}

fn tool_status_summary(status: &ToolCheckStatus) -> String {
    match status {
        ToolCheckStatus::Ok { version } => {
            crate::t!(format!("ok ({version})"), format!("正常（{version}）"))
        }
        ToolCheckStatus::NotInstalledOrNotExecutable => {
            crate::t!("not installed or not executable", "未安装或不可执行").to_string()
        }
        ToolCheckStatus::VersionUnavailable { reason } => {
            crate::t!(
                format!("installed; version unavailable ({reason})"),
                format!("已安装；无法获取版本（{reason}）")
            )
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn env_cli_language_status_and_help_follow_selected_language() {
        use crate::i18n::{use_test_language, Language};
        for (language, missing, source, help_text) in [
            (
                Language::English,
                "not installed or not executable",
                "file",
                "Check for environment variable conflicts",
            ),
            (
                Language::Chinese,
                "未安装或不可执行",
                "文件",
                "检查环境变量冲突",
            ),
        ] {
            let _language = use_test_language(language);
            assert_eq!(
                tool_status_summary(&ToolCheckStatus::NotInstalledOrNotExecutable),
                missing
            );
            assert_eq!(super::source_type_label("file"), source);
            let mut command = <super::EnvCommand as clap::Subcommand>::augment_subcommands(
                clap::Command::new("env"),
            );
            assert!(command.render_long_help().to_string().contains(help_text));
        }
    }

    use super::tool_status_summary;
    use crate::services::local_env_check::ToolCheckStatus;

    #[test]
    fn tool_status_summary_formats_ok_version() {
        let summary = tool_status_summary(&ToolCheckStatus::Ok {
            version: "1.2.3".to_string(),
        });

        assert_eq!(summary, "ok (1.2.3)");
    }

    #[test]
    fn tool_status_summary_formats_missing_tool() {
        let summary = tool_status_summary(&ToolCheckStatus::NotInstalledOrNotExecutable);

        assert_eq!(summary, "not installed or not executable");
    }

    #[test]
    fn tool_status_summary_keeps_unavailable_version_distinct_from_missing_tool() {
        let summary = tool_status_summary(&ToolCheckStatus::VersionUnavailable {
            reason: "version check timed out after 10s".to_string(),
        });

        assert_eq!(
            summary,
            "installed; version unavailable (version check timed out after 10s)"
        );
    }

    #[test]
    fn truncate_value_handles_multibyte_text() {
        assert_eq!(super::truncate_value("中文中文中文", 5), "中文...");
    }
}

#[cfg(test)]
mod message_audit_regressions {
    #[test]
    fn message_audit_cli_preserves_not_executable_state() {
        let _lang = crate::i18n::use_test_language(crate::i18n::Language::English);
        let value = super::tool_status_summary(
            &crate::services::local_env_check::ToolCheckStatus::NotInstalledOrNotExecutable,
        );
        assert!(value.contains("not executable"), "{value}");
    }
}
