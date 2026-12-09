//! The provider pool as the CLI and TUI see it: every pool provider with the
//! apps that use it, binding a pool provider to another app, and keeping the
//! other apps' copies (and live configs) current after an edit.

use indexmap::IndexMap;

use super::ProviderService;
use crate::app_config::AppType;
use crate::database::PoolEntry;
use crate::domain::Dialect;
use crate::error::AppError;
use crate::provider::{Provider, ProviderMeta};
use crate::store::AppState;

impl ProviderService {
    /// Every pool provider and the apps that use it.
    pub fn pool(state: &AppState) -> Result<Vec<PoolEntry>, AppError> {
        state.db.list_pool()
    }

    /// Pool providers `app_type` can use but has not bound, by pool id.
    pub fn unbound(
        state: &AppState,
        app_type: AppType,
    ) -> Result<IndexMap<String, Provider>, AppError> {
        state.db.get_unbound_providers(app_type.as_str())
    }

    /// Bind pool provider `pool_id` to `app_type`; returns the app's copy.
    /// The copy is not made current.
    pub fn bind(state: &AppState, app_type: AppType, pool_id: &str) -> Result<Provider, AppError> {
        let provider = state.db.bind_provider(app_type.as_str(), pool_id)?;
        let mut config = state.config.write().map_err(AppError::from)?;
        config.ensure_app(&app_type);
        if let Some(manager) = config.get_manager_mut(&app_type) {
            manager
                .providers
                .insert(provider.id.clone(), provider.clone());
        }
        Ok(provider)
    }

    /// Choose the dialect of `app_type`'s provider `id`; `None` leaves it to
    /// the endpoint's host.
    pub fn set_dialect(
        state: &AppState,
        app_type: AppType,
        id: &str,
        dialect: Option<Dialect>,
    ) -> Result<Provider, AppError> {
        let mut provider = Self::get_provider(state, app_type.clone(), id)?;
        provider
            .meta
            .get_or_insert_with(ProviderMeta::default)
            .dialect = dialect;
        Self::update(state, app_type.clone(), provider)?;
        Self::get_provider(state, app_type, id)
    }

    /// The stored fingerprints of the pool provider behind `app_type`'s `id`.
    pub(super) fn pool_base_of(
        state: &AppState,
        app_type: &AppType,
        id: &str,
    ) -> Option<std::collections::BTreeMap<String, String>> {
        state
            .db
            .get_provider_by_id(id, app_type.as_str())
            .ok()
            .flatten()
            .and_then(|provider| provider.meta)
            .and_then(|meta| meta.pool_base)
    }

    /// `refresh_shared_copies`, when saving `id` changed the pool provider
    /// (its fingerprints differ from `before`).
    pub(super) fn refresh_shared_copies_if_changed(
        state: &AppState,
        app_type: &AppType,
        id: &str,
        before: Option<std::collections::BTreeMap<String, String>>,
    ) {
        if Self::pool_base_of(state, app_type, id) != before {
            Self::refresh_shared_copies(state, app_type, id);
        }
    }

    /// After `app_type`'s provider `id` was saved, give every other app that
    /// uses the same pool provider its fresh copy, rewriting its live config
    /// where that copy is in use. A failure there is logged: the edit itself
    /// is already saved.
    fn refresh_shared_copies(state: &AppState, app_type: &AppType, id: &str) {
        let shared = match state.db.get_shared_bindings(app_type.as_str(), id) {
            Ok(shared) => shared,
            Err(error) => {
                log::warn!("shared copies of {app_type:?}/{id}: {error}");
                return;
            }
        };
        for used in shared {
            let Ok(other) = used.app_type.parse::<AppType>() else {
                continue;
            };
            if matches!(other, AppType::Pi) {
                continue;
            }
            let copy = match state
                .db
                .get_provider_by_id(&used.provider_id, other.as_str())
            {
                Ok(Some(copy)) => copy,
                Ok(None) => continue,
                Err(error) => {
                    log::warn!("shared copy {other:?}/{}: {error}", used.provider_id);
                    continue;
                }
            };
            if let Err(error) = Self::update_with_live_sync(state, other.clone(), copy, true) {
                log::warn!(
                    "refresh shared copy {other:?}/{}: {error}",
                    used.provider_id
                );
            }
        }
    }
}
