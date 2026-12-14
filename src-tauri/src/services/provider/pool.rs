//! The provider pool as the CLI and TUI see it: every pool provider with the
//! apps that use it, binding a pool provider to another app, and keeping the
//! other apps' copies (and live configs) current after an edit.

use indexmap::IndexMap;
use std::collections::HashSet;

use super::ProviderService;
use crate::app_config::AppType;
use crate::database::PoolEntry;
use crate::domain::Dialect;
use crate::error::AppError;
use crate::provider::{Provider, ProviderMeta};
use crate::provider_preset_builtin::BuiltinProviderPresetId;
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
        Self::bind_with(state, app_type, pool_id, None, None)
    }

    /// After `provider` was added to `app_type`: a provider from a vendor
    /// preset gets every endpoint the vendor serves, and every other app
    /// that can use it (directly or through the proxy) gets its own copy,
    /// from its own version of the preset where it has one. Additive apps
    /// also get it in their live config. Failures are logged: the provider
    /// itself is already saved.
    pub(crate) fn share_after_add(state: &AppState, app_type: &AppType, provider: &Provider) {
        let pool_id = match state.db.pool_id_of(app_type.as_str(), &provider.id) {
            Ok(Some(pool_id)) => pool_id,
            Ok(None) => return,
            Err(error) => {
                log::warn!("share {app_type:?}/{}: {error}", provider.id);
                return;
            }
        };
        let preset = effective_preset(app_type, provider);
        if let Some(preset) = preset {
            let endpoints = crate::provider_preset_builtin::preset_endpoints(preset);
            if let Err(error) = state.db.add_pool_endpoints(&pool_id, &endpoints) {
                log::warn!("endpoints of {pool_id}: {error}");
            }
        }
        Self::share_pool_provider(state, &pool_id, Some(app_type), preset);
        if let Err(error) = state.reload_config_snapshot_from_db() {
            log::warn!("reload after sharing {pool_id}: {error}");
        }
    }

    fn share_pool_provider(
        state: &AppState,
        pool_id: &str,
        except: Option<&AppType>,
        preset: Option<BuiltinProviderPresetId>,
    ) {
        let preset = Self::adopt_vendor(state, pool_id).or(preset);
        for other in AppType::all() {
            if Some(&other) == except {
                continue;
            }
            let oauth = match state.db.get_unbound_providers(other.as_str()) {
                Ok(unbound) => match unbound.get(pool_id) {
                    Some(view) => subscription_kind(view).map(|kind| (kind, card_account(view))),
                    None => continue,
                },
                Err(error) => {
                    log::warn!("share {pool_id} with {other:?}: {error}");
                    continue;
                }
            };
            if let Err(error) = state.reload_config_snapshot_from_db() {
                log::warn!("reload before sharing with {other:?}: {error}");
                return;
            }
            // A signed-in account is one card per app: an app with a card
            // for it keeps that one. The app's own login is its Official card.
            if let Some((kind, account)) = &oauth {
                if Self::has_account_card(state, &other, *kind, account.as_deref())
                    || (kind.native_app().as_ref() == Some(&other)
                        && account.is_some()
                        && *account == native_account(*kind))
                {
                    continue;
                }
            }
            let oauth = oauth.map(|(kind, _)| kind);
            let base = match (preset, oauth) {
                (Some(preset), _) => {
                    crate::provider_preset_builtin::preset_provider(&other, preset)
                }
                (None, Some(kind)) => subscription_card(&other, kind),
                (None, None) => None,
            };
            match Self::bind_with(state, other.clone(), pool_id, base.as_ref(), None) {
                // Pi lists what its models.json holds, so the copy goes there.
                Ok(copy) if matches!(other, AppType::Pi) => {
                    if let Err(error) = crate::pi_config::insert_pi_provider(
                        &copy.id,
                        &super::pi::live_settings(&copy),
                    ) {
                        log::warn!("share {pool_id} with Pi models.json: {error}");
                    }
                }
                Ok(copy) if other.is_additive_mode() => {
                    if let Err(error) =
                        Self::update_with_live_sync(state, other.clone(), copy, true)
                    {
                        log::warn!("share {pool_id} with {other:?} live config: {error}");
                    }
                }
                Ok(_) => {}
                Err(error) => log::warn!("share {pool_id} with {other:?}: {error}"),
            }
        }
    }

    /// The vendor preset pool provider `pool_id` (an API key) uses an address
    /// of; the provider then gains the vendor's endpoints and models.
    fn adopt_vendor(state: &AppState, pool_id: &str) -> Option<BuiltinProviderPresetId> {
        let pool = state.db.get_pool_provider(pool_id).ok()??;
        if !matches!(pool.credential, crate::domain::Credential::ApiKey { .. }) {
            return None;
        }
        let preset = crate::provider_preset_builtin::preset_at(
            pool.endpoints
                .iter()
                .map(|endpoint| endpoint.base_url.as_str()),
        )?;
        match state.db.adopt_vendor(
            pool_id,
            &crate::provider_preset_builtin::preset_endpoints(preset),
            &crate::provider_preset_builtin::preset_models(preset),
        ) {
            Ok(true) => Self::direct_routed_copies(state, pool_id, preset),
            Ok(false) => {}
            Err(error) => log::warn!("vendor endpoints of {pool_id}: {error}"),
        }
        Some(preset)
    }

    /// The apps' copies of pool provider `pool_id` that went through the
    /// proxy but can now reach one of its endpoints directly are rewritten
    /// to use it.
    fn direct_routed_copies(state: &AppState, pool_id: &str, preset: BuiltinProviderPresetId) {
        let Ok(Some(pool)) = state.db.get_pool_provider(pool_id) else {
            return;
        };
        if let Err(error) = state.reload_config_snapshot_from_db() {
            log::warn!("reload before re-projecting {pool_id}: {error}");
            return;
        }
        for app in AppType::all() {
            if matches!(app, AppType::Pi)
                || !matches!(
                    crate::domain::resolve(&app, &pool, None),
                    crate::domain::Resolution::Direct(_)
                )
            {
                continue;
            }
            let Ok(copies) = Self::list(state, app.clone()) else {
                continue;
            };
            for copy in copies.into_values() {
                let bound = matches!(
                    state.db.pool_id_of(app.as_str(), &copy.id),
                    Ok(Some(bound)) if bound == pool_id
                );
                if !bound || !crate::pool::requires_routing(&app, &copy) {
                    continue;
                }
                let fresh = direct_copy(&app, &pool, &copy, Some(preset));
                if let Err(error) = Self::update_with_live_sync(state, app.clone(), fresh, true) {
                    log::warn!("re-project {app:?}/{}: {error}", copy.id);
                }
            }
        }
    }

    /// Before `provider` is added to `app_type`: when it is a pool provider
    /// already (the same API key at one of the same addresses), bind that
    /// one here. Otherwise the provider to add, renamed `Name (2)`… when
    /// another pool provider has its name: a different key is a separate
    /// account, kept for switching or failover.
    pub(crate) fn prepare_add(
        state: &AppState,
        app_type: &AppType,
        provider: Provider,
    ) -> Result<PreparedAdd, AppError> {
        if matches!(app_type, AppType::Pi) {
            return Ok(PreparedAdd::Add(Box::new(provider)));
        }
        // An app has one "Official" card: its own sign-in.
        if is_app_login(app_type, &provider)
            && Self::list(state, app_type.clone())?
                .values()
                .any(|existing| is_app_login(app_type, existing))
        {
            return Err(AppError::InvalidInput(
                crate::t!(
                    format!("{} already lists its official sign-in.", app_type.as_str()),
                    format!("{} 已有官方登录卡片。", app_type.as_str())
                )
                .to_string(),
            ));
        }
        if let Some(pool_id) = Self::same_pool_provider(state, app_type, &provider)? {
            if Self::add_as_existing(state, app_type, &pool_id, &provider)? {
                return Ok(PreparedAdd::Bound);
            }
        }
        Ok(PreparedAdd::Add(Box::new(Self::with_free_name(
            state, provider,
        ))))
    }

    /// Whether an entry found in additive app `app_type`'s own config is
    /// not a provider to import: a subscription card's address at the local
    /// proxy (the card is shown again from the sign-in), or a pool provider
    /// already known, which the app is now bound to.
    pub(crate) fn import_is_known(
        state: &AppState,
        app_type: &AppType,
        provider: &Provider,
    ) -> bool {
        if crate::pool::apps::extract(app_type, provider)
            .base_url
            .is_some_and(|url| crate::pool::is_proxy_card_address(&url))
        {
            return true;
        }
        // An app may list the same account twice on purpose (two entries
        // in its config); only an app without a copy is bound to it.
        let bind = || -> Result<bool, AppError> {
            let Some(pool_id) = Self::same_pool_provider(state, app_type, provider)? else {
                return Ok(false);
            };
            let has_copy = state
                .db
                .get_all_providers(app_type.as_str())?
                .into_keys()
                .any(|id| {
                    matches!(state.db.pool_id_of(app_type.as_str(), &id), Ok(Some(bound)) if bound == pool_id)
                });
            if has_copy {
                return Ok(false);
            }
            Self::add_as_existing(state, app_type, &pool_id, provider)
        };
        match bind() {
            Ok(bound) => bound,
            Err(error) => {
                log::warn!(
                    "look up {app_type:?} provider {} in the pool: {error}",
                    provider.id
                );
                false
            }
        }
    }

    /// `provider`, found in `app_type`'s own config, is a pool provider
    /// already known (the same key at the same address): the app's copy of
    /// it, bound now when the app has none. `None`: it is a new provider.
    pub(super) fn imported_as_existing(
        state: &AppState,
        app_type: &AppType,
        provider: &Provider,
    ) -> Result<Option<String>, AppError> {
        let Some(pool_id) = Self::same_pool_provider(state, app_type, provider)? else {
            return Ok(None);
        };
        let bound = state
            .db
            .get_all_providers(app_type.as_str())?
            .into_keys()
            .find(|id| {
                matches!(state.db.pool_id_of(app_type.as_str(), id), Ok(Some(bound)) if bound == pool_id)
            });
        if bound.is_some() {
            return Ok(bound);
        }
        Ok(
            Self::add_as_existing(state, app_type, &pool_id, provider)?
                .then(|| provider.id.clone()),
        )
    }

    fn same_pool_provider(
        state: &AppState,
        app_type: &AppType,
        provider: &Provider,
    ) -> Result<Option<String>, AppError> {
        let (candidate, _) = crate::pool::split(app_type, provider, None);
        // One subscription account is one pool provider.
        if let crate::domain::Credential::OAuth { kind, account_id } = &candidate.credential {
            return Ok(state.db.list_pool()?.into_iter().find_map(|entry| {
                matches!(
                    &entry.provider.credential,
                    crate::domain::Credential::OAuth { kind: other, account_id: other_account }
                        if other == kind && other_account == account_id
                )
                .then_some(entry.provider.id)
            }));
        }
        let crate::domain::Credential::ApiKey { key, .. } = &candidate.credential else {
            return Ok(None);
        };
        if key.trim().is_empty() {
            return Ok(None);
        }
        let mut urls: Vec<String> = candidate
            .endpoints
            .iter()
            .map(|endpoint| crate::domain::url_key(&endpoint.base_url))
            .collect();
        if let Some(preset) = effective_preset(app_type, provider) {
            urls.extend(
                crate::provider_preset_builtin::preset_endpoints(preset)
                    .iter()
                    .map(|endpoint| crate::domain::url_key(&endpoint.base_url)),
            );
        }
        urls.retain(|url| !url.is_empty());
        Ok(state.db.list_pool()?.into_iter().find_map(|entry| {
            let same_key = matches!(
                &entry.provider.credential,
                crate::domain::Credential::ApiKey { key: other, .. } if other == key
            );
            let same_address = entry
                .provider
                .endpoints
                .iter()
                .any(|endpoint| urls.contains(&crate::domain::url_key(&endpoint.base_url)));
            (same_key && same_address).then_some(entry.provider.id)
        }))
    }

    /// Bind pool provider `pool_id` to `app_type` as `provider`: the pool
    /// first gains the endpoints `provider` brings, so the app's copy talks
    /// to its own format. Returns false when the app has it already or
    /// cannot use it: the caller adds the provider as a card of its own.
    fn add_as_existing(
        state: &AppState,
        app_type: &AppType,
        pool_id: &str,
        provider: &Provider,
    ) -> Result<bool, AppError> {
        let bound_here = Self::list(state, app_type.clone())?
            .keys()
            .any(|id| matches!(state.db.pool_id_of(app_type.as_str(), id), Ok(Some(bound)) if bound == pool_id));
        // A second card in the same app (other models, say) stays its own.
        if bound_here {
            return Ok(false);
        }
        let preset = effective_preset(app_type, provider);
        let mut endpoints = crate::pool::split(app_type, provider, None).0.endpoints;
        if let Some(preset) = preset {
            endpoints.extend(crate::provider_preset_builtin::preset_endpoints(preset));
        }
        state.db.add_pool_endpoints(pool_id, &endpoints)?;
        if !state
            .db
            .get_unbound_providers(app_type.as_str())?
            .contains_key(pool_id)
        {
            return Ok(false);
        }
        state.reload_config_snapshot_from_db()?;
        let copy = Self::bind_with(
            state,
            app_type.clone(),
            pool_id,
            Some(provider),
            Some(&provider.id),
        )?;
        if app_type.is_additive_mode() {
            Self::update_with_live_sync(state, app_type.clone(), copy, true)?;
        }
        // New endpoints can make the provider usable in more apps.
        Self::share_pool_provider(state, pool_id, Some(app_type), preset);
        state.reload_config_snapshot_from_db()?;
        Ok(true)
    }

    /// A pool name `provider` does not share with another pool provider
    /// (`Name (2)`, `Name (3)`…), so accounts of one vendor stay apart.
    fn with_free_name(state: &AppState, mut provider: Provider) -> Provider {
        // A sign-in card is told apart by the account it shows.
        if subscription_kind(&provider).is_some() {
            return provider;
        }
        let Ok(pool) = state.db.list_pool() else {
            return provider;
        };
        let taken = |name: &str| pool.iter().any(|entry| entry.provider.name == name);
        if taken(&provider.name) {
            let base = provider.name.clone();
            if let Some(n) = (2..).find(|n| !taken(&format!("{base} ({n})"))) {
                provider.name = format!("{base} ({n})");
            }
        }
        provider
    }

    fn bind_with(
        state: &AppState,
        app_type: AppType,
        pool_id: &str,
        base: Option<&Provider>,
        id_hint: Option<&str>,
    ) -> Result<Provider, AppError> {
        let provider = state
            .db
            .bind_provider_with(app_type.as_str(), pool_id, base, id_hint)?;
        let mut config = state.config.write().map_err(AppError::from)?;
        config.ensure_app(&app_type);
        if let Some(manager) = config.get_manager_mut(&app_type) {
            manager
                .providers
                .insert(provider.id.clone(), provider.clone());
        }
        Ok(provider)
    }

    /// The pool's provider ids, to tell later which providers are new.
    pub(crate) fn pool_ids(state: &AppState) -> Result<HashSet<String>, AppError> {
        Ok(state
            .db
            .list_pool()?
            .into_iter()
            .map(|entry| entry.provider.id)
            .collect())
    }

    /// Share the providers that entered the pool since `before` with every app
    /// that can use them. Start-up imports each app's own config first and
    /// shares afterwards, so an entry found in two apps' configs is one
    /// provider rather than an import plus a shared copy.
    pub(crate) fn share_new_pool_providers(state: &AppState, before: &HashSet<String>) {
        let entries = match state.db.list_pool() {
            Ok(entries) => entries,
            Err(error) => {
                log::warn!("share imported providers: {error}");
                return;
            }
        };
        let mut shared = false;
        for entry in entries {
            if !before.contains(&entry.provider.id) {
                Self::share_pool_provider(state, &entry.provider.id, None, None);
                shared = true;
            }
        }
        if shared {
            if let Err(error) = state.reload_config_snapshot_from_db() {
                log::warn!("reload after sharing imported providers: {error}");
            }
        }
    }

    /// Whether an app the proxy does not take over uses a subscription card:
    /// its own config names the card's address, which the daemon's card
    /// worker answers. A card only listed here, not in the config, needs no
    /// worker.
    pub(crate) fn card_worker_wanted(state: &AppState) -> bool {
        AppType::all()
            .filter(|app| app.is_additive_mode())
            .any(|app| {
                // Only a card the app's own config names is in use there.
                let Some(text) = additive_config_text(&app) else {
                    return false;
                };
                let Ok(providers) = state.db.get_all_providers(app.as_str()) else {
                    return false;
                };
                let hidden = Self::signed_out_cards(&app, &providers);
                providers.iter().any(|(id, provider)| {
                    !hidden.contains(id)
                        && super::subscription_at_proxy(&app, provider).is_some()
                        && text.contains(&crate::pool::proxy_card_path(&app, id))
                })
            })
    }

    /// Run the card worker while some app uses a subscription card at its
    /// address, and stop it once none does. Card entries written for an
    /// older address are rewritten first. The daemon is asked only when the
    /// card port does not already match, so a steady state costs one local
    /// connection attempt.
    pub(crate) fn sync_card_worker(state: &AppState) {
        if let Some(wanted) = Self::card_worker_change(state) {
            Self::request_card_worker(wanted);
        }
    }

    /// [`Self::sync_card_worker`] with the daemon request on its own thread,
    /// for the TUI's event loop.
    pub(crate) fn sync_card_worker_in_background(state: &AppState) {
        if let Some(wanted) = Self::card_worker_change(state) {
            #[cfg(feature = "test-hooks")]
            Self::request_card_worker(wanted);
            #[cfg(not(feature = "test-hooks"))]
            std::thread::spawn(move || Self::request_card_worker(wanted));
        }
    }

    /// Whether the card worker should start (`Some(true)`) or stop
    /// (`Some(false)`); `None` when the card port already matches.
    fn card_worker_change(state: &AppState) -> Option<bool> {
        let wanted = Self::card_worker_wanted(state);
        if wanted {
            Self::refresh_card_addresses(state);
        }
        #[cfg(feature = "test-hooks")]
        {
            Some(wanted)
        }
        #[cfg(not(feature = "test-hooks"))]
        {
            (wanted != card_port_listening()).then_some(wanted)
        }
    }

    fn request_card_worker(wanted: bool) {
        #[cfg(feature = "test-hooks")]
        crate::test_hooks::record_card_worker_request(wanted);
        #[cfg(not(feature = "test-hooks"))]
        if let Err(error) = crate::services::ProxyService::set_card_worker_blocking(wanted) {
            log::warn!("card worker: {error}");
        }
    }

    /// Rewrite the card entries an app's config still holds at another
    /// address (a release that used the proxy's main port, or a changed card
    /// port), so they reach the card worker.
    fn refresh_card_addresses(state: &AppState) {
        let origin = super::local_proxy_origin();
        for app in AppType::all().filter(|app| app.is_additive_mode()) {
            let Some(text) = additive_config_text(&app) else {
                continue;
            };
            let Ok(providers) = state.db.get_all_providers(app.as_str()) else {
                continue;
            };
            let hidden = Self::signed_out_cards(&app, &providers);
            for (id, provider) in providers {
                if hidden.contains(&id) || super::subscription_at_proxy(&app, &provider).is_none() {
                    continue;
                }
                let path = crate::pool::proxy_card_path(&app, &id);
                if text.contains(&path) && !text.contains(&format!("{origin}{path}")) {
                    if let Err(error) =
                        Self::update_with_live_sync(state, app.clone(), provider, true)
                    {
                        log::warn!("rewrite card address {}/{id}: {error}", app.as_str());
                    }
                }
            }
        }
    }

    /// At start-up: subscription cards follow the sign-ins, hiding the
    /// cards of a sign-in that is gone and showing those that are signed in.
    pub fn reconcile_sign_on_cards(state: &AppState) -> Result<(), AppError> {
        Self::hide_native_subscription_cards(state)?;
        Self::show_signed_in_subscriptions(state);
        Ok(())
    }

    /// Show the subscriptions that are signed in: ChatGPT (cc-switch-tui's
    /// sign-in or the Codex CLI's own) and xAI (cc-switch-tui's or Grok's
    /// own) each get a card in every other app that can use them. Claude
    /// Code and Antigravity sign-ins serve only their own app ("Official").
    pub fn show_signed_in_subscriptions(state: &AppState) -> Vec<AppType> {
        let mut added = Vec::new();
        for kind in [
            crate::domain::OAuthKind::ChatGpt,
            crate::domain::OAuthKind::Xai,
        ] {
            if !subscription_signed_in(kind) {
                continue;
            }
            match Self::add_subscription_cards_to_apps(state, kind) {
                Ok(apps) => added.extend(apps),
                Err(error) => log::warn!("{kind:?} subscription cards: {error}"),
            }
        }
        // An app that is signed in has its Official card, even after the
        // card was deleted.
        for app in [
            AppType::Claude,
            AppType::Codex,
            AppType::GrokBuild,
            AppType::Gemini,
            AppType::Agy,
        ] {
            let has_login_card = Self::list(state, app.clone()).is_ok_and(|providers| {
                providers.iter().any(|(id, provider)| {
                    // A card for another account stored here is not the
                    // app's own sign-in.
                    crate::database::is_official_seed_id(id)
                        || (is_app_login(&app, provider) && card_account(provider).is_none())
                })
            });
            if has_login_card || crate::services::subscription::app_signed_in(&app) != Some(true) {
                continue;
            }
            match state.db.restore_official_provider(&app) {
                Ok(true) => added.push(app),
                Ok(false) => {}
                Err(error) => log::warn!("{} Official card: {error}", app.as_str()),
            }
        }
        if !added.is_empty() {
            if let Err(error) = state.reload_config_snapshot_from_db() {
                log::warn!("reload after showing sign-ins: {error}");
            }
        }
        added
    }

    /// Cards whose sign-in is gone, which the lists leave out until the
    /// user signs in again: subscription cards when the subscription is not
    /// signed in, and the Official card when the app itself is signed out.
    pub fn signed_out_cards(
        app_type: &AppType,
        providers: &IndexMap<String, Provider>,
    ) -> std::collections::HashSet<String> {
        let mut subscriptions: std::collections::HashMap<crate::domain::OAuthKind, bool> =
            Default::default();
        let mut accounts: std::collections::HashMap<crate::domain::OAuthKind, Vec<String>> =
            Default::default();
        let mut own: Option<Option<bool>> = None;
        providers
            .iter()
            .filter(|(id, provider)| {
                if let Some(kind) = subscription_kind(provider) {
                    // A card bound to an account is signed out once that
                    // account is removed.
                    if let Some(account) = card_account(provider) {
                        if kind == crate::domain::OAuthKind::GithubCopilot {
                            return false;
                        }
                        return !accounts
                            .entry(kind)
                            .or_insert_with(|| managed_accounts(kind).0)
                            .contains(&account);
                    }
                    return !*subscriptions
                        .entry(kind)
                        .or_insert_with(|| subscription_signed_in(kind));
                }
                if crate::database::is_official_seed_id(id) || is_app_login(app_type, provider) {
                    let signed_in = *own.get_or_insert_with(|| {
                        crate::services::subscription::app_signed_in(app_type)
                    });
                    return signed_in == Some(false);
                }
                false
            })
            .map(|(id, _)| id.clone())
            .collect()
    }

    /// Whether any sign-in changed since the last call (the first call
    /// reports a change), so cached lists can be rebuilt.
    pub fn sign_ins_changed() -> bool {
        use crate::domain::OAuthKind;
        static LAST: std::sync::Mutex<Option<Vec<String>>> = std::sync::Mutex::new(None);
        let mut now: Vec<String> = [
            AppType::Claude,
            AppType::Codex,
            AppType::GrokBuild,
            AppType::Gemini,
            AppType::Agy,
        ]
        .iter()
        .map(|app| format!("{:?}", crate::services::subscription::app_signed_in(app)))
        .collect();
        for kind in [OAuthKind::ChatGpt, OAuthKind::Xai] {
            now.push(subscription_signed_in(kind).to_string());
            now.extend(managed_accounts(kind).0);
        }
        let mut last = LAST.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let changed = last.as_ref() != Some(&now);
        *last = Some(now);
        changed
    }

    /// A subscription's own app signs in itself ("XX Official"), so a card
    /// for the subscription there is a duplicate: drop it unless it is in
    /// use.
    fn hide_native_subscription_cards(state: &AppState) -> Result<(), AppError> {
        let mut removed = false;
        for entry in state.db.list_pool()? {
            let crate::domain::Credential::OAuth { kind, account_id } = entry.provider.credential
            else {
                continue;
            };
            let Some(native) = kind.native_app() else {
                continue;
            };
            // Other accounts than the app's own login stay.
            if account_id.is_some() && account_id != native_account(kind) {
                continue;
            }
            for used in entry.apps {
                if used.app_type != native.as_str() || used.is_current {
                    continue;
                }
                state.reload_config_snapshot_from_db()?;
                if let Err(error) = Self::delete(state, native.clone(), &used.provider_id) {
                    log::warn!("hide {kind:?} card in {native:?}: {error}");
                }
                removed = true;
            }
        }
        if removed {
            state.reload_config_snapshot_from_db()?;
        }
        Ok(())
    }

    /// Give every app that can use subscription `kind` (other than its own
    /// app, which signs in itself) one card per signed-in account, each
    /// showing its account like an API key. Before any account is stored
    /// here, the app's own login is offered as one card that follows the
    /// default account (it is taken over on first use). Returns the apps
    /// that got a card.
    pub fn add_subscription_cards(
        state: &AppState,
        kind: crate::domain::OAuthKind,
    ) -> Result<Vec<AppType>, AppError> {
        let added = Self::add_subscription_cards_to_apps(state, kind)?;
        if added.iter().any(AppType::is_additive_mode) {
            // Those apps reach the new cards at the card worker.
            Self::sync_card_worker(state);
        }
        Ok(added)
    }

    fn add_subscription_cards_to_apps(
        state: &AppState,
        kind: crate::domain::OAuthKind,
    ) -> Result<Vec<AppType>, AppError> {
        let apps: Vec<AppType> = kind
            .allowed_apps()
            .iter()
            .filter(|app| Some((*app).clone()) != kind.native_app())
            .filter(|app| subscription_card(app, kind).is_some())
            .cloned()
            .collect();
        let Some(first) = apps.first().cloned() else {
            return Ok(Vec::new());
        };
        let (accounts, default) = managed_accounts(kind);
        let native = native_account(kind);
        let wanted: Vec<Option<String>> = if accounts.is_empty() {
            vec![None]
        } else {
            Self::pin_default_cards(state, kind, default.as_deref())?;
            accounts.into_iter().map(Some).collect()
        };
        let mut added = Vec::new();
        for account in wanted {
            // Another account than the app's own login is a card there too.
            let mut apps = apps.clone();
            if let Some(own) = kind.native_app() {
                if account.is_some() && account != native {
                    apps.push(own);
                }
            }
            let without: Vec<AppType> = apps
                .iter()
                .filter(|app| !Self::has_account_card(state, app, kind, account.as_deref()))
                .cloned()
                .collect();
            if without.is_empty() {
                continue;
            }
            let existing = state.db.list_pool()?.into_iter().find(|entry| {
                matches!(
                    &entry.provider.credential,
                    crate::domain::Credential::OAuth { kind: other, account_id }
                        if *other == kind && *account_id == account
                )
            });
            let pool_id = match existing {
                Some(entry) => entry.provider.id,
                None => {
                    let ids: Vec<String> =
                        Self::list(state, first.clone())?.keys().cloned().collect();
                    let mut card =
                        new_subscription_card(&first, kind, &ids).expect("filtered above");
                    if let Some(account) = &account {
                        bind_account(&mut card, kind, account);
                    }
                    Self::add_with_live_sync(state, first.clone(), card.clone(), true)?;
                    state
                        .db
                        .pool_id_of(first.as_str(), &card.id)?
                        .ok_or_else(|| not_found(&card.id))?
                }
            };
            Self::share_pool_provider(state, &pool_id, None, None);
            state.reload_config_snapshot_from_db()?;
            added.extend(
                without
                    .into_iter()
                    .filter(|app| Self::has_account_card(state, app, kind, account.as_deref())),
            );
        }
        added.sort_by_key(|app| app.as_str().to_string());
        added.dedup();
        Ok(added)
    }

    /// Once accounts are stored here, a card that follows the default
    /// account is pinned to it, so every card names one account. When the
    /// default account has a card already, the following card is removed
    /// from the apps where it is not in use.
    fn pin_default_cards(
        state: &AppState,
        kind: crate::domain::OAuthKind,
        default: Option<&str>,
    ) -> Result<(), AppError> {
        let Some(default) = default else {
            return Ok(());
        };
        let pool = state.db.list_pool()?;
        let of_kind = |entry: &crate::database::PoolEntry, account: Option<&str>| {
            matches!(
                &entry.provider.credential,
                crate::domain::Credential::OAuth { kind: other, account_id }
                    if *other == kind && account_id.as_deref() == account
            )
        };
        let mut pinned_exists = pool.iter().any(|entry| of_kind(entry, Some(default)));
        let mut changed = false;
        for entry in pool.iter().filter(|entry| of_kind(entry, None)) {
            let in_use = entry.apps.iter().any(|used| used.is_current);
            if pinned_exists && in_use {
                // Pinning it would make a second card for the default
                // account; it keeps following the default account until
                // another card is chosen, then goes.
                continue;
            }
            if pinned_exists {
                for used in &entry.apps {
                    let Ok(app) = used.app_type.parse::<AppType>() else {
                        continue;
                    };
                    state.reload_config_snapshot_from_db()?;
                    if let Err(error) = Self::delete(state, app, &used.provider_id) {
                        log::warn!("remove default-following {kind:?} card: {error}");
                    }
                }
            } else {
                state.db.set_pool_credential(
                    &entry.provider.id,
                    &crate::domain::Credential::OAuth {
                        kind,
                        account_id: Some(default.to_string()),
                    },
                )?;
                pinned_exists = true;
            }
            changed = true;
        }
        if changed {
            state.reload_config_snapshot_from_db()?;
        }
        Ok(())
    }

    /// Whether `app` lists a card for `account` of subscription `kind`
    /// (`None`: the card that follows the default account).
    fn has_account_card(
        state: &AppState,
        app: &AppType,
        kind: crate::domain::OAuthKind,
        account: Option<&str>,
    ) -> bool {
        Self::list(state, app.clone()).is_ok_and(|providers| {
            providers.values().any(|provider| {
                subscription_kind(provider) == Some(kind)
                    && card_account(provider).as_deref() == account
            })
        })
    }

    /// Give the pool provider behind `app_type`'s `id` an endpoint in another
    /// wire format (the vendor's Anthropic- or OpenAI-compatible address).
    /// Apps that reached the provider through the proxy and now reach it
    /// directly at this endpoint get a copy for it, keeping their model
    /// choices; apps that could not use it before get one.
    pub fn add_endpoint(
        state: &AppState,
        app_type: AppType,
        id: &str,
        format: crate::domain::WireFormat,
        url: &str,
    ) -> Result<crate::domain::Provider, AppError> {
        if matches!(app_type, AppType::Pi) {
            return Err(AppError::InvalidInput(
                crate::t!(
                    "Pi providers are not in the shared pool.",
                    "Pi 的供应商不在共享池中。"
                )
                .into(),
            ));
        }
        let url = url.trim();
        if url.is_empty() {
            return Err(AppError::InvalidInput(
                crate::t!("The endpoint URL is empty.", "端点地址为空。").into(),
            ));
        }
        let pool_id = state
            .db
            .pool_id_of(app_type.as_str(), id)?
            .ok_or_else(|| not_found(id))?;
        let before = state
            .db
            .get_pool_provider(&pool_id)?
            .ok_or_else(|| not_found(id))?;
        // A dialect the user chose for the provider holds for the new
        // endpoint too; otherwise it follows the URL.
        let mut endpoint =
            crate::domain::Endpoint::new(format, crate::domain::Dialect::infer(format, url), url);
        if let Some(chosen) = before.endpoints.iter().find(|known| known.dialect_chosen) {
            endpoint.dialect = chosen.dialect;
            endpoint.dialect_chosen = true;
        }
        if !state.db.add_pool_endpoints(&pool_id, &[endpoint])? {
            return Err(AppError::InvalidInput(
                crate::t!(
                    format!("{id} already has a {} endpoint.", format.as_str()),
                    format!("{id} 已有 {} 端点。", format.as_str())
                )
                .to_string(),
            ));
        }
        let pool = state
            .db
            .get_pool_provider(&pool_id)?
            .ok_or_else(|| not_found(id))?;
        let preset = state
            .db
            .get_provider_by_id(id, app_type.as_str())?
            .and_then(|own| effective_preset(&app_type, &own));
        let mut uses = state.db.get_shared_bindings(app_type.as_str(), id)?;
        uses.push(crate::database::PoolUse {
            app_type: app_type.as_str().to_string(),
            provider_id: id.to_string(),
            is_current: false,
        });
        for used in uses {
            let Ok(app) = used.app_type.parse::<AppType>() else {
                continue;
            };
            if matches!(app, AppType::Pi) {
                continue;
            }
            // Only apps this endpoint turns from routed to direct.
            let direct_here = matches!(
                crate::domain::resolve(&app, &pool, None),
                crate::domain::Resolution::Direct(direct) if direct.format == format
            );
            if !direct_here {
                continue;
            }
            if let Err(error) = state.reload_config_snapshot_from_db() {
                log::warn!("reload before re-projecting {app:?}: {error}");
                break;
            }
            let Ok(Some(copy)) = state.db.get_provider_by_id(&used.provider_id, app.as_str())
            else {
                continue;
            };
            if !crate::pool::requires_routing(&app, &copy) {
                continue;
            }
            let fresh = direct_copy(&app, &pool, &copy, preset);
            if let Err(error) = Self::update_with_live_sync(state, app.clone(), fresh, true) {
                log::warn!("re-project {app:?}/{}: {error}", copy.id);
            }
        }
        Self::share_pool_provider(state, &pool_id, None, preset);
        state.reload_config_snapshot_from_db()?;
        Ok(pool)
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
            // Whole-config saves write every in-memory copy back, so each
            // copy must be the stored one before another app is saved.
            if let Err(error) = state.reload_config_snapshot_from_db() {
                log::warn!("reload before refreshing {other:?}: {error}");
                return;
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
            // Pi's own save strips the metadata the pool keeps (dialect,
            // fingerprints) and would write it back: only its models.json
            // follows the stored copy.
            let refreshed = if matches!(other, AppType::Pi) {
                crate::pi_config::replace_pi_provider_if_present(
                    &copy.id,
                    &super::pi::live_settings(&copy),
                )
                .map(|_| true)
            } else {
                Self::update_with_live_sync(state, other.clone(), copy, true)
            };
            if let Err(error) = refreshed {
                log::warn!(
                    "refresh shared copy {other:?}/{}: {error}",
                    used.provider_id
                );
            }
        }
    }
}

/// What `ProviderService::prepare_add` decided.
pub(crate) enum PreparedAdd {
    /// The provider was in the pool already and is now bound to the app.
    Bound,
    /// Add this provider.
    Add(Box<Provider>),
}

/// The vendor preset `provider` still follows: it was added from one and
/// still points at one of the vendor's addresses (a preset pointed at a
/// reseller is the reseller's provider).
pub(crate) fn effective_preset(
    app_type: &AppType,
    provider: &Provider,
) -> Option<BuiltinProviderPresetId> {
    let Some(preset) = provider
        .meta
        .as_ref()
        .and_then(|meta| meta.preset.as_deref())
        .and_then(BuiltinProviderPresetId::parse)
    else {
        // Not made from a preset (found in an app's own config, say): the
        // vendor whose address it uses.
        let (pool, _) = crate::pool::split(app_type, provider, None);
        return crate::provider_preset_builtin::preset_at(
            pool.endpoints
                .iter()
                .map(|endpoint| endpoint.base_url.as_str()),
        );
    };
    let vendor: Vec<String> = crate::provider_preset_builtin::preset_endpoints(preset)
        .iter()
        .map(|endpoint| crate::domain::url_key(&endpoint.base_url))
        .collect();
    crate::pool::split(app_type, provider, None)
        .0
        .endpoints
        .iter()
        .any(|endpoint| vendor.contains(&crate::domain::url_key(&endpoint.base_url)))
        .then_some(preset)
}

/// `app`'s copy of `pool` for the endpoint it now reaches directly, from
/// the app's own version of the preset where there is one, keeping the
/// routed copy's id, failover place and model choices.
fn direct_copy(
    app: &AppType,
    pool: &crate::domain::Provider,
    routed: &Provider,
    preset: Option<BuiltinProviderPresetId>,
) -> Provider {
    let base =
        preset.and_then(|preset| crate::provider_preset_builtin::preset_provider(app, preset));
    let binding = base.and_then(|base| {
        let mut binding = crate::domain::AppBinding::new(app.clone(), pool.id.clone());
        binding.settings = serde_json::to_value(base).ok()?;
        Some(binding)
    });
    let mut fresh = crate::pool::project(app, pool, binding.as_ref());
    fresh.id = routed.id.clone();
    fresh.in_failover_queue = routed.in_failover_queue;
    if let (Some(meta), Some(old)) = (fresh.meta.as_mut(), routed.meta.as_ref()) {
        meta.preset = old.preset.clone();
        meta.apply_common_config = old.apply_common_config;
    }
    carry_model_choices(app, routed, &mut fresh);
    fresh
}

fn carry_model_choices(app: &AppType, from: &Provider, to: &mut Provider) {
    match app {
        AppType::Claude => {
            const KEYS: [&str; 6] = [
                "ANTHROPIC_MODEL",
                "ANTHROPIC_DEFAULT_HAIKU_MODEL",
                "ANTHROPIC_DEFAULT_SONNET_MODEL",
                "ANTHROPIC_DEFAULT_OPUS_MODEL",
                "ANTHROPIC_SMALL_FAST_MODEL",
                "ANTHROPIC_REASONING_MODEL",
            ];
            let Some(old) = from
                .settings_config
                .get("env")
                .and_then(|env| env.as_object())
            else {
                return;
            };
            let Some(env) = to
                .settings_config
                .get_mut("env")
                .and_then(|env| env.as_object_mut())
            else {
                return;
            };
            for key in KEYS {
                if let Some(value) = old.get(key) {
                    env.insert(key.to_string(), value.clone());
                }
            }
        }
        AppType::Codex => {
            let read = |provider: &Provider| {
                provider
                    .settings_config
                    .get("config")
                    .and_then(|config| config.as_str())
                    .and_then(|config| config.parse::<toml_edit::DocumentMut>().ok())
            };
            let (Some(old), Some(mut new)) = (read(from), read(to)) else {
                return;
            };
            for key in ["model", "model_reasoning_effort"] {
                if let Some(value) = old.get(key).and_then(|item| item.as_value()) {
                    new[key] = toml_edit::value(value.clone());
                }
            }
            to.settings_config["config"] = serde_json::Value::String(new.to_string());
        }
        _ => {}
    }
}

fn not_found(id: &str) -> AppError {
    AppError::localized(
        "provider.not_found",
        format!("供应商不存在: {id}"),
        format!("Provider not found: {id}"),
    )
}

/// `app`'s card for subscription `kind`, from the app's template. Card
/// templates belong to the CLI, so a library-only build has none.
#[cfg(not(feature = "cli"))]
fn subscription_card(_app: &AppType, _kind: crate::domain::OAuthKind) -> Option<Provider> {
    None
}

/// A new card for subscription `kind` in `app`, with an id not in `ids`.
fn new_subscription_card(
    app: &AppType,
    kind: crate::domain::OAuthKind,
    ids: &[String],
) -> Option<Provider> {
    #[allow(unused_mut)]
    let mut card = subscription_card(app, kind)?;
    #[cfg(feature = "cli")]
    {
        card.id = crate::cli::commands::provider_input::generate_provider_id(&card.name, ids);
    }
    #[cfg(not(feature = "cli"))]
    let _ = ids;
    Some(card)
}

/// `app`'s card for subscription `kind`, from the app's template.
#[cfg(feature = "cli")]
fn subscription_card(app: &AppType, kind: crate::domain::OAuthKind) -> Option<Provider> {
    use crate::cli::commands::provider_input::{
        build_provider_from_add_template, ProviderAddTemplate,
    };
    let template = match kind {
        crate::domain::OAuthKind::ChatGpt => ProviderAddTemplate::CodexOauth,
        crate::domain::OAuthKind::Xai => ProviderAddTemplate::XaiOauth,
        crate::domain::OAuthKind::GithubCopilot => return None,
    };
    crate::cli::commands::provider_input::subscription_template_app(app, template)?;
    build_provider_from_add_template(app, template, &[]).ok()
}

/// The account a subscription card is bound to (`None`: the default one).
fn card_account(view: &Provider) -> Option<String> {
    let meta = view.meta.as_ref()?;
    meta.github_account_id
        .clone()
        .or_else(|| meta.auth_binding.as_ref()?.account_id.clone())
        .map(|id| id.trim().to_string())
        .filter(|id| !id.is_empty())
}

/// Bind subscription card `card` to managed account `account`.
fn bind_account(card: &mut Provider, kind: crate::domain::OAuthKind, account: &str) {
    card.meta.get_or_insert_with(Default::default).auth_binding =
        Some(crate::provider::AuthBinding {
            source: crate::provider::AuthBindingSource::ManagedAccount,
            auth_provider: Some(kind.legacy_provider_type().to_string()),
            account_id: Some(account.to_string()),
        });
}

/// The stored account that is the login of subscription `kind`'s own app
/// (`codex login`, `grok login`), if that login is stored here.
fn native_account(kind: crate::domain::OAuthKind) -> Option<String> {
    use crate::domain::OAuthKind;
    match kind {
        OAuthKind::ChatGpt => crate::blocking::run_async(
            crate::services::codex_oauth::CodexOAuthService::native_login_account_id(),
        ),
        OAuthKind::Xai => {
            let live = crate::grok_auth::read_login(&crate::grok_auth::auth_path()).ok()??;
            managed_accounts(kind)
                .0
                .into_iter()
                .find(|id| *id == live.account_id)
        }
        OAuthKind::GithubCopilot => None,
    }
}

/// The accounts stored here for subscription `kind`, and the default one.
fn managed_accounts(kind: crate::domain::OAuthKind) -> (Vec<String>, Option<String>) {
    use crate::domain::OAuthKind;
    if kind == OAuthKind::GithubCopilot {
        return (Vec::new(), None);
    }
    let accounts = crate::blocking::run_async(crate::services::AuthService::list_accounts(
        kind.legacy_provider_type(),
    ))
    .unwrap_or_default();
    let default = accounts
        .iter()
        .find(|account| account.is_default)
        .map(|account| account.id.clone());
    (
        accounts.into_iter().map(|account| account.id).collect(),
        default,
    )
}

/// The subscription an app's view of a pool provider uses, if any.
fn subscription_kind(view: &Provider) -> Option<crate::domain::OAuthKind> {
    match view.meta.as_ref()?.provider_type.as_deref()? {
        "codex_oauth" => Some(crate::domain::OAuthKind::ChatGpt),
        "xai_oauth" => Some(crate::domain::OAuthKind::Xai),
        _ => None,
    }
}

/// Whether `provider` is `app`'s own sign-in (its "Official" card).
fn is_app_login(app: &AppType, provider: &Provider) -> bool {
    matches!(
        crate::pool::split(app, provider, None).0.credential,
        crate::domain::Credential::AppLogin { .. }
    )
}

/// Whether subscription `kind` is signed in: the login of the app it belongs
/// to (which the proxy takes over), or a sign-in made in cc-switch-tui. A
/// taken-over login stops counting once the app signs out.
fn subscription_signed_in(kind: crate::domain::OAuthKind) -> bool {
    use crate::domain::OAuthKind;
    match kind {
        OAuthKind::ChatGpt => {
            // The login in auth.json, which the proxy can take over; one kept
            // aside while Codex uses an API key cannot be.
            matches!(
                crate::codex_config::read_native_chatgpt_login(),
                Ok(Some(_))
            ) || crate::blocking::run_async(
                crate::services::codex_oauth::CodexOAuthService::has_own_sign_in(),
            )
        }
        OAuthKind::Xai => {
            crate::services::subscription::app_signed_in(&AppType::GrokBuild) == Some(true)
                || crate::blocking::run_async(
                    crate::proxy::providers::xai_oauth_auth::XaiOAuthManager::shared()
                        .has_own_sign_in(),
                )
        }
        OAuthKind::GithubCopilot => false,
    }
}

/// The config file an app the proxy does not take over reads its providers
/// from, as text.
fn additive_config_text(app: &AppType) -> Option<String> {
    let path = match app {
        AppType::OpenCode => crate::opencode_config::get_opencode_config_path(),
        AppType::Hermes => crate::hermes_config::get_hermes_config_path(),
        AppType::OpenClaw => crate::openclaw_config::get_openclaw_config_path(),
        AppType::Pi => crate::pi_config::get_pi_models_path().ok()?,
        _ => return None,
    };
    std::fs::read_to_string(path).ok()
}

/// Whether something listens on the card port on this machine.
#[cfg(not(feature = "test-hooks"))]
fn card_port_listening() -> bool {
    let origin = super::local_proxy_origin();
    let Some(address) = origin
        .strip_prefix("http://")
        .and_then(|address| address.parse::<std::net::SocketAddr>().ok())
    else {
        return false;
    };
    std::net::TcpStream::connect_timeout(&address, std::time::Duration::from_millis(200)).is_ok()
}
