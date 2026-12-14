//! The provider pool seen through one app.
//!
//! Every provider lives once in the pool (`domain::Provider`). An app sees it
//! as the provider shape its settings use (`provider::Provider`): its binding
//! keeps the app's last saved copy, and [`project`] writes the pool's current
//! shared fields (credential, endpoint URL, name, billing…) into that copy.
//! [`split`] is the other direction: an app's provider becomes the pool
//! provider plus the app's binding. A provider the app never stored is built
//! from the app's template.

pub mod apps;

use serde_json::Value;

use crate::{
    app_config::AppType,
    domain::{
        self, AppBinding, Credential, Dialect, Endpoint, OAuthKind, ProviderBilling, QuotaSource,
        Resolution, WireFormat,
    },
    provider::{AuthBinding, Provider as AppProvider, ProviderMeta},
};

/// Categories that mean "the app's own sign-in".
const OFFICIAL_CATEGORY: &str = "official";

fn oauth_kind(meta: Option<&ProviderMeta>) -> Option<OAuthKind> {
    meta.and_then(|meta| meta.provider_type.as_deref())
        .and_then(OAuthKind::from_legacy_provider_type)
}

fn managed_account(meta: Option<&ProviderMeta>, kind: OAuthKind) -> Option<String> {
    let meta = meta?;
    if kind == OAuthKind::GithubCopilot {
        if let Some(id) = meta.github_account_id.clone() {
            return Some(id);
        }
    }
    meta.auth_binding
        .as_ref()
        .and_then(|binding| binding.account_id.clone())
}

fn is_app_login(app: &AppType, provider: &AppProvider) -> bool {
    let official = provider
        .category
        .as_deref()
        .is_some_and(|category| category.eq_ignore_ascii_case(OFFICIAL_CATEGORY));
    let codex_official = matches!(app, AppType::Codex) && provider.is_codex_official();
    official || codex_official
}

fn credential_of(app: &AppType, provider: &AppProvider, shared: &apps::Shared) -> Credential {
    let meta = provider.meta.as_ref();
    if let Some(kind) = oauth_kind(meta) {
        return Credential::OAuth {
            kind,
            account_id: managed_account(meta, kind),
        };
    }
    if is_app_login(app, provider) && shared.key.is_none() {
        return Credential::AppLogin { app: app.clone() };
    }
    Credential::ApiKey {
        key: shared.key.clone().unwrap_or_default(),
        header: Default::default(),
    }
}

/// The dialect a subscription credential fixes.
pub(crate) fn credential_dialect(credential: &Credential) -> Option<Dialect> {
    match credential.oauth_kind()? {
        OAuthKind::ChatGpt => Some(Dialect::CodexOAuth),
        OAuthKind::Xai => Some(Dialect::Xai),
        OAuthKind::GithubCopilot => Some(Dialect::Copilot),
    }
}

/// An endpoint's dialect: the one its credential implies, else the one
/// chosen for the provider, else the one its host implies.
fn dialect_of(
    credential: &Credential,
    chosen: Option<Dialect>,
    format: WireFormat,
    url: &str,
) -> Dialect {
    credential_dialect(credential)
        .or(chosen)
        .unwrap_or_else(|| Dialect::infer(format, url))
}

/// An app's provider as the pool provider (updating `existing`, the pool's
/// current copy, if any) and the app's binding.
pub fn split(
    app: &AppType,
    provider: &AppProvider,
    existing: Option<&domain::Provider>,
) -> (domain::Provider, AppBinding) {
    let shared = apps::extract(app, provider);
    let meta = provider.meta.as_ref();
    let credential = credential_of(app, provider, &shared);
    let mut pool = existing.cloned().unwrap_or_else(|| {
        domain::Provider::new(
            provider.id.clone(),
            provider.name.clone(),
            credential.clone(),
        )
    });
    pool.name = provider.name.clone();
    pool.credential = credential;
    pool.website_url = provider.website_url.clone();
    pool.notes = provider.notes.clone();
    pool.icon = provider.icon.clone();
    pool.icon_color = provider.icon_color.clone();
    pool.created_at = provider.created_at.or(pool.created_at);
    pool.sort_index = provider.sort_index.or(pool.sort_index);
    // A form that edited every endpoint sends the whole list; the copy's own
    // endpoint below is then one of them.
    if let Some(endpoints) = meta.and_then(|meta| meta.pool_endpoints.clone()) {
        if !endpoints.is_empty() {
            pool.endpoints = endpoints;
        }
    }

    // The proxy address an app's config names for a subscription is not
    // the subscription's endpoint.
    let base_url = shared
        .base_url
        .clone()
        .filter(|url| !is_proxy_card_address(url));
    if let (Some(format), Some(url)) = (shared.format, base_url) {
        let position = pool
            .endpoints
            .iter()
            .position(|endpoint| endpoint.format == format);
        let dialect = dialect_of(
            &pool.credential,
            meta.and_then(|meta| meta.dialect),
            format,
            &url,
        );
        let endpoint = match position {
            Some(index) => &mut pool.endpoints[index],
            None => {
                pool.endpoints
                    .push(Endpoint::new(format, dialect, url.clone()));
                pool.endpoints.last_mut().expect("pushed")
            }
        };
        endpoint.base_url = url;
        endpoint.dialect = dialect;
        endpoint.dialect_chosen = credential_dialect(&pool.credential).is_none()
            && meta.and_then(|meta| meta.dialect).is_some();
        endpoint.full_url = meta.and_then(|meta| meta.is_full_url).unwrap_or(false);
        if let Some(meta) = meta {
            let mut alternates = meta
                .custom_endpoints
                .values()
                .map(|custom| custom.url.clone())
                .collect::<Vec<_>>();
            alternates.sort();
            endpoint.alternates = alternates;
            endpoint.auto_select = meta.endpoint_auto_select.unwrap_or(false);
        }
    }
    if let Some(model) = shared.model.clone() {
        if !pool.models.contains(&model) {
            pool.models.insert(0, model);
        }
    }
    if let Some(meta) = meta {
        pool.billing = ProviderBilling {
            cost_multiplier: meta.cost_multiplier.clone(),
            pricing_model_source: meta.pricing_model_source.clone(),
            limit_daily_usd: meta.limit_daily_usd.clone(),
            limit_monthly_usd: meta.limit_monthly_usd.clone(),
        };
        pool.max_output_tokens = meta.max_output_tokens;
        pool.http_proxy = meta.proxy_config.clone();
        pool.request_overrides = meta.local_proxy_request_overrides.clone();
        pool.test_config = meta.test_config.clone();
        pool.quota = match (&meta.usage_script, pool.credential.oauth_kind()) {
            (Some(script), _) => QuotaSource::Script {
                script: Box::new(script.clone()),
            },
            (None, Some(kind)) => QuotaSource::Subscription { kind },
            (None, None) => match pool.quota {
                QuotaSource::Script { .. } => QuotaSource::None,
                ref other => other.clone(),
            },
        };
    }

    let mut binding = AppBinding::new(app.clone(), provider.id.clone());
    let mut stored = provider.clone();
    if let Some(meta) = stored.meta.as_mut() {
        meta.pool_endpoints = None;
    }
    binding.settings = serde_json::to_value(&stored).unwrap_or(Value::Null);
    (pool, binding)
}

/// The endpoint an app's stored copy reaches: the one in the format its
/// settings send, else the one `resolve` picks.
fn endpoint_for<'a>(
    app: &AppType,
    pool: &'a domain::Provider,
    format: Option<WireFormat>,
) -> Option<&'a Endpoint> {
    if let Some(endpoint) = format.and_then(|format| pool.endpoint(format)) {
        return Some(endpoint);
    }
    match domain::resolve(app, pool, None) {
        Resolution::Direct(endpoint) => pool.endpoint(endpoint.format),
        Resolution::Routed(route) => pool.endpoint(route.endpoint.format),
        Resolution::Unavailable(_) => pool.endpoints.first(),
    }
}

/// Why `app` must reach `provider` through the local proxy, if it must:
/// `full_url`, `xai_oauth`, or the upstream format's name.
pub(crate) fn routing_requirement(app: &AppType, provider: &AppProvider) -> Option<&'static str> {
    let shared = apps::extract(app, provider);
    let credential = credential_of(app, provider, &shared);
    if matches!(credential, Credential::AppLogin { .. }) {
        return None;
    }
    // The proxy does not take these apps over: their config names a
    // subscription card's address at the proxy, written like any other.
    if app.is_additive_mode() {
        return None;
    }
    let format = shared
        .format
        .unwrap_or_else(|| domain::native_formats(app)[0]);
    let url = shared.base_url.unwrap_or_default();
    let chosen = provider.meta.as_ref().and_then(|meta| meta.dialect);
    let mut endpoint = Endpoint::new(format, dialect_of(&credential, chosen, format, &url), url);
    endpoint.full_url = matches!(credential, Credential::ApiKey { .. })
        && provider
            .meta
            .as_ref()
            .and_then(|meta| meta.is_full_url)
            .unwrap_or(false);
    let mut view = domain::Provider::new(provider.id.clone(), provider.name.clone(), credential);
    view.endpoints.push(endpoint);
    let Resolution::Routed(route) = domain::resolve(app, &view, None) else {
        return None;
    };
    Some(match route.credential.oauth_kind() {
        Some(OAuthKind::Xai) if matches!(app, AppType::Codex) => "xai_oauth",
        Some(_) => WireFormat::OpenAiResponses.as_str(),
        None if route.endpoint.full_url
            && domain::native_formats(app).contains(&route.endpoint.format) =>
        {
            "full_url"
        }
        None if route.endpoint.format == WireFormat::Gemini => "gemini_native",
        None => route.endpoint.format.as_str(),
    })
}

/// The path under the local proxy at which apps it does not take over reach
/// one card: `/p/<app>/<provider id>/v1`.
pub fn proxy_card_path(app: &AppType, id: &str) -> String {
    format!("/p/{}/{}/v1", app.as_str(), id)
}

/// Whether `url` is a card address at the local proxy ([`proxy_card_path`]):
/// its path is `/p/<app>/<id>/v1` for an app the proxy does not take over.
/// The host is whatever the proxy listens on, so only the path decides.
pub fn is_proxy_card_address(url: &str) -> bool {
    let Ok(parsed) = url::Url::parse(url) else {
        return false;
    };
    let segments: Vec<&str> = parsed
        .path()
        .trim_end_matches('/')
        .split('/')
        .skip(1)
        .collect();
    matches!(
        segments.as_slice(),
        ["p", app, id, "v1"]
            if !id.is_empty()
                && <AppType as std::str::FromStr>::from_str(app)
                    .is_ok_and(|app| app.is_additive_mode())
    )
}

/// Whether `app` must reach `provider` through the local proxy.
pub(crate) fn requires_routing(app: &AppType, provider: &AppProvider) -> bool {
    routing_requirement(app, provider).is_some()
}

/// Whether `app` reaches `provider` only while the local proxy runs: a
/// routed provider, or a subscription card in an app the proxy does not take
/// over (its config names the card's address at the proxy).
pub(crate) fn needs_running_proxy(app: &AppType, provider: &AppProvider) -> bool {
    if requires_routing(app, provider) {
        return true;
    }
    if !app.is_additive_mode() {
        return false;
    }
    let shared = apps::extract(app, provider);
    matches!(
        credential_of(app, provider, &shared),
        Credential::OAuth { .. }
    )
}

/// Whether `app` can use `pool` at all.
pub fn visible_in(app: &AppType, pool: &domain::Provider) -> bool {
    match &pool.credential {
        Credential::AppLogin { app: owner } => owner == app,
        // The subscription's own app signs in itself ("Official"); another
        // account of it is a card there too.
        Credential::OAuth {
            kind,
            account_id: None,
        } if kind.native_app().as_ref() == Some(app) => false,
        _ => !matches!(domain::resolve(app, pool, None), Resolution::Unavailable(_)),
    }
}

fn template_for(app: &AppType, pool: &domain::Provider) -> AppProvider {
    let endpoint = endpoint_for(app, pool, None);
    let format = endpoint
        .map(|endpoint| endpoint.format)
        .unwrap_or(WireFormat::Anthropic);
    let key = match &pool.credential {
        Credential::ApiKey { key, .. } => Some(key.as_str()),
        _ => None,
    };
    let (settings, api_format) = apps::template(
        app,
        &pool.name,
        format,
        key,
        endpoint.map(|endpoint| endpoint.base_url.as_str()),
        pool.default_model(),
    );
    let mut provider = AppProvider::with_id(pool.id.clone(), pool.name.clone(), settings, None);
    let mut meta = ProviderMeta {
        api_format,
        ..Default::default()
    };
    if let Some(kind) = pool.credential.oauth_kind() {
        meta.provider_type = Some(kind.legacy_provider_type().to_string());
    }
    if matches!(pool.credential, Credential::AppLogin { .. }) {
        provider.category = Some(OFFICIAL_CATEGORY.to_string());
    }
    // Codex signs in to another ChatGPT account itself: the card is its
    // official sign-in bound to that account (written into auth.json).
    if matches!(app, AppType::Codex)
        && matches!(
            pool.credential,
            Credential::OAuth {
                kind: OAuthKind::ChatGpt,
                account_id: Some(_),
            }
        )
    {
        provider.settings_config = serde_json::json!({"auth": {}, "config": ""});
        provider.category = Some(OFFICIAL_CATEGORY.to_string());
        meta.codex_official = Some(true);
        meta.api_format = None;
    }
    provider.meta = Some(meta);
    provider
}

/// `pool` as `app` sees it, from the app's binding when it has one.
pub fn project(
    app: &AppType,
    pool: &domain::Provider,
    binding: Option<&AppBinding>,
) -> AppProvider {
    let mut provider = binding
        .and_then(|binding| serde_json::from_value::<AppProvider>(binding.settings.clone()).ok())
        .unwrap_or_else(|| template_for(app, pool));
    provider.id = pool.id.clone();
    provider.name = pool.name.clone();
    provider.website_url = pool.website_url.clone();
    provider.notes = pool.notes.clone();
    provider.icon = pool.icon.clone();
    provider.icon_color = pool.icon_color.clone();
    provider.created_at = pool.created_at;
    provider.sort_index = pool.sort_index;

    let copy = apps::extract(app, &provider);
    // A bound copy that names no format is not tied to any pool endpoint.
    let endpoint = if binding.is_some() && copy.format.is_none() {
        None
    } else {
        endpoint_for(app, pool, copy.format).cloned()
    };
    // Only an API key is the pool's to write; subscriptions keep whatever
    // placeholder the app's copy holds.
    let key = match &pool.credential {
        Credential::ApiKey { key, .. } => Some(key.clone()).filter(|key| !key.is_empty()),
        _ => copy.key,
    };
    // Without a pool endpoint the copy's own URL stays.
    let base_url = endpoint
        .as_ref()
        .map(|endpoint| endpoint.base_url.clone())
        .or(copy.base_url);
    if !matches!(pool.credential, Credential::AppLogin { .. }) {
        apps::inject(app, &mut provider, key.as_deref(), base_url.as_deref());
    }

    let meta = provider.meta.get_or_insert_with(ProviderMeta::default);
    meta.cost_multiplier = pool.billing.cost_multiplier.clone();
    meta.pricing_model_source = pool.billing.pricing_model_source.clone();
    meta.limit_daily_usd = pool.billing.limit_daily_usd.clone();
    meta.limit_monthly_usd = pool.billing.limit_monthly_usd.clone();
    meta.max_output_tokens = pool.max_output_tokens;
    meta.proxy_config = pool.http_proxy.clone();
    meta.local_proxy_request_overrides = pool.request_overrides.clone();
    meta.test_config = pool.test_config.clone();
    meta.usage_script = match &pool.quota {
        QuotaSource::Script { script } => Some(script.as_ref().clone()),
        _ => None,
    };
    if let Some(endpoint) = &endpoint {
        // Only a dialect that was chosen is written; an inferred one follows
        // the URL.
        meta.dialect = endpoint.dialect_chosen.then_some(endpoint.dialect);
        meta.is_full_url = endpoint.full_url.then_some(true);
        meta.endpoint_auto_select = endpoint.auto_select.then_some(true);
        meta.custom_endpoints
            .retain(|_, custom| endpoint.alternates.contains(&custom.url));
        for url in &endpoint.alternates {
            if !meta
                .custom_endpoints
                .values()
                .any(|custom| &custom.url == url)
            {
                meta.custom_endpoints.insert(
                    url.clone(),
                    crate::settings::CustomEndpoint {
                        url: url.clone(),
                        added_at: pool.created_at.unwrap_or_default(),
                        last_used: None,
                    },
                );
            }
        }
    }
    // The credential is shared: a subscription set or cleared in one app is
    // set or cleared in every app's copy.
    // An account binding without a subscription type belongs to the app's
    // copy (e.g. a card that borrows a managed login), so it stays.
    if pool.credential.oauth_kind().is_none() {
        meta.provider_type = None;
        meta.github_account_id = None;
    }
    if let Credential::OAuth { kind, account_id } = &pool.credential {
        meta.provider_type = Some(kind.legacy_provider_type().to_string());
        match kind {
            OAuthKind::GithubCopilot => meta.github_account_id = account_id.clone(),
            _ => {
                if let Some(binding) = meta.auth_binding.as_mut() {
                    binding.account_id = account_id.clone();
                } else if account_id.is_some() {
                    meta.auth_binding = Some(AuthBinding {
                        source: crate::provider::AuthBindingSource::ManagedAccount,
                        auth_provider: Some(kind.legacy_provider_type().to_string()),
                        account_id: account_id.clone(),
                    });
                }
            }
        }
    }
    // An API-key provider's form shows every endpoint, not only this app's.
    meta.pool_endpoints = (matches!(pool.credential, Credential::ApiKey { .. })
        && !pool.endpoints.is_empty())
    .then(|| pool.endpoints.clone());
    if serde_json::to_value(&*meta).is_ok_and(|value| value == serde_json::json!({})) {
        provider.meta = None;
    }
    let base = fingerprints(&split(app, &provider, Some(pool)).0);
    provider
        .meta
        .get_or_insert_with(ProviderMeta::default)
        .pool_base = Some(base);
    provider
}

const ABSENT: &str = "-";

fn fingerprint(value: Option<&Value>) -> String {
    use sha2::{Digest, Sha256};
    match value {
        None => ABSENT.to_string(),
        Some(value) => {
            format!("{:x}", Sha256::digest(value.to_string().as_bytes()))[..16].to_string()
        }
    }
}

const ENDPOINT_FIELD: &str = "endpoint:";
const ENDPOINT_ORDER: &str = "endpointOrder";

/// The pool provider's fields, one per endpoint format so that apps reaching
/// different formats change their own endpoint only.
fn fields(pool: &domain::Provider) -> serde_json::Map<String, Value> {
    let mut value = serde_json::to_value(pool).unwrap_or(Value::Null);
    let mut fields = value
        .as_object_mut()
        .map(std::mem::take)
        .unwrap_or_default();
    fields.remove("id");
    if let Some(Value::Array(endpoints)) = fields.remove("endpoints") {
        let mut order = Vec::new();
        for endpoint in endpoints {
            let format = endpoint
                .get("format")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_string();
            order.push(Value::String(format.clone()));
            fields.insert(format!("{ENDPOINT_FIELD}{format}"), endpoint);
        }
        fields.insert(ENDPOINT_ORDER.into(), Value::Array(order));
    }
    fields
}

/// `fields` back into a provider's JSON.
fn unfields(mut fields: serde_json::Map<String, Value>) -> Value {
    let order = match fields.remove(ENDPOINT_ORDER) {
        Some(Value::Array(order)) => order,
        _ => Vec::new(),
    };
    let mut endpoints = Vec::new();
    for format in order.iter().filter_map(Value::as_str) {
        if let Some(endpoint) = fields.remove(&format!("{ENDPOINT_FIELD}{format}")) {
            endpoints.push(endpoint);
        }
    }
    let rest: Vec<String> = fields
        .keys()
        .filter(|key| key.starts_with(ENDPOINT_FIELD))
        .cloned()
        .collect();
    for key in rest {
        if let Some(endpoint) = fields.remove(&key) {
            endpoints.push(endpoint);
        }
    }
    fields.insert("endpoints".into(), Value::Array(endpoints));
    Value::Object(fields)
}

fn fingerprints(pool: &domain::Provider) -> std::collections::BTreeMap<String, String> {
    fields(pool)
        .iter()
        .map(|(key, value)| (key.clone(), fingerprint(Some(value))))
        .collect()
}

/// The pool provider after saving an app's copy: a field the copy left as it
/// was projected keeps the pool's current value, which another app may have
/// changed since; a field the copy changed takes the copy's value.
pub fn merge(
    app: &AppType,
    provider: &AppProvider,
    existing: Option<&domain::Provider>,
) -> domain::Provider {
    let (updated, _) = split(app, provider, existing);
    let (Some(existing), Some(base)) = (
        existing,
        provider
            .meta
            .as_ref()
            .and_then(|meta| meta.pool_base.as_ref()),
    ) else {
        return updated;
    };
    let new = fields(&updated);
    let old = fields(existing);
    let mut merged = new.clone();
    for key in new.keys().chain(old.keys()).chain(base.keys()) {
        let unchanged =
            base.get(key).map_or(ABSENT, String::as_str) == fingerprint(new.get(key)).as_str();
        if unchanged {
            match old.get(key) {
                Some(value) => merged.insert(key.clone(), value.clone()),
                None => merged.remove(key),
            };
        }
    }
    merged.insert("id".into(), Value::String(updated.id.clone()));
    serde_json::from_value(unfields(merged)).unwrap_or(updated)
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod routing_tests;
