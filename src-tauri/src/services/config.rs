use super::provider::ProviderService;
use crate::app_config::{AppType, MultiAppConfig};
use crate::database::Database;
use crate::error::AppError;
use crate::provider::Provider;
use crate::store::AppState;
use chrono::Utc;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

const MAX_BACKUPS: usize = 10;

/// 备份信息
#[derive(Debug, Clone)]
pub struct BackupInfo {
    /// 备份 ID（文件名不含扩展名）
    pub id: String,
    /// 完整文件路径
    pub path: PathBuf,
    /// 创建时间戳（格式化字符串）
    pub timestamp: String,
    /// 显示名称（用于 UI）
    pub display_name: String,
}

/// 配置导入导出相关业务逻辑
pub struct ConfigService;

impl ConfigService {
    /// 为当前数据库创建 SQL 备份，返回备份 ID（若数据库不存在则返回空字符串）。
    ///
    /// # 参数
    /// - `config_path`: 兼容参数（忽略），保留给旧调用方
    /// - `custom_name`: 可选的自定义名称
    ///
    /// # 命名规则
    /// - 有自定义名称：`{custom_name}_{timestamp}.sql`
    /// - 无自定义名称：`backup_{timestamp}.sql`
    pub fn create_backup(
        config_path: &Path,
        custom_name: Option<String>,
    ) -> Result<String, AppError> {
        let db_path = crate::config::get_app_config_dir().join("cc-switch-tui.db");
        if !db_path.exists() {
            return Ok(String::new());
        }

        let (dir, id) = Self::write_backup(config_path, custom_name.as_deref())?;
        Self::cleanup_old_backups(&dir, &id, None);
        Ok(id)
    }

    // Publish only complete dumps. Never replace an earlier backup, even when
    // two processes pick the same name in the same second.
    fn write_backup(config_path: &Path, name: Option<&str>) -> Result<(PathBuf, String), AppError> {
        let name = name.unwrap_or("backup");
        if name.contains(['/', '\\', ':']) {
            return Err(AppError::InvalidInput(
                crate::t!("Invalid backup name", "无效的备份名称").into(),
            ));
        }
        let timestamp = Utc::now().format("%Y%m%d_%H%M%S");
        let backup_dir = config_path
            .parent()
            .ok_or_else(|| {
                AppError::Config(crate::t!("Invalid config path", "无效的配置路径").into())
            })?
            .join("backups");

        crate::database::create_secure_dir_all(&backup_dir)?;
        crate::config::create_managed_config_dir_all(&backup_dir)?;

        let dump = Database::init()?.export_sql_string()?;
        let mut staged = tempfile::NamedTempFile::new_in(&backup_dir)
            .map_err(|e| AppError::io(&backup_dir, e))?;
        staged
            .write_all(dump.as_bytes())
            .map_err(|e| AppError::io(staged.path(), e))?;
        crate::config::restrict_file_permissions(staged.path())
            .map_err(|e| AppError::io(staged.path(), e))?;
        let mut id = format!("{name}_{timestamp}");
        loop {
            let path = backup_dir.join(format!("{id}.sql"));
            match staged.persist_noclobber(&path) {
                Ok(_) => return Ok((backup_dir, id)),
                Err(error) if error.error.kind() == std::io::ErrorKind::AlreadyExists => {
                    staged = error.file;
                    id = format!("{name}_{}_{timestamp}", uuid::Uuid::new_v4().simple());
                }
                Err(error) => return Err(AppError::io(&path, error.error)),
            }
        }
    }

    /// 列出所有可用的备份
    pub fn list_backups(config_path: &Path) -> Result<Vec<BackupInfo>, AppError> {
        let backup_dir = config_path
            .parent()
            .ok_or_else(|| {
                AppError::Config(crate::t!("Invalid config path", "无效的配置路径").into())
            })?
            .join("backups");

        if !backup_dir.exists() {
            return Ok(Vec::new());
        }

        let entries = fs::read_dir(&backup_dir).map_err(|e| AppError::io(&backup_dir, e))?;

        let mut backups: Vec<BackupInfo> = entries
            .filter_map(|entry| entry.ok())
            .filter(|entry| {
                entry
                    .path()
                    .extension()
                    .map(|ext| ext == "sql")
                    .unwrap_or(false)
            })
            .filter_map(|entry| {
                let path = entry.path();
                let filename = path.file_stem()?.to_str()?.to_string();

                // 提取时间戳（假设格式为 xxx_YYYYMMDD_HHMMSS）
                let timestamp = Self::extract_timestamp(&filename)?;

                // 生成显示名称
                let display_name = Self::format_display_name(&filename, &timestamp);

                Some(BackupInfo {
                    id: filename.clone(),
                    path: path.clone(),
                    timestamp,
                    display_name,
                })
            })
            .collect();

        // 按时间戳降序排序（最新的在前）
        backups.sort_by(|a, b| b.timestamp.cmp(&a.timestamp));

        Ok(backups)
    }

    /// 根据备份 ID 恢复配置
    pub fn restore_from_backup_id(backup_id: &str, state: &AppState) -> Result<String, AppError> {
        Ok(Self::restore_from_backup_id_with_warning(backup_id, state)?.0)
    }

    pub(crate) fn restore_from_backup_id_with_warning(
        backup_id: &str,
        state: &AppState,
    ) -> Result<(String, Option<String>), AppError> {
        let config_path = crate::config::get_app_config_path();
        let backup_dir = config_path
            .parent()
            .ok_or_else(|| {
                AppError::Config(crate::t!("Invalid config path", "无效的配置路径").into())
            })?
            .join("backups");

        let backup_path = backup_dir.join(format!("{}.sql", backup_id));

        if !backup_path.exists() {
            return Err(AppError::Message(crate::t!(
                format!("Backup file does not exist: {}", backup_id),
                format!("备份文件不存在: {}", backup_id)
            )));
        }

        Self::import_config_from_path_with_warning(&backup_path, state)
    }

    /// 从文件名提取时间戳字符串
    fn extract_timestamp(filename: &str) -> Option<String> {
        // 尝试匹配格式：xxx_YYYYMMDD_HHMMSS
        let parts: Vec<&str> = filename.rsplitn(3, '_').collect();
        if parts.len() >= 2 {
            // parts 顺序是反的：[HHMMSS, YYYYMMDD, ...]
            Some(format!("{}_{}", parts[1], parts[0]))
        } else {
            None
        }
    }

    /// 格式化显示名称
    fn format_display_name(filename: &str, timestamp: &str) -> String {
        // 从时间戳格式 YYYYMMDD_HHMMSS 转换为可读格式
        if timestamp.len() == 15 {
            // YYYYMMDD_HHMMSS
            let date = &timestamp[0..8];
            let time = &timestamp[9..15];

            if let (Ok(y), Ok(m), Ok(d), Ok(h), Ok(min), Ok(s)) = (
                date[0..4].parse::<u32>(),
                date[4..6].parse::<u32>(),
                date[6..8].parse::<u32>(),
                time[0..2].parse::<u32>(),
                time[2..4].parse::<u32>(),
                time[4..6].parse::<u32>(),
            ) {
                let formatted_time =
                    format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}", y, m, d, h, min, s);

                // 如果是自定义名称，显示名称和时间
                if !filename.starts_with("backup_") {
                    let custom_name = filename.rsplitn(3, '_').nth(2).unwrap_or(filename);
                    return format!("{} ({})", custom_name, formatted_time);
                }

                return formatted_time;
            }
        }

        // 回退：直接返回文件名
        filename.to_string()
    }

    fn cleanup_old_backups(dir: &Path, latest: &str, source: Option<&Path>) {
        let Ok(entries) = fs::read_dir(dir) else {
            return;
        };
        let latest = dir.join(format!("{latest}.sql"));
        let source = source.and_then(|path| path.canonicalize().ok());
        let mut files: Vec<_> = entries
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| path.extension().is_some_and(|ext| ext == "sql"))
            .collect();
        let excess = files.len().saturating_sub(MAX_BACKUPS);
        files.sort_by_cached_key(|path| path.metadata().and_then(|m| m.modified()).ok());
        for path in files
            .into_iter()
            .filter(|path| {
                path != &latest
                    && source
                        .as_ref()
                        .is_none_or(|input| path.canonicalize().is_ok_and(|p| p != *input))
            })
            .take(excess)
        {
            if let Err(err) = fs::remove_file(&path) {
                log::warn!("Failed to remove old backup {}: {err}", path.display());
            }
        }
    }

    /// Export the current database as a private SQL dump.
    pub fn export_config_to_path(target_path: &Path) -> Result<(), AppError> {
        let db = Database::init()?;
        db.export_sql(target_path)
    }

    pub fn import_config_from_path(file_path: &Path, state: &AppState) -> Result<String, AppError> {
        Ok(Self::import_config_from_path_with_warning(file_path, state)?.0)
    }

    pub(crate) fn import_config_from_path_with_warning(
        file_path: &Path,
        state: &AppState,
    ) -> Result<(String, Option<String>), AppError> {
        let db_path = crate::config::get_app_config_dir().join("cc-switch-tui.db");
        if !db_path.exists() {
            return Err(AppError::Config(
                crate::t!(
                    "Database does not exist; cannot import",
                    "数据库不存在，无法导入"
                )
                .to_string(),
            ));
        }

        crate::services::sync_protocol::run_with_sync_lock_sync(|| {
            let guard =
                crate::blocking::run_async(crate::services::sync_protocol::begin_restore())?;
            // Backup and import form one Skills mutation: no local Skills change may
            // fall into the gap and then be absent from both the database and backup.
            let (dir, backup_id, migration_warning) = {
                let _skill_state_guard = crate::services::skill::skill_state_write_guard();
                let sql = Database::read_sql_for_import(file_path)?;
                let (dir, backup_id) = Self::write_backup(&db_path, None)?;
                // Import SQL into DB (also performs an internal binary snapshot backup).
                state.db.import_sql_string(&sql)?;
                let migration_warning = crate::services::sync_protocol::extract_sql_user_version(&sql)
                    .filter(|version| (1..crate::services::sync_protocol::POOL_SCHEMA_VERSION).contains(version))
                    .map(|_| crate::t!(
                        "This backup predates the provider pool. Migration discarded the old provider rows. Re-enter saved-only providers using a copy of the backup with a compatible older version.",
                        "此备份早于供应商池。迁移已丢弃旧供应商记录。请使用兼容的旧版程序读取备份副本，重新添加仅保存在数据库中的供应商。"
                    ).to_string());
                (dir, backup_id, migration_warning)
            };
            // The SQL import is already committed. A later refresh or
            // common-config migration failure must not report the import as
            // failed. Reload the committed rows so memory matches the database
            // even when that migration cannot finish.
            let refresh = state.refresh_config_from_db();
            // A poisoned or failed in-memory update must not delete older
            // backups. Prune only after the committed rows are back in memory.
            let mut memory_updated = refresh.is_ok();
            if refresh.is_err() {
                match state.reload_config_snapshot_from_db() {
                    Ok(()) => memory_updated = true,
                    Err(error) => log::warn!(
                        "Configuration import committed but reloading the database snapshot failed: {error}"
                    ),
                }
            }
            let warning = crate::services::sync_protocol::fold_post_commit_warning(
                migration_warning,
                refresh,
                "Configuration import committed but refreshing the database snapshot failed",
            );
            let warning = crate::services::sync_protocol::merge_warnings(
                warning,
                if memory_updated {
                    crate::services::sync_protocol::project_restored_state_best_effort(
                        state,
                        "Configuration import",
                        &guard,
                    )
                } else {
                    Some(
                        crate::t!(
                            "Live config sync skipped because reloading failed.",
                            "重新加载失败，已跳过实时配置同步。"
                        )
                        .to_string(),
                    )
                },
            );
            if memory_updated {
                Self::cleanup_old_backups(&dir, &backup_id, Some(file_path));
            }
            Ok((backup_id, warning))
        })
    }

    /// 同步当前供应商到对应的 live 配置。
    pub fn sync_current_providers_to_live(config: &mut MultiAppConfig) -> Result<(), AppError> {
        Self::sync_current_provider_for_app(config, &AppType::Claude)?;
        Self::sync_current_provider_for_app(config, &AppType::Codex)?;
        Self::sync_current_provider_for_app(config, &AppType::Gemini)?;
        Self::sync_current_provider_for_app(config, &AppType::GrokBuild)?;
        Self::sync_current_provider_for_app(config, &AppType::OpenCode)?;
        Self::sync_current_provider_for_app(config, &AppType::Hermes)?;
        Self::sync_current_provider_for_app(config, &AppType::OpenClaw)?;
        Ok(())
    }

    fn sync_current_provider_for_app(
        config: &mut MultiAppConfig,
        app_type: &AppType,
    ) -> Result<(), AppError> {
        let (current_id, provider) = {
            let manager = match config.get_manager(app_type) {
                Some(manager) => manager,
                None => return Ok(()),
            };

            if manager.current.is_empty() {
                return Ok(());
            }

            let current_id = manager.current.clone();
            let provider = match manager.providers.get(&current_id) {
                Some(provider) => provider.clone(),
                None => {
                    log::warn!(
                        "当前应用 {app_type:?} 的供应商 {current_id} 不存在，跳过 live 同步"
                    );
                    return Ok(());
                }
            };
            (current_id, provider)
        };

        match app_type {
            AppType::Codex => Self::sync_codex_live(config, &current_id, &provider)?,
            AppType::Claude => Self::sync_claude_live(config, &current_id, &provider)?,
            AppType::Gemini => Self::sync_gemini_live(config, &current_id, &provider)?,
            // Grok Build 的快照就是完整 config.toml 文本，原样写回即是切换；
            // MCP 投影随后由各自的同步流程补写。
            AppType::GrokBuild => crate::grok_config::write_grok_provider_live(&provider)?,
            AppType::Agy => crate::agy_config::write_provider(&provider, None)?,
            AppType::OpenCode => {}
            AppType::Hermes => {}
            AppType::OpenClaw => {}
            AppType::Pi => {}
        }

        Ok(())
    }

    fn sync_codex_live(
        config: &mut MultiAppConfig,
        provider_id: &str,
        provider: &Provider,
    ) -> Result<(), AppError> {
        let common_config_snippet = config.common_config_snippets.codex.clone();
        let apply_common_config = ProviderService::provider_uses_common_config_for_app(
            &AppType::Codex,
            provider,
            common_config_snippet.as_deref(),
        );
        ProviderService::write_codex_live_force(
            provider,
            common_config_snippet.as_deref(),
            apply_common_config,
            &config
                .get_manager(&AppType::Codex)
                .map(|manager| manager.providers.values().cloned().collect::<Vec<_>>())
                .unwrap_or_default(),
        )?;
        crate::mcp::sync_enabled_to_codex(config)?;

        let auth_path = crate::codex_config::get_codex_auth_path();
        let auth_after = if ProviderService::codex_live_write_category(provider) == Some("official")
        {
            provider
                .settings_config
                .get("auth")
                .cloned()
                .unwrap_or_else(|| serde_json::json!({}))
        } else if auth_path.exists() {
            crate::config::read_json_file(&auth_path)?
        } else {
            serde_json::json!({})
        };
        let cfg_text_after = crate::codex_config::read_and_validate_codex_config_text()?;
        if let Some(manager) = config.get_manager_mut(&AppType::Codex) {
            if let Some(target) = manager.providers.get_mut(provider_id) {
                let mut restored = serde_json::json!({
                    "auth": auth_after,
                    "config": cfg_text_after,
                });
                let restore_provider_token =
                    crate::codex_config::should_restore_codex_provider_token_for_backfill(
                        ProviderService::codex_live_write_category(provider),
                        &provider.settings_config,
                    );
                crate::codex_config::restore_codex_settings_for_backfill(
                    &mut restored,
                    &provider.settings_config,
                    restore_provider_token,
                )?;
                if ProviderService::codex_live_write_category(provider) == Some("official") {
                    crate::codex_config::strip_codex_unified_session_bucket_from_settings(
                        &mut restored,
                    )?;
                }
                // Guarantee a non-official snapshot never stores ChatGPT OAuth
                // material — even if the token-restore step above rebuilt auth
                // from an already-polluted stored template (issue #328).
                if ProviderService::codex_live_write_category(provider) != Some("official") {
                    if let Some(obj) = restored.as_object_mut() {
                        let sanitized = crate::codex_config::sanitize_codex_third_party_auth(
                            obj.get("auth"),
                            obj.get("config").and_then(serde_json::Value::as_str),
                            None,
                            None,
                        );
                        obj.insert("auth".to_string(), sanitized);
                    }
                }
                target.settings_config = ProviderService::normalize_settings_config_for_storage(
                    &AppType::Codex,
                    provider,
                    restored,
                    common_config_snippet.as_deref(),
                )?;
            }
        }

        Ok(())
    }

    fn sync_claude_live(
        config: &mut MultiAppConfig,
        provider_id: &str,
        provider: &Provider,
    ) -> Result<(), AppError> {
        let common_config_snippet = config.common_config_snippets.claude.clone();
        let apply_common_config = ProviderService::provider_uses_common_config_for_app(
            &AppType::Claude,
            provider,
            common_config_snippet.as_deref(),
        );
        ProviderService::write_claude_live_force(
            provider,
            common_config_snippet.as_deref(),
            apply_common_config,
        )?;

        let settings_path = crate::config::get_claude_settings_path();
        let live_after = crate::config::read_json_file::<serde_json::Value>(&settings_path)?;
        if let Some(manager) = config.get_manager_mut(&AppType::Claude) {
            if let Some(target) = manager.providers.get_mut(provider_id) {
                target.settings_config = ProviderService::normalize_settings_config_for_storage(
                    &AppType::Claude,
                    provider,
                    live_after,
                    common_config_snippet.as_deref(),
                )?;
            }
        }

        Ok(())
    }

    fn sync_gemini_live(
        config: &mut MultiAppConfig,
        provider_id: &str,
        provider: &Provider,
    ) -> Result<(), AppError> {
        use crate::gemini_config::{env_to_json, read_gemini_env};

        let common_config_snippet = config.common_config_snippets.gemini.clone();
        let common_config_snippet_to_apply = if ProviderService::provider_uses_common_config_for_app(
            &AppType::Gemini,
            provider,
            common_config_snippet.as_deref(),
        ) {
            common_config_snippet.as_deref()
        } else {
            None
        };
        ProviderService::write_gemini_live_force(provider, common_config_snippet_to_apply)?;

        // 读回实际写入的内容并更新到配置中（包含 settings.json）
        let live_after_env = read_gemini_env()?;
        let settings_path = crate::gemini_config::get_gemini_settings_path();
        let live_after_config = if settings_path.exists() {
            crate::config::read_json_file(&settings_path)?
        } else {
            serde_json::json!({})
        };
        let mut live_after = env_to_json(&live_after_env);
        if let Some(obj) = live_after.as_object_mut() {
            obj.insert("config".to_string(), live_after_config);
        }

        if let Some(manager) = config.get_manager_mut(&AppType::Gemini) {
            if let Some(target) = manager.providers.get_mut(provider_id) {
                target.settings_config = ProviderService::normalize_settings_config_for_storage(
                    &AppType::Gemini,
                    provider,
                    live_after,
                    common_config_snippet.as_deref(),
                )?;
            }
        }

        Ok(())
    }
}
