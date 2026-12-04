use clap::Subcommand;

use crate::app_config::{AppType, McpApps, McpServer};
use crate::cli::commands::app_targets::{
    app_target_names, app_targets_or_default, parse_app_targets,
};
use crate::cli::ui::{create_table, error, highlight, info, success};
use crate::error::AppError;
use crate::services::McpService;
use crate::store::AppState;

#[derive(Subcommand)]
pub enum McpCommand {
    /// List all MCP servers
    List,
    /// Add a new MCP server (interactive)
    Add,
    /// Edit an MCP server
    Edit {
        /// Server ID to edit
        id: String,
    },
    /// Delete an MCP server
    Delete {
        /// Server ID to delete
        id: String,
    },
    /// Enable an MCP server for specific app(s)
    Enable {
        /// Server ID to enable
        id: String,
        /// Target apps. Accepts repeated values or comma-separated backend ids.
        #[arg(long, value_name = "APP[,APP]", value_delimiter = ',', num_args = 1)]
        apps: Vec<String>,
    },
    /// Disable an MCP server for specific app(s)
    Disable {
        /// Server ID to disable
        id: String,
        /// Target apps. Accepts repeated values or comma-separated backend ids.
        #[arg(long, value_name = "APP[,APP]", value_delimiter = ',', num_args = 1)]
        apps: Vec<String>,
    },
    /// Replace the app matrix for an MCP server
    SetApps {
        /// Server ID to update
        id: String,
        /// Complete enabled app list for this server
        #[arg(
            long,
            value_name = "APP[,APP]",
            required = true,
            value_delimiter = ',',
            num_args = 1
        )]
        apps: Vec<String>,
    },
    /// Validate a command is in PATH
    Validate {
        /// Command to validate
        command: String,
    },
    /// Sync MCP configuration across all supported apps
    Sync,
    /// Import MCP servers from all supported apps
    Import,
}

pub fn execute(cmd: McpCommand, app: Option<AppType>) -> Result<(), AppError> {
    let app_type = app.unwrap_or(AppType::Claude);
    if matches!(app_type, AppType::Pi) {
        return Err(AppError::InvalidInput(
            crate::t!("Pi does not support MCP management", "Pi 不支持 MCP 管理").to_string(),
        ));
    }

    match cmd {
        McpCommand::List => list_servers(app_type),
        McpCommand::Add => add_server(app_type),
        McpCommand::Edit { id } => edit_server(app_type, &id),
        McpCommand::Delete { id } => delete_server(&id),
        McpCommand::Enable { id, apps } => set_server_enabled(app_type, &id, &apps, true),
        McpCommand::Disable { id, apps } => set_server_enabled(app_type, &id, &apps, false),
        McpCommand::SetApps { id, apps } => set_server_apps(&id, &apps),
        McpCommand::Validate { command } => validate_command(&command),
        McpCommand::Sync => sync_servers(),
        McpCommand::Import => import_servers(),
    }
}

fn get_state() -> Result<AppState, AppError> {
    AppState::try_new()
}

fn list_servers(app_type: AppType) -> Result<(), AppError> {
    let state = get_state()?;
    let servers = McpService::get_all_servers(&state)?;

    if servers.is_empty() {
        println!(
            "{}",
            info(crate::t!("No MCP servers found.", "未找到 MCP 服务器。"))
        );
        println!(
            "{}",
            crate::t!(
                format!(
                    "Use 'cc-switch-tui mcp add' or 'cc-switch-tui mcp import' to add servers."
                ),
                format!(
                    "请使用 'cc-switch-tui mcp add' 或 'cc-switch-tui mcp import' 添加服务器。"
                )
            )
        );
        return Ok(());
    }

    // 创建表格
    let mut table = create_table();
    table.set_header(vec![
        "ID",
        crate::t!("Name", "名称"),
        "Claude",
        "Codex",
        "Gemini",
        "Grok",
        "OpenCode",
        "Hermes",
        crate::t!("Tags", "标签"),
    ]);

    // 按 ID 排序
    let mut server_list: Vec<_> = servers.into_iter().collect();
    server_list.sort_by(|(a, _), (b, _)| a.cmp(b));

    for (id, server) in server_list {
        let claude_marker = if server.apps.claude { "✓" } else { " " };
        let codex_marker = if server.apps.codex { "✓" } else { " " };
        let gemini_marker = if server.apps.gemini { "✓" } else { " " };
        let grok_marker = if server.apps.grokbuild { "✓" } else { " " };
        let opencode_marker = if server.apps.opencode { "✓" } else { " " };
        let hermes_marker = if server.apps.hermes { "✓" } else { " " };
        let tags = server.tags.join(", ");

        let row = vec![
            id.clone(),
            server.name.clone(),
            claude_marker.to_string(),
            codex_marker.to_string(),
            gemini_marker.to_string(),
            grok_marker.to_string(),
            opencode_marker.to_string(),
            hermes_marker.to_string(),
            tags,
        ];

        table.add_row(row);
    }

    println!("{}", table);
    println!(
        "{}",
        crate::t!(
            format!(
                "\n{} Viewing from: {} perspective",
                info("ℹ"),
                app_type.as_str()
            ),
            format!("\n{} 当前查看应用：{}", info("ℹ"), app_type.as_str())
        )
    );
    println!(
        "{}",
        crate::t!(
            format!("{} ✓ = Enabled for this app", info("→")),
            format!("{} ✓ = 已为此应用启用", info("→"))
        )
    );

    Ok(())
}

fn delete_server(id: &str) -> Result<(), AppError> {
    let state = get_state()?;

    // 检查服务器是否存在
    let servers = McpService::get_all_servers(&state)?;
    let server = servers.get(id).ok_or_else(|| {
        AppError::Message(crate::t!(
            format!("MCP server '{}' not found", id),
            format!("未找到 MCP 服务器 '{}'", id)
        ))
    })?;

    // 显示将要删除的服务器信息
    println!(
        "{}",
        highlight(crate::t!("Server to be deleted:", "将删除以下服务器："))
    );
    println!("ID:   {}", id);
    println!(
        "{}",
        crate::t!(
            format!("Name: {}", server.name),
            format!("名称：{}", server.name)
        )
    );

    let enabled_apps: Vec<&str> = vec![
        if server.apps.claude {
            Some("Claude")
        } else {
            None
        },
        if server.apps.codex {
            Some("Codex")
        } else {
            None
        },
        if server.apps.gemini {
            Some("Gemini")
        } else {
            None
        },
        if server.apps.grokbuild {
            Some("Grok Build")
        } else {
            None
        },
        if server.apps.opencode {
            Some("OpenCode")
        } else {
            None
        },
        if server.apps.hermes {
            Some("Hermes")
        } else {
            None
        },
    ]
    .into_iter()
    .flatten()
    .collect();

    if !enabled_apps.is_empty() {
        println!(
            "{}",
            crate::t!(
                format!("Enabled for: {}", enabled_apps.join(", ")),
                format!("已启用的应用：{}", enabled_apps.join(", "))
            )
        );
    }
    println!();

    // 确认删除
    let confirm = inquire::Confirm::new(&crate::t!(
        format!("Are you sure you want to delete MCP server '{}'?", id),
        format!("确定要删除 MCP 服务器 '{}' 吗？", id)
    ))
    .with_default(false)
    .prompt()
    .map_err(|e| {
        AppError::Message(crate::t!(
            format!("Prompt failed: {}", e),
            format!("交互提示失败：{}", e)
        ))
    })?;

    if !confirm {
        println!("{}", info(crate::t!("Cancelled.", "已取消。")));
        return Ok(());
    }

    // 执行删除
    let deleted = McpService::delete_server(&state, id)?;

    if deleted {
        println!(
            "{}",
            success(&crate::t!(
                format!("✓ Deleted MCP server '{}'", id),
                format!("✓ 已删除 MCP 服务器 '{}'", id)
            ))
        );
        if !enabled_apps.is_empty() {
            println!(
                "{}",
                info(&crate::t!(
                    format!("  Removed from: {}", enabled_apps.join(", ")),
                    format!("  已从以下应用移除：{}", enabled_apps.join(", "))
                ))
            );
        }
    } else {
        println!(
            "{}",
            error(&crate::t!(
                format!("Failed to delete server '{}'", id),
                format!("删除服务器 '{}' 失败", id)
            ))
        );
    }

    Ok(())
}

fn set_server_enabled(
    app_type: AppType,
    id: &str,
    raw_apps: &[String],
    enabled: bool,
) -> Result<(), AppError> {
    let state = get_state()?;
    let apps = app_targets_or_default(raw_apps, app_type, "MCP")?;

    // 检查服务器是否存在
    let servers = McpService::get_all_servers(&state)?;
    if !servers.contains_key(id) {
        return Err(AppError::Message(crate::t!(
            format!("MCP server '{}' not found", id),
            format!("未找到 MCP 服务器 '{}'", id)
        )));
    }

    for app in &apps {
        McpService::toggle_app(&state, id, app.clone(), enabled)?;
    }

    println!(
        "{}",
        success(&crate::t!(
            format!(
                "✓ {} MCP server '{}' for {}",
                if enabled {
                    crate::t!("Enabled", "启用")
                } else {
                    crate::t!("Disabled", "禁用")
                },
                id,
                app_target_names(&apps)
            ),
            format!(
                "✓ 已{} MCP 服务器 '{}'，应用：{}",
                if enabled {
                    crate::t!("Enabled", "启用")
                } else {
                    crate::t!("Disabled", "禁用")
                },
                id,
                app_target_names(&apps)
            )
        ))
    );
    println!(
        "{}",
        info(if enabled {
            crate::t!(
                "Note: Configuration has been synced to live file.",
                "说明：配置已同步到应用配置文件。"
            )
        } else {
            crate::t!(
                "Note: Configuration has been removed from live file.",
                "说明：配置已从应用配置文件移除。"
            )
        })
    );

    Ok(())
}

fn set_server_apps(id: &str, raw_apps: &[String]) -> Result<(), AppError> {
    let state = get_state()?;
    let targets = parse_app_targets(raw_apps, "MCP")?;
    let mut apps = McpApps::default();
    for target in &targets {
        apps.set_enabled_for(target, true);
    }

    if !McpService::set_apps(&state, id, apps)? {
        return Err(AppError::Message(crate::t!(
            format!("MCP server '{}' not found", id),
            format!("未找到 MCP 服务器 '{}'", id)
        )));
    }

    println!(
        "{}",
        success(&crate::t!(
            format!(
                "✓ Set MCP server '{}' apps to {}",
                id,
                app_target_names(&targets)
            ),
            format!(
                "✓ 已将 MCP 服务器 '{}' 的应用设置为 {}",
                id,
                app_target_names(&targets)
            )
        ))
    );
    println!(
        "{}",
        info(crate::t!(
            "Note: Synchronization follows each server's app enablement and skips apps that are not initialized.",
            "说明：同步遵循各服务器的应用启用设置，跳过尚未初始化的应用。"
        ))
    );

    Ok(())
}

fn sync_servers() -> Result<(), AppError> {
    let state = get_state()?;

    println!(
        "{}",
        info(crate::t!(
            "Syncing all enabled MCP servers...",
            "正在同步所有已启用的 MCP 服务器…"
        ))
    );

    McpService::sync_all_enabled(&state)?;

    println!(
        "{}",
        success(crate::t!(
            "✓ MCP synchronization completed for supported apps",
            "✓ 已完成受支持应用的 MCP 同步"
        ))
    );
    println!(
        "{}",
        info(crate::t!(
            "Note: Synchronization follows each server's app enablement and skips apps that are not initialized.",
            "说明：同步遵循各服务器的应用启用设置，跳过尚未初始化的应用。"
        ))
    );

    Ok(())
}

fn import_servers() -> Result<(), AppError> {
    let state = get_state()?;

    println!(
        "{}",
        info(crate::t!(
            "Importing MCP servers from supported app live configs...",
            "正在从支持的应用配置导入 MCP 服务器…"
        ))
    );

    let count = McpService::import_from_supported_apps(&state)?;

    if count > 0 {
        println!(
            "{}",
            success(&crate::t!(
                format!("✓ Imported {} MCP server(s) from supported apps", count),
                format!("✓ 已从支持的应用导入 {} 个 MCP 服务器", count)
            ))
        );
        println!(
            "{}",
            info(crate::t!(
                "Note: Servers have been added to unified configuration.",
                "说明：服务器已添加到统一配置。"
            ))
        );
    } else {
        println!(
            "{}",
            info(crate::t!(
                "No new MCP servers found in supported app configs.",
                "支持的应用配置中未发现新的 MCP 服务器。"
            ))
        );
    }

    Ok(())
}

fn add_server(_app_type: AppType) -> Result<(), AppError> {
    let mut apps = McpApps::default();
    apps.set_enabled_for(&_app_type, true);

    let template = McpServer {
        id: String::new(),
        name: String::new(),
        server: serde_json::json!({
            "command": "",
            "args": [],
        }),
        apps,
        description: None,
        homepage: None,
        docs: None,
        tags: vec![],
    };
    let initial = serde_json::to_string_pretty(&template).map_err(|e| {
        AppError::Message(crate::t!(
            format!("failed to serialize template: {e}"),
            format!("模板序列化失败：{e}")
        ))
    })?;

    println!(
        "{}",
        highlight(crate::t!("Add New MCP Server", "添加 MCP 服务器"))
    );
    println!(
        "{}",
        info(crate::t!(
            "Opening external editor...",
            "正在打开外部编辑器…"
        ))
    );
    let edited = crate::cli::editor::open_external_editor(&initial)?;

    let server: McpServer = serde_json::from_str(&edited).map_err(|e| {
        AppError::Message(crate::t!(
            format!("invalid JSON: {e}"),
            format!("JSON 格式无效：{e}")
        ))
    })?;
    if server.id.trim().is_empty() || server.name.trim().is_empty() {
        return Err(AppError::InvalidInput(
            crate::t!(
                "missing required fields: id, name",
                "缺少必填字段：id、name"
            )
            .to_string(),
        ));
    }

    // The external editor may stay open for a while, so load the latest state
    // only when the user is ready to submit.
    let state = get_state()?;
    if McpService::get_all_servers(&state)?.contains_key(server.id.trim()) {
        return Err(AppError::InvalidInput(crate::t!(
            format!("MCP server ID already exists: {}", server.id.trim()),
            format!("MCP 服务器 ID 已存在：{}", server.id.trim())
        )));
    }

    McpService::upsert_server(&state, server)?;

    println!(
        "{}",
        success(crate::t!("✓ MCP server saved", "✓ MCP 服务器已保存"))
    );
    println!(
        "{}",
        info(crate::t!(
            "Tip: Use 'cc-switch-tui mcp list' to view all servers.",
            "提示：使用 'cc-switch-tui mcp list' 查看所有服务器。"
        ))
    );
    Ok(())
}

fn edit_server(_app_type: AppType, id: &str) -> Result<(), AppError> {
    let state = get_state()?;
    let servers = McpService::get_all_servers(&state)?;
    let Some(existing) = servers.get(id).cloned() else {
        return Err(AppError::InvalidInput(crate::t!(
            format!("MCP server '{id}' not found"),
            format!("未找到 MCP 服务器 '{id}'")
        )));
    };

    let initial = serde_json::to_string_pretty(&existing).map_err(|e| {
        AppError::Message(crate::t!(
            format!("failed to serialize server: {e}"),
            format!("服务器配置序列化失败：{e}")
        ))
    })?;

    println!(
        "{}",
        info(&crate::t!(
            format!("Editing MCP server '{}'...", id),
            format!("正在编辑 MCP 服务器 '{}'…", id)
        ))
    );
    println!(
        "{}",
        info(crate::t!(
            "Opening external editor...",
            "正在打开外部编辑器…"
        ))
    );
    let edited = crate::cli::editor::open_external_editor(&initial)?;

    if edited.trim_end() == initial.trim_end() {
        println!(
            "{}",
            info(crate::t!("No changes detected.", "未检测到更改。"))
        );
        return Ok(());
    }

    let mut server: McpServer = serde_json::from_str(&edited).map_err(|e| {
        AppError::Message(crate::t!(
            format!("invalid JSON: {e}"),
            format!("JSON 格式无效：{e}")
        ))
    })?;
    server.id = id.to_string();
    if server.name.trim().is_empty() {
        return Err(AppError::InvalidInput(
            crate::t!("missing required field: name", "缺少必填字段：name").to_string(),
        ));
    }

    McpService::upsert_server(&state, server)?;

    println!(
        "{}",
        success(crate::t!("✓ MCP server updated", "✓ MCP 服务器已更新"))
    );
    Ok(())
}

fn validate_command(command: &str) -> Result<(), AppError> {
    println!(
        "{}",
        info(&crate::t!(
            format!("Validating command '{}'...", command),
            format!("正在验证命令 '{}'…", command)
        ))
    );

    // 检查命令是否在 PATH 中
    if which::which(command).is_ok() {
        println!(
            "{}",
            success(&crate::t!(
                format!("✓ Command '{}' is available in PATH", command),
                format!("✓ 命令 '{}' 可在 PATH 中找到", command)
            ))
        );
    } else {
        println!(
            "{}",
            error(&crate::t!(
                format!("✗ No executable command '{}' found in PATH", command),
                format!("✗ 在 PATH 中未找到可执行命令 '{}'", command)
            ))
        );
        println!(
            "{}",
            info(crate::t!(
                "Make sure the command is installed and accessible.",
                "请确认命令已安装且可访问。"
            ))
        );
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cli_language_global_pi_app_rejects_mcp_before_dispatch() {
        use crate::i18n::{use_test_language, Language};
        for (language, expected) in [
            (Language::English, "Pi does not support MCP management"),
            (Language::Chinese, "Pi 不支持 MCP 管理"),
        ] {
            let _language = use_test_language(language);
            let commands = [
                McpCommand::List,
                McpCommand::Add,
                McpCommand::Sync,
                McpCommand::Import,
                McpCommand::Validate {
                    command: "unused".into(),
                },
            ];
            for command in commands {
                let error =
                    execute(command, Some(AppType::Pi)).expect_err("Pi MCP must be rejected");
                assert!(matches!(error, AppError::InvalidInput(message) if message == expected));
            }
        }
    }
}
