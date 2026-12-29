//! Persist only rows edited since a snapshot was loaded. Validate and apply
//! the entire edit under one SQLite writer lock, including explicit removals.
use std::collections::{HashMap, HashSet};

use rusqlite::{Connection, OptionalExtension, TransactionBehavior};
use sha2::{Digest, Sha256};

use super::{
    dao::providers::{load_app_provider, store_app_provider, Save},
    lock_conn, Database,
};
use crate::{
    app_config::{AppType, McpServer, MultiAppConfig},
    error::AppError,
    provider::Provider,
};

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum Row {
    Provider(AppType, String),
    Current(AppType),
    Snippet(AppType),
    Mcp(String),
}

type Fingerprint = [u8; 32];
type Rows = HashMap<Row, Fingerprint>;

fn digest(value: &impl serde::Serialize) -> Result<Fingerprint, AppError> {
    let mut value =
        serde_json::to_value(value).map_err(|source| AppError::JsonSerialize { source })?;
    // Internal merge metadata changes on rollback and pool refresh.
    if let Some(meta) = value.get_mut("meta").and_then(|v| v.as_object_mut()) {
        meta.remove("poolBase");
    }
    value.sort_all_objects();
    Ok(Sha256::digest(value.to_string()).into())
}

fn rows(config: &MultiAppConfig) -> Result<Rows, AppError> {
    let mut rows = Rows::new();
    for app in AppType::all().filter(|app| *app != AppType::Pi) {
        if let Some(manager) = config.get_manager(&app) {
            for (id, provider) in &manager.providers {
                rows.insert(Row::Provider(app.clone(), id.clone()), digest(provider)?);
            }
            if !manager.current.is_empty() {
                rows.insert(Row::Current(app.clone()), digest(&manager.current)?);
            }
        }
        if let Some(value) = config.common_config_snippets.get(&app) {
            rows.insert(Row::Snippet(app), digest(value)?);
        }
    }
    for (id, server) in config.mcp.servers.iter().flatten() {
        rows.insert(Row::Mcp(id.clone()), digest(server)?);
    }
    Ok(rows)
}

fn db_error(err: rusqlite::Error) -> AppError {
    AppError::Database(err.to_string())
}

impl Row {
    fn stored(&self, conn: &Connection) -> Result<Option<Fingerprint>, AppError> {
        match self {
            Self::Provider(app, id) => load_app_provider(conn, app.as_str(), id)?
                .as_ref()
                .map(digest)
                .transpose(),
            Self::Mcp(id) => Database::mcp_servers_in(conn, Some(id))?
                .get(id)
                .map(digest)
                .transpose(),
            Self::Current(app) => Database::current_in(conn, app.as_str())?
                .as_ref()
                .map(digest)
                .transpose(),
            Self::Snippet(app) => conn
                .query_row(
                    "SELECT value FROM settings WHERE key=?1",
                    [format!("common_config_{app}")],
                    |row| row.get::<_, String>(0),
                )
                .optional()
                .map_err(db_error)?
                .as_ref()
                .map(digest)
                .transpose(),
        }
    }

    fn apply(&self, conn: &Connection, config: &MultiAppConfig) -> Result<(), AppError> {
        match self {
            Self::Provider(app, id) => {
                match config.get_manager(app).and_then(|m| m.providers.get(id)) {
                    Some(provider) => {
                        store_app_provider(conn, app.as_str(), provider, None, Save::Changes)
                    }
                    None => Database::delete_provider_in(conn, app.as_str(), id),
                }
            }
            Self::Mcp(id) => match config
                .mcp
                .servers
                .as_ref()
                .and_then(|servers| servers.get(id))
            {
                Some(server) => Database::save_mcp_server_in(conn, server),
                None => Database::delete_mcp_server_in(conn, id),
            },
            Self::Current(app) => {
                let manager = config.get_manager(app).ok_or_else(|| conflict(self))?;
                let id = &manager.current;
                if !manager.providers.contains_key(id)
                    || load_app_provider(conn, app.as_str(), id)?.is_none()
                {
                    return Err(conflict(self));
                }
                Database::set_current_in(conn, app.as_str(), id)
            }
            Self::Snippet(app) => {
                let key = format!("common_config_{app}");
                match config.common_config_snippets.get(app) {
                    Some(value) => conn.execute(
                        "INSERT OR REPLACE INTO settings (key,value) VALUES (?1,?2)",
                        [&key, value],
                    ),
                    None => conn.execute("DELETE FROM settings WHERE key=?1", [key]),
                }
                .map_err(db_error)?;
                Ok(())
            }
        }
    }
}

/// The projected database representation can differ from a newly added
/// provider. Keep its fingerprint separate from the editable copy's.
#[derive(Debug, Default)]
pub(crate) struct Baseline {
    local: Rows,
    stored: Rows,
}

impl Baseline {
    pub(crate) fn loaded(config: &MultiAppConfig) -> Result<Self, AppError> {
        let local = rows(config)?;
        Ok(Self {
            stored: local.clone(),
            local,
        })
    }

    pub(crate) fn after_migration(
        conn: &Connection,
        config: &MultiAppConfig,
    ) -> Result<Self, AppError> {
        let mut base = Self::loaded(config)?;
        for row in base.local.keys() {
            if let Some(hash) = row.stored(conn)? {
                base.stored.insert(row.clone(), hash);
            } else {
                base.stored.remove(row);
            }
        }
        Ok(base)
    }

    pub(crate) fn refresh_provider(
        &mut self,
        app: AppType,
        provider: &Provider,
    ) -> Result<(), AppError> {
        let row = Row::Provider(app, provider.id.clone());
        let hash = digest(provider)?;
        self.local.insert(row.clone(), hash);
        self.stored.insert(row, hash);
        Ok(())
    }
}

fn conflict(row: &Row) -> AppError {
    AppError::Database(crate::t!(
        format!("Configuration changed in another session ({row:?}). Reload and retry."),
        format!("其他会话已更改配置（{row:?}），请重新加载后重试。")
    ))
}

impl Database {
    /// A live switch consumes a provider even when it changes no provider
    /// rows. Reject a stale selection before publishing its credentials.
    pub(crate) fn check_live_source(
        &self,
        config: &MultiAppConfig,
        app: &AppType,
        id: &str,
        selecting: bool,
    ) -> Result<(), AppError> {
        let base = config.persisted.lock()?;
        let conn = lock_conn!(self.conn);
        let current = Row::Current(app.clone());
        if selecting && !app.is_additive_mode() {
            let actual = current.stored(&conn)?;
            if actual.as_ref() != base.stored.get(&current) && actual != Some(digest(&id)?) {
                return Err(conflict(&current));
            }
        }
        let row = Row::Provider(app.clone(), id.to_owned());
        if base.stored.contains_key(&row) && row.stored(&conn)?.as_ref() != base.stored.get(&row) {
            return Err(conflict(&row));
        }
        Ok(())
    }

    /// A live writer can publish the current pointer after the row edit.
    pub(crate) fn record_published_selection(
        &self,
        config: &MultiAppConfig,
        app: &AppType,
        id: &str,
    ) -> Result<(), AppError> {
        let mut base = config.persisted.lock()?;
        if self.get_current_provider(app.as_str())?.as_deref() == Some(id) {
            let row = Row::Current(app.clone());
            let hash = digest(&id)?;
            base.stored.insert(row.clone(), hash);
            if config
                .get_manager(app)
                .is_some_and(|manager| manager.current == id)
            {
                base.local.insert(row, hash);
            }
        }
        Ok(())
    }

    /// Save one MCP row and its outstanding live removals atomically. A
    /// disabled server may share its id with an unrelated native server, so
    /// retries must target only the apps that were enabled before deletion.
    pub(crate) fn commit_mcp_edit(
        &self,
        config: &mut MultiAppConfig,
        id: &str,
        next: Option<McpServer>,
        pending: &[AppType],
    ) -> Result<(), AppError> {
        let row = Row::Mcp(id.to_owned());
        let mut base = config.persisted.lock()?;
        let mut conn = lock_conn!(self.conn);
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(db_error)?;
        if row.stored(&tx)?.as_ref() != base.stored.get(&row) {
            return Err(conflict(&row));
        }
        let key = Self::mcp_removal_key(id);
        if !pending.is_empty() {
            let value = serde_json::to_string(pending)
                .map_err(|source| AppError::JsonSerialize { source })?;
            tx.execute(
                "INSERT OR REPLACE INTO settings (key,value) VALUES (?1,?2)",
                [key, value],
            )
            .map_err(db_error)?;
        } else {
            tx.execute("DELETE FROM settings WHERE key=?1", [key])
                .map_err(db_error)?;
        }
        let servers = config.mcp.servers.get_or_insert_with(HashMap::new);
        if let Some(server) = next {
            let hash = digest(&server)?;
            Self::save_mcp_server_in(&tx, &server)?;
            tx.commit().map_err(db_error)?;
            base.local.insert(row.clone(), hash);
            base.stored.insert(row, hash);
            servers.insert(id.to_owned(), server);
        } else {
            Self::delete_mcp_server_in(&tx, id)?;
            tx.commit().map_err(db_error)?;
            base.local.remove(&row);
            base.stored.remove(&row);
            servers.remove(id);
        }
        Ok(())
    }

    pub(crate) fn mcp_removal_key(id: &str) -> String {
        format!("pending_mcp_removal:{id}")
    }

    // Startup migrations write through the DAO while normalizing the
    // in-memory copy. Advance only the fingerprints they changed.
    pub(crate) fn record_migrated_rows(&self, config: &MultiAppConfig) -> Result<(), AppError> {
        let mut base = config.persisted.lock()?;
        let local = rows(config)?;
        let conn = lock_conn!(self.conn);
        base.stored.retain(|row, _| local.contains_key(row));
        for (row, hash) in &local {
            if base.local.get(row) != Some(hash) {
                if let Some(actual) = row.stored(&conn)? {
                    base.stored.insert(row.clone(), actual);
                } else {
                    base.stored.remove(row);
                }
            }
        }
        base.local = local;
        Ok(())
    }

    pub(crate) fn save_snapshot_changes(
        &self,
        config: &MultiAppConfig,
        preserve: &[AppType],
    ) -> Result<(), AppError> {
        let mut base = config.persisted.lock()?;
        let local = rows(config)?;
        let changed: HashSet<_> = base
            .local
            .keys()
            .chain(local.keys())
            .filter(|row| base.local.get(*row) != local.get(*row))
            .filter(|row| match row {
                Row::Current(app) => !preserve.contains(app) && local.contains_key(*row),
                _ => true,
            })
            .cloned()
            .collect();
        if changed.is_empty() {
            base.local = local;
            return Ok(());
        }
        let mut conn = lock_conn!(self.conn);
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(db_error)?;
        for row in &changed {
            if let Row::Provider(app, id) = row {
                if !local.contains_key(row)
                    && Database::current_in(&tx, app.as_str())?.as_ref() == Some(id)
                    && base.stored.get(&Row::Current(app.clone())) != Some(&digest(id)?)
                {
                    return Err(conflict(row));
                }
            }
            let actual = row.stored(&tx)?;
            // Treat even an identical concurrent edit as a conflict. A later
            // failed live write must not roll another writer's work back.
            if actual.as_ref() != base.stored.get(row) {
                return Err(conflict(row));
            }
        }
        // Bind providers before selecting them. Keep pool updates in app order.
        for app in AppType::all() {
            if let Some(manager) = config.get_manager(&app) {
                for id in manager.providers.keys() {
                    let row = Row::Provider(app.clone(), id.clone());
                    if changed.contains(&row) {
                        row.apply(&tx, config)?;
                    }
                }
            }
        }
        for row in &changed {
            if !matches!(row, Row::Provider(..)) || !local.contains_key(row) {
                row.apply(&tx, config)?;
            }
        }
        let mut stored = base.stored.clone();
        for row in changed {
            if let Some(hash) = row.stored(&tx)? {
                stored.insert(row, hash);
            } else {
                stored.remove(&row);
            }
        }
        tx.commit().map_err(db_error)?;
        *base = Baseline { local, stored };
        Ok(())
    }
}
