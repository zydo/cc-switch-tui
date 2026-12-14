//! 供应商数据访问对象
//!
//! 提供供应商（Provider）的 CRUD 操作。

use crate::database::dao::providers_seed::{is_official_seed_id, OFFICIAL_SEEDS};
use crate::database::{lock_conn, Database};
use crate::error::AppError;
use crate::provider::{Provider, ProviderMeta};
use indexmap::IndexMap;
use rusqlite::params;
use sha2::{Digest, Sha256};
use std::collections::{HashMap, HashSet};

/// One app's use of a pool provider.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PoolUse {
    pub app_type: String,
    pub provider_id: String,
    pub is_current: bool,
}

/// A pool provider and the apps that use it.
#[derive(Debug, Clone, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PoolEntry {
    pub provider: crate::domain::Provider,
    pub apps: Vec<PoolUse>,
}

impl Database {
    pub(crate) fn unbind_codex_managed_accounts(
        &self,
        account_ids: &[String],
    ) -> Result<Vec<String>, AppError> {
        self.unbind_managed_accounts("codex_oauth", account_ids)
    }

    /// Clear managed-account bindings for a deleted account across every app
    /// that can carry a subscription card, so no route keeps listing models of
    /// an account that no longer exists.
    pub(crate) fn unbind_managed_accounts(
        &self,
        auth_provider: &str,
        account_ids: &[String],
    ) -> Result<Vec<String>, AppError> {
        self.unbind_managed_bindings(auth_provider, Some(account_ids))
    }

    /// Clear every managed-account binding for an auth provider, regardless of
    /// the account id. Logout uses this so a provider bound to an account that
    /// is already missing from the store is still repaired.
    pub(crate) fn unbind_managed_providers(
        &self,
        auth_provider: &str,
    ) -> Result<Vec<String>, AppError> {
        self.unbind_managed_bindings(auth_provider, None)
    }

    fn unbind_managed_bindings(
        &self,
        auth_provider: &str,
        account_ids: Option<&[String]>,
    ) -> Result<Vec<String>, AppError> {
        if account_ids.is_some_and(|ids| ids.is_empty()) {
            return Ok(Vec::new());
        }
        let mut affected = Vec::new();
        for app in crate::app_config::AppType::all() {
            let app_type = app.as_str();
            for (id, mut provider) in self.get_all_providers(app_type)? {
                let Some(meta) = provider.meta.as_mut() else {
                    continue;
                };
                let Some(binding) = meta.auth_binding.as_ref() else {
                    continue;
                };
                if binding.source != crate::provider::AuthBindingSource::ManagedAccount
                    || binding.auth_provider.as_deref() != Some(auth_provider)
                {
                    continue;
                }
                if let Some(account_ids) = account_ids {
                    let bound = binding.account_id.as_deref().map(str::trim);
                    if !bound.is_some_and(|bound| account_ids.iter().any(|id| id.trim() == bound)) {
                        continue;
                    }
                }
                // A subscription card is its account: it keeps naming it and
                // is hidden while the account is signed out, rather than
                // moving to the default account.
                if !is_official_seed_id(&id)
                    && matches!(
                        meta.provider_type.as_deref(),
                        Some("codex_oauth" | "xai_oauth")
                    )
                {
                    continue;
                }
                meta.auth_binding = None;
                if matches!(app, crate::app_config::AppType::Codex) {
                    // The CLI uses providerType to opt into managed quota
                    // queries. An unbound official row must not start
                    // querying the default account.
                    if meta.provider_type.as_deref() == Some("codex_oauth") {
                        meta.provider_type = None;
                    }
                    if let Some(settings) = provider.settings_config.as_object_mut() {
                        settings.insert("auth".to_string(), serde_json::json!({}));
                    }
                }
                if provider.category.is_none() && provider.is_codex_official() {
                    provider.category = Some("official".to_string());
                }
                self.save_provider(app_type, &provider)?;
                if !affected.contains(&id) {
                    affected.push(id);
                }
            }
        }
        Ok(affected)
    }

    /// The providers bound to `app_type`, in pool order. The rest of the pool
    /// is offered by `get_unbound_providers`.
    pub fn get_all_providers(
        &self,
        app_type: &str,
    ) -> Result<IndexMap<String, Provider>, AppError> {
        let app = parse_app(app_type)?;
        let conn = lock_conn!(self.conn);
        let mut by_pool: HashMap<String, (String, BindingRow)> = load_bindings(&conn, app_type)?
            .into_iter()
            .map(|(id, binding)| (binding.pool_id.clone(), (id, binding)))
            .collect();
        let mut providers = IndexMap::new();
        for pool in load_pools(&conn)? {
            if let Some((id, binding)) = by_pool.remove(&pool.id) {
                providers.insert(id.clone(), app_view(&app, &pool, &id, Some(&binding)));
            }
        }
        Ok(providers)
    }

    /// Pool providers `app_type` could use but has not bound, by pool id.
    pub fn get_unbound_providers(
        &self,
        app_type: &str,
    ) -> Result<IndexMap<String, Provider>, AppError> {
        let app = parse_app(app_type)?;
        let conn = lock_conn!(self.conn);
        let bound: HashSet<String> = load_bindings(&conn, app_type)?
            .into_values()
            .map(|binding| binding.pool_id)
            .collect();
        let mut providers = IndexMap::new();
        for pool in load_pools(&conn)? {
            if bound.contains(&pool.id) || !crate::pool::visible_in(&app, &pool) {
                continue;
            }
            providers.insert(pool.id.clone(), app_view(&app, &pool, &pool.id, None));
        }
        Ok(providers)
    }

    /// Every pool provider with the apps bound to it, in pool order.
    pub fn list_pool(&self) -> Result<Vec<PoolEntry>, AppError> {
        let conn = lock_conn!(self.conn);
        let mut stmt = conn
            .prepare(
                "SELECT pool_id, app_type, provider_id, is_current FROM app_bindings
                 ORDER BY app_type, provider_id",
            )
            .map_err(db_error)?;
        let mut bindings: HashMap<String, Vec<PoolUse>> = HashMap::new();
        let rows = stmt
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    PoolUse {
                        app_type: row.get(1)?,
                        provider_id: row.get(2)?,
                        is_current: row.get(3)?,
                    },
                ))
            })
            .map_err(db_error)?;
        for row in rows {
            let (pool_id, used) = row.map_err(db_error)?;
            bindings.entry(pool_id).or_default().push(used);
        }
        Ok(load_pools(&conn)?
            .into_iter()
            .map(|provider| PoolEntry {
                apps: bindings.remove(&provider.id).unwrap_or_default(),
                provider,
            })
            .collect())
    }

    /// The other apps' bindings of the pool provider behind `app_type`'s
    /// provider `id`.
    pub fn get_shared_bindings(&self, app_type: &str, id: &str) -> Result<Vec<PoolUse>, AppError> {
        let conn = lock_conn!(self.conn);
        let mut stmt = conn
            .prepare(
                "SELECT other.app_type, other.provider_id, other.is_current
                 FROM app_bindings own
                 JOIN app_bindings other ON other.pool_id = own.pool_id
                 WHERE own.app_type = ?1 AND own.provider_id = ?2
                   AND other.app_type <> own.app_type
                 ORDER BY other.app_type",
            )
            .map_err(db_error)?;
        let rows = stmt
            .query_map(params![app_type, id], |row| {
                Ok(PoolUse {
                    app_type: row.get(0)?,
                    provider_id: row.get(1)?,
                    is_current: row.get(2)?,
                })
            })
            .map_err(db_error)?;
        rows.collect::<Result<Vec<_>, _>>().map_err(db_error)
    }

    /// Rename pool provider `pool_id` (every app's copy shows the new name).
    pub fn rename_pool_provider(&self, pool_id: &str, name: &str) -> Result<(), AppError> {
        let conn = lock_conn!(self.conn);
        conn.execute(
            "UPDATE pool_providers SET name = ?1 WHERE id = ?2",
            rusqlite::params![name, pool_id],
        )
        .map_err(db_error)?;
        Ok(())
    }

    /// The pool provider behind `app_type`'s provider `id`, as app `host`
    /// sees it: how the proxy serves a request addressed to that card.
    pub fn routed_view(
        &self,
        app_type: &str,
        id: &str,
        host: &crate::app_config::AppType,
    ) -> Result<Option<Provider>, AppError> {
        let conn = lock_conn!(self.conn);
        let Some(binding) = load_binding(&conn, app_type, id)? else {
            return Ok(None);
        };
        let Some(pool) = load_pool(&conn, &binding.pool_id)? else {
            return Ok(None);
        };
        // Only a ChatGPT or xAI sign-in is served at a card's address.
        if !matches!(
            pool.credential,
            crate::domain::Credential::OAuth {
                kind: crate::domain::OAuthKind::ChatGpt | crate::domain::OAuthKind::Xai,
                ..
            }
        ) {
            return Ok(None);
        }
        Ok(Some(app_view(host, &pool, &pool.id, None)))
    }

    /// Replace pool provider `pool_id`'s credential.
    pub fn set_pool_credential(
        &self,
        pool_id: &str,
        credential: &crate::domain::Credential,
    ) -> Result<(), AppError> {
        let text = serde_json::to_string(credential)
            .map_err(|error| AppError::Config(error.to_string()))?;
        let conn = lock_conn!(self.conn);
        conn.execute(
            "UPDATE pool_providers SET credential = ?1 WHERE id = ?2",
            rusqlite::params![text, pool_id],
        )
        .map_err(db_error)?;
        Ok(())
    }

    /// The pool provider behind `app_type`'s provider `id`.
    pub fn pool_id_of(&self, app_type: &str, id: &str) -> Result<Option<String>, AppError> {
        let conn = lock_conn!(self.conn);
        Ok(load_binding(&conn, app_type, id)?.map(|binding| binding.pool_id))
    }

    /// Add the endpoints of formats pool provider `pool_id` does not serve
    /// yet. Returns whether any was added.
    pub fn add_pool_endpoints(
        &self,
        pool_id: &str,
        endpoints: &[crate::domain::Endpoint],
    ) -> Result<bool, AppError> {
        let conn = lock_conn!(self.conn);
        let Some(mut pool) = load_pool(&conn, pool_id)? else {
            return Ok(false);
        };
        let before = pool.endpoints.len();
        for endpoint in endpoints {
            if pool.endpoint(endpoint.format).is_none() {
                pool.endpoints.push(endpoint.clone());
            }
        }
        if pool.endpoints.len() == before {
            return Ok(false);
        }
        store_pool(&conn, &pool)?;
        Ok(true)
    }

    /// Pool provider `pool_id` is the vendor's: it gains the vendor's
    /// endpoints it lacks, its endpoints at the vendor's addresses speak the
    /// vendor's dialect unless one was chosen (neither counts as chosen), and it gets the vendor's
    /// models when it names none. Returns whether anything changed.
    pub fn adopt_vendor(
        &self,
        pool_id: &str,
        endpoints: &[crate::domain::Endpoint],
        models: &[String],
    ) -> Result<bool, AppError> {
        let same = |a: &str, b: &str| {
            a.trim()
                .trim_end_matches('/')
                .eq_ignore_ascii_case(b.trim().trim_end_matches('/'))
        };
        let conn = lock_conn!(self.conn);
        let Some(mut pool) = load_pool(&conn, pool_id)? else {
            return Ok(false);
        };
        let before = serde_json::to_value(&pool).ok();
        for vendor in endpoints {
            match pool
                .endpoints
                .iter_mut()
                .find(|endpoint| endpoint.format == vendor.format)
            {
                Some(endpoint) => {
                    // At the vendor's own address the vendor's dialect
                    // applies; it stays a default the host decides, not a
                    // choice, so a later endpoint elsewhere does not take it.
                    if !endpoint.dialect_chosen && same(&endpoint.base_url, &vendor.base_url) {
                        endpoint.dialect = vendor.dialect;
                    }
                }
                None => {
                    let mut vendor = vendor.clone();
                    vendor.dialect_chosen = false;
                    pool.endpoints.push(vendor);
                }
            }
        }
        if pool.models.is_empty() {
            pool.models = models.to_vec();
        }
        if serde_json::to_value(&pool).ok() == before {
            return Ok(false);
        }
        store_pool(&conn, &pool)?;
        Ok(true)
    }

    /// The pool provider itself.
    pub fn get_pool_provider(
        &self,
        pool_id: &str,
    ) -> Result<Option<crate::domain::Provider>, AppError> {
        let conn = lock_conn!(self.conn);
        load_pool(&conn, pool_id)
    }

    /// Bind pool provider `pool_id` to `app_type`. The app's id for it is the
    /// pool id unless the app already uses that id.
    pub fn bind_provider(&self, app_type: &str, pool_id: &str) -> Result<Provider, AppError> {
        self.bind_provider_with(app_type, pool_id, None, None)
    }

    /// `bind_provider`, starting the app's copy from `base` (the app's own
    /// settings for the provider, such as its version of a preset) instead of
    /// a generic template. The pool's key and endpoint still apply. The app's
    /// id for it is `id_hint` (else the pool id) unless the app already uses
    /// that id.
    pub fn bind_provider_with(
        &self,
        app_type: &str,
        pool_id: &str,
        base: Option<&Provider>,
        id_hint: Option<&str>,
    ) -> Result<Provider, AppError> {
        let app = parse_app(app_type)?;
        let mut conn = lock_conn!(self.conn);
        let tx = conn.transaction().map_err(db_error)?;
        let pool = load_pool(&tx, pool_id)?
            .filter(|pool| crate::pool::visible_in(&app, pool))
            .ok_or_else(|| {
                AppError::InvalidInput(
                    crate::t!(
                        format!("Provider {pool_id} cannot be used by {app_type}."),
                        format!("供应商 {pool_id} 不能用于 {app_type}。")
                    )
                    .to_string(),
                )
            })?;
        let taken = load_bindings(&tx, app_type)?;
        if taken.values().any(|binding| binding.pool_id == pool_id) {
            return Err(AppError::InvalidInput(
                crate::t!(
                    format!("{app_type} already uses provider {pool_id}."),
                    format!("{app_type} 已在使用供应商 {pool_id}。")
                )
                .to_string(),
            ));
        }
        let id = unique_id(id_hint.unwrap_or(pool_id), |candidate| {
            taken.contains_key(candidate)
        });
        let stored = base
            .map(|base| -> Result<BindingRow, AppError> {
                Ok(BindingRow {
                    pool_id: pool_id.to_string(),
                    settings: serde_json::to_value(base).map_err(db_error)?,
                    in_failover_queue: false,
                })
            })
            .transpose()?;
        let provider = app_view(&app, &pool, &id, stored.as_ref());
        insert_binding(&tx, app_type, &id, pool_id, &provider)?;
        tx.commit().map_err(db_error)?;
        Ok(provider)
    }

    /// 获取当前激活的供应商 ID
    pub fn get_current_provider(&self, app_type: &str) -> Result<Option<String>, AppError> {
        let conn = lock_conn!(self.conn);
        conn.query_row(
            "SELECT provider_id FROM app_bindings WHERE app_type = ?1 AND is_current = 1 LIMIT 1",
            params![app_type],
            |row| row.get(0),
        )
        .map(Some)
        .or_else(|error| match error {
            rusqlite::Error::QueryReturnedNoRows => Ok(None),
            error => Err(AppError::Database(error.to_string())),
        })
    }

    /// 根据 ID 获取单个供应商
    pub fn get_provider_by_id(
        &self,
        id: &str,
        app_type: &str,
    ) -> Result<Option<Provider>, AppError> {
        let conn = lock_conn!(self.conn);
        load_app_provider(&conn, app_type, id)
    }

    /// The ids `app_type` uses for its providers.
    pub fn get_provider_ids(&self, app_type: &str) -> Result<HashSet<String>, AppError> {
        let conn = lock_conn!(self.conn);
        Ok(load_bindings(&conn, app_type)?.into_keys().collect())
    }

    /// 判断指定 app 下是否存在非官方种子的供应商。
    pub fn has_non_official_seed_provider(&self, app_type: &str) -> Result<bool, AppError> {
        Ok(self
            .get_all_providers(app_type)?
            .keys()
            .any(|id| !is_official_seed_id(id)))
    }

    fn next_sort_index(&self) -> Result<usize, AppError> {
        let conn = lock_conn!(self.conn);
        let max: Option<i64> = conn
            .query_row("SELECT MAX(sort_index) FROM pool_providers", [], |row| {
                row.get(0)
            })
            .map_err(|e| AppError::Database(e.to_string()))?;
        Ok(max.map(|value| (value + 1) as usize).unwrap_or(0))
    }

    /// 启动时补齐上游官方预设供应商（Claude / Codex / Gemini）。
    /// Brings back `app`'s Official card if it was deleted. Returns whether
    /// it was added.
    pub fn restore_official_provider(
        &self,
        app: &crate::app_config::AppType,
    ) -> Result<bool, AppError> {
        let Some(seed) = OFFICIAL_SEEDS.iter().find(|seed| &seed.app_type == app) else {
            return Ok(false);
        };
        if self.get_provider_by_id(seed.id, app.as_str())?.is_some() {
            return Ok(false);
        }
        self.insert_official_seed(seed, chrono::Utc::now().timestamp_millis())?;
        Ok(true)
    }

    fn insert_official_seed(
        &self,
        seed: &super::providers_seed::OfficialProviderSeed,
        now_ms: i64,
    ) -> Result<(), AppError> {
        let app_type = seed.app_type.as_str();
        let settings_config: serde_json::Value = serde_json::from_str(seed.settings_config_json)
            .map_err(|err| {
                AppError::Database(crate::t!(
                    format!("Seed JSON parse failed for {}: {err}", seed.id),
                    format!("解析 {} 的初始 JSON 失败: {err}", seed.id)
                ))
            })?;

        let mut provider = Provider::with_id(
            seed.id.to_string(),
            seed.name.to_string(),
            settings_config,
            Some(seed.website_url.to_string()),
        );
        provider.category = Some("official".to_string());
        provider.icon = Some(seed.icon.to_string());
        provider.icon_color = Some(seed.icon_color.to_string());
        provider.sort_index = Some(self.next_sort_index()?);
        provider.created_at = Some(now_ms);
        // A signed-in subscription shows its usage without opting in.
        provider.meta = Some(crate::provider::ProviderMeta {
            usage_script: Some(crate::provider::UsageScript {
                enabled: true,
                language: "javascript".to_string(),
                code: String::new(),
                timeout: Some(10),
                api_key: None,
                base_url: None,
                access_token: None,
                user_id: None,
                template_type: Some("official_subscription".to_string()),
                auto_query_interval: Some(5),
                coding_plan_provider: None,
            }),
            ..Default::default()
        });
        self.save_provider(app_type, &provider)?;
        Ok(())
    }

    pub fn init_default_official_providers(&self) -> Result<usize, AppError> {
        let seeded = self
            .get_bool_flag("official_providers_seeded")
            .unwrap_or(false);
        let grok_seeded = self
            .get_bool_flag("grokbuild_official_seeded")
            .unwrap_or(false);
        let agy_seeded = self.get_bool_flag("agy_official_seeded").unwrap_or(false);
        if seeded && grok_seeded && agy_seeded {
            return Ok(0);
        }
        // Existing users need the new app's seed, but deliberately deleted
        // providers for previously initialized apps must stay deleted.
        let mut inserted = 0usize;
        let now_ms = chrono::Utc::now().timestamp_millis();

        for seed in OFFICIAL_SEEDS {
            let already_seeded = match seed.app_type {
                crate::app_config::AppType::Agy => agy_seeded,
                crate::app_config::AppType::GrokBuild => seeded && grok_seeded,
                _ => seeded,
            };
            if already_seeded {
                continue;
            }
            let app_type = seed.app_type.as_str();
            if self.get_provider_by_id(seed.id, app_type)?.is_some() {
                continue;
            }

            self.insert_official_seed(seed, now_ms)?;
            inserted += 1;
            log::info!("✓ Seeded official provider: {} ({})", seed.name, app_type);
        }

        self.set_setting("official_providers_seeded", "true")?;
        self.set_setting("grokbuild_official_seeded", "true")?;
        self.set_setting("agy_official_seeded", "true")?;
        Ok(inserted)
    }

    /// 保存供应商（新增或更新）
    ///
    /// The app's copy becomes the app's binding, and its shared fields update
    /// the pool provider every app sees. Alternate endpoint URLs change only
    /// through `add_custom_endpoint` / `remove_custom_endpoint` once the
    /// provider exists.
    pub fn save_provider(&self, app_type: &str, provider: &Provider) -> Result<(), AppError> {
        self.store(app_type, provider, Save::Replace)
    }

    /// Save an app copy that may predate another app's change: only the
    /// shared fields it changed since it was projected reach the pool. The
    /// whole-config persist uses this, so untouched copies of a provider in
    /// other apps cannot undo an edit.
    pub(crate) fn save_provider_changes(
        &self,
        app_type: &str,
        provider: &Provider,
    ) -> Result<(), AppError> {
        self.store(app_type, provider, Save::Changes)
    }

    fn store(&self, app_type: &str, provider: &Provider, save: Save) -> Result<(), AppError> {
        let mut conn = lock_conn!(self.conn);
        let tx = conn.transaction().map_err(db_error)?;
        store_app_provider(&tx, app_type, provider, None, save)?;
        tx.commit().map_err(db_error)
    }

    /// Delete a provider from the pool, and so from every app. A provider an
    /// app is using cannot go.
    pub fn delete_provider(&self, app_type: &str, id: &str) -> Result<(), AppError> {
        let mut conn = lock_conn!(self.conn);
        let (takeover, failover, queued, this_queued): (bool, bool, i64, bool) = conn
            .query_row(
                "SELECT
                    COALESCE((SELECT enabled FROM proxy_config WHERE app_type = ?1), 0),
                    COALESCE((SELECT auto_failover_enabled FROM proxy_config WHERE app_type = ?1), 0),
                    (SELECT COUNT(*) FROM app_bindings WHERE app_type = ?1 AND in_failover_queue = 1),
                    COALESCE((SELECT in_failover_queue FROM app_bindings
                              WHERE app_type = ?1 AND provider_id = ?2), 0)",
                params![app_type, id],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
            )
            .map_err(db_error)?;
        if takeover && failover && this_queued && queued == 1 {
            return Err(AppError::InvalidInput(
                crate::t!("At least one provider must remain in the failover queue while proxy failover is active.", "代理故障转移启用时，队列中必须至少保留一个供应商。").to_string(),
            ));
        }

        // Remove the app's binding; the pool provider goes with its last one.
        let tx = conn.transaction().map_err(db_error)?;
        let Some(binding) = load_binding(&tx, app_type, id)? else {
            return Ok(());
        };
        for statement in [
            "DELETE FROM app_bindings WHERE app_type = ?1 AND provider_id = ?2",
            "DELETE FROM provider_health WHERE app_type = ?1 AND provider_id = ?2",
            "DELETE FROM proxy_failover_live_snapshots WHERE app_type = ?1 AND provider_id = ?2",
        ] {
            tx.execute(statement, params![app_type, id])
                .map_err(db_error)?;
        }
        let bound: bool = tx
            .query_row(
                "SELECT EXISTS(SELECT 1 FROM app_bindings WHERE pool_id = ?1)",
                params![binding.pool_id],
                |row| row.get(0),
            )
            .map_err(db_error)?;
        if !bound {
            for statement in [
                "DELETE FROM pool_endpoints WHERE provider_id = ?1",
                "DELETE FROM pool_providers WHERE id = ?1",
            ] {
                tx.execute(statement, params![binding.pool_id])
                    .map_err(db_error)?;
            }
        }
        tx.commit().map_err(db_error)?;
        Ok(())
    }

    /// 设置当前供应商
    pub fn set_current_provider(&self, app_type: &str, id: &str) -> Result<(), AppError> {
        let mut conn = lock_conn!(self.conn);
        let tx = conn.transaction().map_err(db_error)?;
        tx.execute(
            "UPDATE app_bindings SET is_current = 0 WHERE app_type = ?1",
            params![app_type],
        )
        .map_err(db_error)?;
        tx.execute(
            "UPDATE app_bindings SET is_current = 1 WHERE app_type = ?1 AND provider_id = ?2",
            params![app_type, id],
        )
        .map_err(db_error)?;
        tx.commit().map_err(db_error)?;
        Ok(())
    }

    /// 更新供应商的 settings_config（仅更新配置，不改变其他字段）
    pub fn update_provider_settings_config(
        &self,
        app_type: &str,
        provider_id: &str,
        settings_config: &serde_json::Value,
    ) -> Result<(), AppError> {
        let Some(mut provider) = self.get_provider_by_id(provider_id, app_type)? else {
            return Ok(());
        };
        provider.settings_config = settings_config.clone();
        self.save_provider(app_type, &provider)
    }

    /// Shared Codex launches must not overwrite configuration edits or another
    /// provider's login refresh when they capture credentials on exit.
    pub(crate) fn update_codex_provider_auth(
        &self,
        provider_id: &str,
        auth: &serde_json::Value,
        expected_auth_source: &str,
    ) -> Result<(), AppError> {
        let mut conn = lock_conn!(self.conn);
        let tx = conn
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
            .map_err(db_error)?;
        let Some(mut provider) = load_app_provider(&tx, "codex", provider_id)? else {
            return Err(AppError::Database(
                rusqlite::Error::QueryReturnedNoRows.to_string(),
            ));
        };
        let current_auth = provider
            .settings_config
            .get("auth")
            .filter(|auth| auth.is_object())
            .cloned()
            .unwrap_or_else(|| serde_json::json!({}));
        if format!("{:x}", Sha256::digest(current_auth.to_string().as_bytes()))
            != expected_auth_source
        {
            return Ok(());
        }
        if let Some(settings) = provider.settings_config.as_object_mut() {
            settings.insert("auth".to_string(), auth.clone());
        } else {
            provider.settings_config = serde_json::json!({ "auth": auth });
        }
        store_app_provider(&tx, "codex", &provider, None, Save::Changes)?;
        tx.commit().map_err(db_error)
    }

    /// 添加自定义端点
    pub fn add_custom_endpoint(
        &self,
        app_type: &str,
        provider_id: &str,
        url: &str,
    ) -> Result<(), AppError> {
        self.edit_alternates(app_type, provider_id, |alternates| {
            if !alternates.iter().any(|existing| existing == url) {
                alternates.push(url.to_string());
            }
        })
    }

    /// 移除自定义端点
    pub fn remove_custom_endpoint(
        &self,
        app_type: &str,
        provider_id: &str,
        url: &str,
    ) -> Result<(), AppError> {
        self.edit_alternates(app_type, provider_id, |alternates| {
            alternates.retain(|existing| existing != url)
        })
    }

    /// Alternate URLs belong to the endpoint the app reaches.
    fn edit_alternates(
        &self,
        app_type: &str,
        provider_id: &str,
        edit: impl FnOnce(&mut Vec<String>),
    ) -> Result<(), AppError> {
        let app = parse_app(app_type)?;
        let mut conn = lock_conn!(self.conn);
        let tx = conn
            .transaction()
            .map_err(|e| AppError::Database(e.to_string()))?;
        let Some(binding) = load_binding(&tx, app_type, provider_id)? else {
            return Ok(());
        };
        let Some(mut pool) = load_pool(&tx, &binding.pool_id)? else {
            return Ok(());
        };
        let view = app_view(&app, &pool, provider_id, Some(&binding));
        let format = crate::pool::apps::extract(&app, &view).format;
        let Some(endpoint) = pool
            .endpoints
            .iter_mut()
            .find(|endpoint| Some(endpoint.format) == format)
        else {
            return Ok(());
        };
        edit(&mut endpoint.alternates);
        store_pool(&tx, &pool)?;
        tx.commit().map_err(|e| AppError::Database(e.to_string()))
    }
}

/// Store an app's provider: its shared fields in the pool, its copy in the
/// app's binding. `current` also sets or clears the app's current flag.
///
/// Only the shared fields the copy changed since it was projected reach the
/// pool (see `pool::merge`).
pub(crate) fn store_app_provider(
    conn: &rusqlite::Connection,
    app_type: &str,
    provider: &Provider,
    current: Option<bool>,
    save: Save,
) -> Result<(), AppError> {
    let app = parse_app(app_type)?;
    let mut provider = std::borrow::Cow::Borrowed(provider);
    let pool_id = match load_binding(conn, app_type, &provider.id)? {
        Some(binding) => binding.pool_id,
        None => {
            // A new binding starts a pool provider: whatever pool the copy
            // came from (a duplicate's source) is not this one.
            forget_base(provider.to_mut());
            let pool_id = unique_id(&provider.id, |candidate| {
                load_pool(conn, candidate).map_or(true, |pool| pool.is_some())
            });
            insert_binding(conn, app_type, &provider.id, &pool_id, &provider)?;
            pool_id
        }
    };
    if save == Save::Replace {
        forget_base(provider.to_mut());
    }
    let provider = provider.as_ref();
    let existing = load_pool(conn, &pool_id)?;
    let mut pool = crate::pool::merge(&app, provider, existing.as_ref());
    pool.id = pool_id;
    if let Some(existing) = existing.as_ref() {
        keep_endpoints_in_use(conn, app_type, &provider.id, existing, &mut pool)?;
    }
    store_pool(conn, &pool)?;
    let mut copy = provider.clone();
    forget_base(&mut copy);
    conn.execute(
        "UPDATE app_bindings SET settings = ?3, in_failover_queue = in_failover_queue
         WHERE app_type = ?1 AND provider_id = ?2",
        params![app_type, provider.id, settings_text(&copy)?],
    )
    .map_err(db_error)?;
    if let Some(current) = current {
        if current {
            conn.execute(
                "UPDATE app_bindings SET is_current = 0 WHERE app_type = ?1",
                params![app_type],
            )
            .map_err(db_error)?;
        }
        conn.execute(
            "UPDATE app_bindings SET is_current = ?3 WHERE app_type = ?1 AND provider_id = ?2",
            params![app_type, provider.id, current],
        )
        .map_err(db_error)?;
    }
    Ok(())
}

/// How a save treats the shared fields of the copy.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Save {
    /// The copy is authoritative: every shared field it holds is stored.
    Replace,
    /// Only shared fields changed since the copy was projected are stored.
    Changes,
}

/// An endpoint another binding of the pool provider points at stays: that
/// app's copy names its format, and removing it would leave the copy aimed at
/// a URL in another format.
fn keep_endpoints_in_use(
    conn: &rusqlite::Connection,
    app_type: &str,
    provider_id: &str,
    existing: &crate::domain::Provider,
    pool: &mut crate::domain::Provider,
) -> Result<(), AppError> {
    let mut stmt = conn
        .prepare("SELECT app_type, provider_id, settings FROM app_bindings WHERE pool_id = ?1")
        .map_err(db_error)?;
    let rows = stmt
        .query_map(params![pool.id], |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, String>(2)?,
            ))
        })
        .map_err(db_error)?;
    for row in rows {
        let (other_app, other_id, settings) = row.map_err(db_error)?;
        if other_app == app_type && other_id == provider_id {
            continue;
        }
        let (Ok(app), Ok(copy)) = (
            parse_app(&other_app),
            serde_json::from_str::<Provider>(&settings),
        ) else {
            continue;
        };
        let Some(format) = crate::pool::apps::extract(&app, &copy).format else {
            continue;
        };
        if pool.endpoint(format).is_none() {
            if let Some(endpoint) = existing.endpoint(format) {
                pool.endpoints.push(endpoint.clone());
            }
        }
    }
    Ok(())
}

fn forget_base(provider: &mut Provider) {
    if let Some(meta) = provider.meta.as_mut() {
        meta.pool_base = None;
    }
}

/// A copy as stored in its binding: the pool's endpoint list it carries for
/// the form belongs to the pool, not to the binding.
fn settings_text(provider: &Provider) -> Result<String, AppError> {
    let mut stored = std::borrow::Cow::Borrowed(provider);
    if provider
        .meta
        .as_ref()
        .is_some_and(|meta| meta.pool_endpoints.is_some())
    {
        if let Some(meta) = stored.to_mut().meta.as_mut() {
            meta.pool_endpoints = None;
        }
    }
    serde_json::to_string(stored.as_ref()).map_err(|e| {
        AppError::Database(crate::t!(
            format!("Failed to serialize settings_config: {e}"),
            format!("序列化 settings_config 失败: {e}")
        ))
    })
}

/// A new binding for `id`; the pool row it names is stored right after.
fn insert_binding(
    conn: &rusqlite::Connection,
    app_type: &str,
    id: &str,
    pool_id: &str,
    provider: &Provider,
) -> Result<(), AppError> {
    // The pool row must exist first for the foreign key.
    if load_pool(conn, pool_id)?.is_none() {
        let placeholder = crate::domain::Provider::new(
            pool_id,
            provider.name.clone(),
            crate::domain::Credential::ApiKey {
                key: String::new(),
                header: Default::default(),
            },
        );
        store_pool(conn, &placeholder)?;
    }
    conn.execute(
        "INSERT INTO app_bindings (app_type, provider_id, pool_id, settings, in_failover_queue)
         VALUES (?1, ?2, ?3, ?4, ?5)",
        params![
            app_type,
            id,
            pool_id,
            settings_text(provider)?,
            provider.in_failover_queue
        ],
    )
    .map_err(db_error)?;
    Ok(())
}

/// `base` if `taken` says it is free, else the first free `base-N`.
fn unique_id(base: &str, mut taken: impl FnMut(&str) -> bool) -> String {
    if !taken(base) {
        return base.to_string();
    }
    (2..)
        .map(|n| format!("{base}-{n}"))
        .find(|candidate| !taken(candidate))
        .expect("an unused id")
}

fn load_app_provider(
    conn: &rusqlite::Connection,
    app_type: &str,
    id: &str,
) -> Result<Option<Provider>, AppError> {
    let app = parse_app(app_type)?;
    let Some(binding) = load_binding(conn, app_type, id)? else {
        return Ok(None);
    };
    let Some(pool) = load_pool(conn, &binding.pool_id)? else {
        return Ok(None);
    };
    Ok(Some(app_view(&app, &pool, id, Some(&binding))))
}

fn parse_app(app_type: &str) -> Result<crate::app_config::AppType, AppError> {
    app_type.parse()
}

/// What the database keeps of an app's binding.
pub(crate) struct BindingRow {
    pub pool_id: String,
    pub settings: serde_json::Value,
    pub in_failover_queue: bool,
}

fn app_view(
    app: &crate::app_config::AppType,
    pool: &crate::domain::Provider,
    id: &str,
    binding: Option<&BindingRow>,
) -> Provider {
    let stored = binding
        .filter(|binding| !binding.settings.is_null())
        .map(|binding| {
            let mut stored = crate::domain::AppBinding::new(app.clone(), pool.id.clone());
            stored.settings = binding.settings.clone();
            stored
        });
    let mut provider = crate::pool::project(app, pool, stored.as_ref());
    provider.id = id.to_string();
    provider.in_failover_queue = binding.is_some_and(|binding| binding.in_failover_queue);
    if provider.meta.is_none() {
        provider.meta = Some(ProviderMeta::default());
    }
    provider
}

fn db_error(error: impl std::fmt::Display) -> AppError {
    AppError::Database(error.to_string())
}

/// A `pool_providers` row as selected by `POOL_COLUMNS`.
struct PoolRow {
    id: String,
    name: String,
    credential: String,
    quota: String,
    data: String,
    sort_index: Option<i64>,
    created_at: Option<i64>,
}

impl PoolRow {
    fn read(row: &rusqlite::Row<'_>) -> rusqlite::Result<Self> {
        Ok(Self {
            id: row.get(0)?,
            name: row.get(1)?,
            credential: row.get(2)?,
            quota: row.get(3)?,
            data: row.get(4)?,
            sort_index: row.get(5)?,
            created_at: row.get(6)?,
        })
    }
}

fn row_to_pool(
    conn: &rusqlite::Connection,
    row: PoolRow,
) -> Result<crate::domain::Provider, AppError> {
    let PoolRow {
        id,
        name,
        credential,
        quota,
        data,
        sort_index,
        created_at,
    } = row;
    let mut value: serde_json::Value = serde_json::from_str(&data).map_err(db_error)?;
    let object = value
        .as_object_mut()
        .ok_or_else(|| db_error(format!("pool provider {id} data is not an object")))?;
    object.insert("id".into(), serde_json::Value::String(id.clone()));
    object.insert("name".into(), serde_json::Value::String(name));
    object.insert(
        "credential".into(),
        serde_json::from_str(&credential).map_err(db_error)?,
    );
    object.insert(
        "quota".into(),
        serde_json::from_str(&quota).map_err(db_error)?,
    );
    object.insert("sortIndex".into(), serde_json::json!(sort_index));
    object.insert("createdAt".into(), serde_json::json!(created_at));
    let mut stmt = conn
        .prepare("SELECT data FROM pool_endpoints WHERE provider_id = ?1 ORDER BY position")
        .map_err(db_error)?;
    let endpoints = stmt
        .query_map(params![id], |row| row.get::<_, String>(0))
        .map_err(db_error)?
        .map(|row| {
            row.map_err(db_error)
                .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).map_err(db_error))
        })
        .collect::<Result<Vec<_>, _>>()?;
    object.insert("endpoints".into(), serde_json::Value::Array(endpoints));
    serde_json::from_value(value).map_err(db_error)
}

const POOL_COLUMNS: &str = "id, name, credential, quota, data, sort_index, created_at";

fn load_pools(conn: &rusqlite::Connection) -> Result<Vec<crate::domain::Provider>, AppError> {
    let mut stmt = conn
        .prepare(&format!(
            "SELECT {POOL_COLUMNS} FROM pool_providers
             ORDER BY COALESCE(sort_index, 999999), created_at ASC, id ASC"
        ))
        .map_err(db_error)?;
    let rows = stmt
        .query_map([], PoolRow::read)
        .map_err(db_error)?
        .collect::<Result<Vec<_>, _>>()
        .map_err(db_error)?;
    rows.into_iter().map(|row| row_to_pool(conn, row)).collect()
}

pub(crate) fn load_pool(
    conn: &rusqlite::Connection,
    id: &str,
) -> Result<Option<crate::domain::Provider>, AppError> {
    let row = conn.query_row(
        &format!("SELECT {POOL_COLUMNS} FROM pool_providers WHERE id = ?1"),
        params![id],
        PoolRow::read,
    );
    match row {
        Ok(row) => Ok(Some(row_to_pool(conn, row)?)),
        Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
        Err(error) => Err(db_error(error)),
    }
}

pub(crate) fn store_pool(
    conn: &rusqlite::Connection,
    pool: &crate::domain::Provider,
) -> Result<(), AppError> {
    let mut data = serde_json::to_value(pool).map_err(db_error)?;
    let object = data
        .as_object_mut()
        .expect("provider serializes to an object");
    let credential = object.remove("credential").unwrap_or_default();
    let quota = object
        .remove("quota")
        .unwrap_or_else(|| serde_json::json!({"type": "none"}));
    for key in ["id", "name", "endpoints", "sortIndex", "createdAt"] {
        object.remove(key);
    }
    conn.execute(
        "INSERT INTO pool_providers (id, name, credential, quota, data, sort_index, created_at)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)
         ON CONFLICT(id) DO UPDATE SET name = excluded.name, credential = excluded.credential,
             quota = excluded.quota, data = excluded.data, sort_index = excluded.sort_index,
             created_at = excluded.created_at",
        params![
            pool.id,
            pool.name,
            credential.to_string(),
            quota.to_string(),
            data.to_string(),
            pool.sort_index.map(|index| index as i64),
            pool.created_at,
        ],
    )
    .map_err(db_error)?;
    conn.execute(
        "DELETE FROM pool_endpoints WHERE provider_id = ?1",
        params![pool.id],
    )
    .map_err(db_error)?;
    for (position, endpoint) in pool.endpoints.iter().enumerate() {
        conn.execute(
            "INSERT INTO pool_endpoints (provider_id, position, format, data) VALUES (?1, ?2, ?3, ?4)",
            params![
                pool.id,
                position as i64,
                endpoint.format.as_str(),
                serde_json::to_string(endpoint).map_err(db_error)?,
            ],
        )
        .map_err(db_error)?;
    }
    Ok(())
}

fn binding_from_row(pool_id: String, settings: String, in_failover_queue: bool) -> BindingRow {
    BindingRow {
        pool_id,
        settings: serde_json::from_str(&settings).unwrap_or(serde_json::Value::Null),
        in_failover_queue,
    }
}

pub(crate) fn load_binding(
    conn: &rusqlite::Connection,
    app_type: &str,
    id: &str,
) -> Result<Option<BindingRow>, AppError> {
    match conn.query_row(
        "SELECT pool_id, settings, in_failover_queue FROM app_bindings
         WHERE app_type = ?1 AND provider_id = ?2",
        params![app_type, id],
        |row| Ok(binding_from_row(row.get(0)?, row.get(1)?, row.get(2)?)),
    ) {
        Ok(binding) => Ok(Some(binding)),
        Err(rusqlite::Error::QueryReturnedNoRows) => Ok(None),
        Err(error) => Err(db_error(error)),
    }
}

fn load_bindings(
    conn: &rusqlite::Connection,
    app_type: &str,
) -> Result<HashMap<String, BindingRow>, AppError> {
    let mut stmt = conn
        .prepare(
            "SELECT provider_id, pool_id, settings, in_failover_queue FROM app_bindings
             WHERE app_type = ?1",
        )
        .map_err(db_error)?;
    let rows = stmt
        .query_map(params![app_type], |row| {
            Ok((
                row.get::<_, String>(0)?,
                binding_from_row(row.get(1)?, row.get(2)?, row.get(3)?),
            ))
        })
        .map_err(db_error)?;
    rows.collect::<Result<HashMap<_, _>, _>>().map_err(db_error)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::Database;
    use serde_json::json;

    fn provider(id: &str) -> Provider {
        Provider::with_id(
            id.to_string(),
            id.to_string(),
            json!({"env": {"BASE_URL": "https://example.com"}}),
            None,
        )
    }

    #[test]
    fn delete_provider_rejects_last_failover_queue_entry_while_active() -> Result<(), AppError> {
        let db = Database::memory()?;
        db.save_provider("claude", &provider("current"))?;
        db.save_provider("claude", &provider("queued"))?;
        db.set_current_provider("claude", "current")?;
        db.add_to_failover_queue("claude", "queued")?;
        db.set_proxy_flags_sync("claude", true, true)?;

        let err = db.delete_provider("claude", "queued").unwrap_err();

        assert!(matches!(err, AppError::InvalidInput(_)));
        assert!(db.get_provider_by_id("queued", "claude")?.is_some());
        Ok(())
    }

    #[test]
    fn apps_with_the_same_id_keep_separate_providers() -> Result<(), AppError> {
        let db = Database::memory()?;
        let mut claude = provider("default");
        claude.settings_config = json!({"env": {"ANTHROPIC_AUTH_TOKEN": "claude-key"}});
        db.save_provider("claude", &claude)?;
        let mut codex = provider("default");
        codex.settings_config = json!({"auth": {"OPENAI_API_KEY": "codex-key"}, "config": ""});
        db.save_provider("codex", &codex)?;

        let claude = db.get_provider_by_id("default", "claude")?.expect("claude");
        let codex = db.get_provider_by_id("default", "codex")?.expect("codex");
        assert_eq!(
            claude.settings_config["env"]["ANTHROPIC_AUTH_TOKEN"],
            "claude-key"
        );
        assert_eq!(codex.settings_config["auth"]["OPENAI_API_KEY"], "codex-key");

        // The queue speaks the app's ids even though Codex's pool id differs.
        db.add_to_failover_queue("codex", "default")?;
        let queue = db.get_failover_queue("codex")?;
        assert_eq!(
            queue
                .iter()
                .map(|item| item.provider_id.as_str())
                .collect::<Vec<_>>(),
            ["default"]
        );

        db.delete_provider("codex", "default")?;
        assert!(db.get_provider_by_id("default", "claude")?.is_some());
        Ok(())
    }

    #[test]
    fn the_pool_lists_each_provider_with_the_apps_that_use_it() -> Result<(), AppError> {
        let db = Database::memory()?;
        let mut claude = provider("shared");
        claude.settings_config = json!({"env": {"ANTHROPIC_AUTH_TOKEN": "k", "ANTHROPIC_BASE_URL": "https://api.example.com"}});
        db.save_provider("claude", &claude)?;
        db.set_current_provider("claude", "shared")?;
        db.bind_provider("codex", "shared")?;

        let pool = db.list_pool()?;
        assert_eq!(pool.len(), 1);
        assert_eq!(
            pool[0].apps,
            vec![
                PoolUse {
                    app_type: "claude".into(),
                    provider_id: "shared".into(),
                    is_current: true
                },
                PoolUse {
                    app_type: "codex".into(),
                    provider_id: "shared".into(),
                    is_current: false
                },
            ]
        );
        assert_eq!(
            db.get_shared_bindings("claude", "shared")?,
            vec![PoolUse {
                app_type: "codex".into(),
                provider_id: "shared".into(),
                is_current: false
            }]
        );
        assert!(db.get_unbound_providers("codex")?.is_empty());
        Ok(())
    }
}
