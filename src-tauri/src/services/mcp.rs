use std::collections::HashMap;

use crate::app_config::{AppType, McpApps, McpServer, MultiAppConfig};
use crate::error::AppError;
use crate::mcp;
use crate::store::AppState;

/// MCP 相关业务逻辑（v3.7.0 统一结构）
pub struct McpService;

enum Edit {
    Upsert(Box<McpServer>),
    Toggle(AppType, bool),
    SetApps(McpApps),
    Delete,
}

impl McpService {
    pub(crate) const APPS: [AppType; 7] = [
        AppType::Claude,
        AppType::Codex,
        AppType::Gemini,
        AppType::GrokBuild,
        AppType::OpenCode,
        AppType::Hermes,
        AppType::Agy,
    ];

    pub fn supported_mcp_apps() -> impl Iterator<Item = AppType> {
        Self::APPS.into_iter()
    }

    /// 获取所有 MCP 服务器（统一结构）
    pub fn get_all_servers(state: &AppState) -> Result<HashMap<String, McpServer>, AppError> {
        let cfg = state.config.read()?;

        // 如果是新结构，直接返回
        if let Some(servers) = &cfg.mcp.servers {
            return Ok(servers.clone());
        }

        // 理论上不应该走到这里，因为 load 时会自动迁移
        Err(AppError::localized(
            "mcp.old_structure",
            "检测到旧版 MCP 结构，请重启应用完成迁移",
            "Old MCP structure detected, please restart app to complete migration",
        ))
    }

    pub fn upsert_server(state: &AppState, server: McpServer) -> Result<(), AppError> {
        let id = server.id.clone();
        Self::edit(state, &id, Edit::Upsert(Box::new(server))).map(|_| ())
    }

    fn pending_removal(state: &AppState, id: &str) -> Result<Option<Vec<AppType>>, AppError> {
        state
            .db
            .get_setting(&crate::Database::mcp_removal_key(id))?
            .map(|value| {
                serde_json::from_str::<Vec<AppType>>(&value)
                    .map_err(|e| AppError::Database(e.to_string()))
            })
            .transpose()
    }

    pub fn delete_server(state: &AppState, id: &str) -> Result<bool, AppError> {
        Self::edit(state, id, Edit::Delete)
    }

    pub fn toggle_app(
        state: &AppState,
        id: &str,
        app: AppType,
        enabled: bool,
    ) -> Result<(), AppError> {
        Self::edit(state, id, Edit::Toggle(app, enabled)).map(|_| ())
    }

    pub fn set_apps(state: &AppState, id: &str, apps: McpApps) -> Result<bool, AppError> {
        Self::edit(state, id, Edit::SetApps(apps))
    }

    /// Commit the desired state and cleanup targets together. A retry can
    /// finish a failed removal even when the desired flag is already off.
    fn edit(state: &AppState, id: &str, edit: Edit) -> Result<bool, AppError> {
        let mut cfg = state.config.write()?;
        let existing = cfg.mcp.servers.as_ref().and_then(|servers| servers.get(id));
        let before = existing
            .map(|server| server.apps.clone())
            .unwrap_or_default();
        let delete = matches!(edit, Edit::Delete);
        let mut refresh = Vec::new();
        let mut pending = Self::pending_removal(state, id)?.unwrap_or_default();
        let server = match edit {
            Edit::Upsert(server) => {
                refresh = server.apps.enabled_apps();
                *server
            }
            _ => {
                let Some(mut server) = existing.cloned() else {
                    return Ok(false);
                };
                match edit {
                    Edit::Delete => server.apps = McpApps::default(),
                    Edit::SetApps(apps) => server.apps = apps,
                    Edit::Toggle(app, enabled) => {
                        server.apps.set_enabled_for(&app, enabled);
                        if enabled {
                            refresh.push(app);
                        } else if !pending.contains(&app) {
                            pending.push(app);
                        }
                    }
                    Edit::Upsert(_) => unreachable!(),
                }
                server
            }
        };
        pending.retain(|app| !server.apps.is_enabled_for(app));
        for app in Self::supported_mcp_apps() {
            if before.is_enabled_for(&app)
                && !server.apps.is_enabled_for(&app)
                && !pending.contains(&app)
            {
                pending.push(app);
            } else if !before.is_enabled_for(&app)
                && server.apps.is_enabled_for(&app)
                && !refresh.contains(&app)
            {
                refresh.push(app);
            }
        }
        state
            .db
            .commit_mcp_edit(&mut cfg, id, Some(server.clone()), &pending)?;
        let mut failures = Vec::new();
        let mut failed_removals = Vec::new();
        for app in &pending {
            if let Err(err) = Self::remove_server_from_app(state, id, app) {
                failures.push(format!("{app}: {err}"));
                failed_removals.push(app.clone());
            }
        }
        for app in refresh {
            if let Err(err) = Self::sync_server_to_app_internal(&cfg, &server, &app) {
                failures.push(format!("{app}: {err}"));
            }
        }
        if delete && failures.is_empty() {
            state.db.commit_mcp_edit(&mut cfg, id, None, &[])?;
        } else if failed_removals.len() != pending.len() {
            state
                .db
                .commit_mcp_edit(&mut cfg, id, Some(server), &failed_removals)?;
        }
        if failures.is_empty() {
            Ok(true)
        } else {
            Err(AppError::Message(crate::t!(
                format!(
                    "MCP settings saved. Repair the live configuration and retry sync. {}",
                    failures.join(", ")
                ),
                format!(
                    "MCP 设置已保存。请修复实时配置后重试同步。{}",
                    failures.join(", ")
                )
            )))
        }
    }

    /// 将 MCP 服务器同步到指定应用
    fn sync_server_to_app(
        state: &AppState,
        server: &McpServer,
        app: &AppType,
    ) -> Result<(), AppError> {
        let cfg = state.config.read()?;
        Self::sync_server_to_app_internal(&cfg, server, app)
    }

    fn sync_server_to_app_internal(
        cfg: &MultiAppConfig,
        server: &McpServer,
        app: &AppType,
    ) -> Result<(), AppError> {
        match app {
            AppType::Claude => {
                mcp::sync_single_server_to_claude(cfg, &server.id, &server.server)?;
            }
            AppType::Codex => {
                mcp::sync_single_server_to_codex(cfg, &server.id, &server.server)?;
            }
            AppType::Gemini => {
                mcp::sync_single_server_to_gemini(cfg, &server.id, &server.server)?;
            }
            AppType::Agy => crate::agy_config::sync_mcp(&server.id, Some(&server.server))?,
            AppType::GrokBuild => {
                mcp::sync_single_server_to_grokbuild(cfg, &server.id, &server.server)?;
            }
            AppType::OpenCode => {
                mcp::sync_single_server_to_opencode(cfg, &server.id, &server.server)?;
            }
            AppType::Hermes => {
                mcp::sync_single_server_to_hermes(cfg, &server.id, &server.server)?;
            }
            AppType::OpenClaw => {}
            AppType::Pi => {}
        }
        Ok(())
    }

    fn remove_server_from_app(_state: &AppState, id: &str, app: &AppType) -> Result<(), AppError> {
        match app {
            AppType::Claude => mcp::remove_server_from_claude(id)?,
            AppType::Codex => mcp::remove_server_from_codex(id)?,
            AppType::Gemini => mcp::remove_server_from_gemini(id)?,
            AppType::GrokBuild => mcp::remove_server_from_grokbuild(id)?,
            AppType::Agy => crate::agy_config::sync_mcp(id, None)?,
            AppType::OpenCode => mcp::remove_server_from_opencode(id)?,
            AppType::Hermes => mcp::remove_server_from_hermes(id)?,
            AppType::OpenClaw => {}
            AppType::Pi => {}
        }
        Ok(())
    }

    /// 手动同步所有启用的 MCP 服务器到对应的应用。
    ///
    /// Best-effort：单个应用投影失败不阻断其余应用。各应用的 live 文件互相独立，
    /// 一处损坏没有理由让其它应用的 MCP 状态保持陈旧。全部执行完后聚合错误，
    /// 保留调用方对部分失败的可见性。
    pub fn sync_all_enabled(state: &AppState) -> Result<(), AppError> {
        let servers = state.db.get_all_mcp_servers()?;

        let mut failures = Vec::new();
        for app in Self::supported_mcp_apps() {
            if let Err(err) = Self::project_servers_to_app(state, &servers, &app) {
                log::warn!("同步 MCP 到 {app:?} 失败: {err}");
                failures.push(format!("{}: {err}", app.as_str()));
            }
        }

        if failures.is_empty() {
            Ok(())
        } else {
            Err(AppError::Message(crate::t!(
                format!(
                    "MCP synchronization failed for some apps: {}",
                    failures.join("; ")
                ),
                format!("部分应用 MCP 同步失败: {}", failures.join("; "))
            )))
        }
    }

    /// 只把启用状态投影到单个应用。某个应用的 live 被整体重写后用它做
    /// 定向重投影，避免把无关应用的失败面牵连进目标应用的关键路径。
    pub fn sync_enabled_for_app(state: &AppState, app: &AppType) -> Result<(), AppError> {
        let servers = state.db.get_all_mcp_servers()?;
        Self::project_servers_to_app(state, &servers, app)
    }

    fn project_servers_to_app(
        state: &AppState,
        servers: &indexmap::IndexMap<String, McpServer>,
        app: &AppType,
    ) -> Result<(), AppError> {
        for server in servers.values() {
            if server.apps.is_enabled_for(app) {
                Self::sync_server_to_app(state, server, app)?;
            } else if Self::pending_removal(state, &server.id)?
                .is_none_or(|apps| apps.contains(app))
            {
                Self::remove_server_from_app(state, &server.id, app)?;
            }
        }

        Ok(())
    }

    // ========================================================================
    // 兼容层：支持旧的 v3.6.x 命令（已废弃，将在 v4.0 移除）
    // ========================================================================

    /// [已废弃] 获取指定应用的 MCP 服务器（兼容旧 API）
    #[deprecated(since = "3.7.0", note = "Use get_all_servers instead")]
    pub fn get_servers(
        state: &AppState,
        app: AppType,
    ) -> Result<HashMap<String, serde_json::Value>, AppError> {
        let all_servers = Self::get_all_servers(state)?;
        let mut result = HashMap::new();

        for (id, server) in all_servers {
            if server.apps.is_enabled_for(&app) {
                result.insert(id, server.server);
            }
        }

        Ok(result)
    }

    /// [已废弃] 设置 MCP 服务器在指定应用的启用状态（兼容旧 API）
    #[deprecated(since = "3.7.0", note = "Use toggle_app instead")]
    pub fn set_enabled(
        state: &AppState,
        app: AppType,
        id: &str,
        enabled: bool,
    ) -> Result<bool, AppError> {
        Self::toggle_app(state, id, app, enabled)?;
        Ok(true)
    }

    /// [已废弃] 同步启用的 MCP 到指定应用（兼容旧 API）
    #[deprecated(since = "3.7.0", note = "Use sync_all_enabled instead")]
    pub fn sync_enabled(state: &AppState, app: AppType) -> Result<(), AppError> {
        let servers = state.db.get_all_mcp_servers()?;

        for server in servers.values() {
            if server.apps.is_enabled_for(&app) {
                Self::sync_server_to_app(state, server, &app)?;
            }
        }

        Ok(())
    }

    /// 从 Claude 导入 MCP（v3.7.0 已更新为统一结构）
    pub fn import_from_claude(state: &AppState) -> Result<usize, AppError> {
        let mut cfg = state.config.write()?;
        let count = mcp::import_from_claude(&mut cfg)?;
        drop(cfg);
        state.save()?;
        Ok(count)
    }

    /// 从 Codex 导入 MCP（v3.7.0 已更新为统一结构）
    pub fn import_from_codex(state: &AppState) -> Result<usize, AppError> {
        let mut cfg = state.config.write()?;
        let count = mcp::import_from_codex(&mut cfg)?;
        drop(cfg);
        state.save()?;
        Ok(count)
    }

    /// 从 Gemini 导入 MCP（v3.7.0 已更新为统一结构）
    pub fn import_from_gemini(state: &AppState) -> Result<usize, AppError> {
        let mut cfg = state.config.write()?;
        let count = mcp::import_from_gemini(&mut cfg)?;
        drop(cfg);
        state.save()?;
        Ok(count)
    }

    /// 从 OpenCode 导入 MCP
    pub fn import_from_opencode(state: &AppState) -> Result<usize, AppError> {
        let mut cfg = state.config.write()?;
        let count = mcp::import_from_opencode(&mut cfg)?;
        drop(cfg);
        state.save()?;
        Ok(count)
    }

    /// 从 Hermes 导入 MCP
    pub fn import_from_hermes(state: &AppState) -> Result<usize, AppError> {
        let mut cfg = state.config.write()?;
        let count = mcp::import_from_hermes(&mut cfg)?;
        drop(cfg);
        state.save()?;
        Ok(count)
    }

    pub fn import_from_supported_apps(state: &AppState) -> Result<usize, AppError> {
        let mut total = 0;
        total += Self::import_from_claude(state)?;
        total += Self::import_from_codex(state)?;
        total += Self::import_from_gemini(state)?;
        {
            let mut config = state.config.write()?;
            total += mcp::import_from_grokbuild(&mut config)?;
            total += crate::agy_config::import_mcp(&mut config)?;
        }
        state.save()?;
        total += Self::import_from_opencode(state)?;
        total += Self::import_from_hermes(state)?;
        Ok(total)
    }
}
