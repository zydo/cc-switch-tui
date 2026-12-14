//! Which account a sign-in card uses, for display.
//!
//! A sign-in card ("Codex Sign On", "Grok Sign On"…) shows its account the way
//! an API-key card shows its address. Subscription cards name an account
//! stored here; an app's own sign-in card ("Official") uses whatever the app
//! itself is signed in with.

use serde_json::Value;

use crate::app_config::AppType;
use crate::provider::Provider;

/// How long a looked-up account is shown without looking again: the lists
/// ask for every row on each redraw, and some lookups read the keychain or a
/// large config file.
const FRESH_FOR: std::time::Duration = std::time::Duration::from_secs(5);

type Cache = std::collections::HashMap<String, (std::time::Instant, Option<String>)>;

/// The account (email, or a name when there is none) that `provider` signs
/// in with in `app`, or `None` when it is not a sign-in card or the account
/// is unknown.
pub fn card_account_label(app: &AppType, provider: &Provider) -> Option<String> {
    if cfg!(test) {
        return look_up(app, provider);
    }
    static CACHE: std::sync::Mutex<Option<Cache>> = std::sync::Mutex::new(None);
    let key = format!(
        "{}\u{0}{}\u{0}{}",
        app.as_str(),
        provider.id,
        serde_json::to_string(&provider.meta).unwrap_or_default()
    );
    if let Some((at, label)) = CACHE
        .lock()
        .ok()
        .and_then(|cache| cache.as_ref()?.get(&key).cloned())
    {
        if at.elapsed() < FRESH_FOR {
            return label;
        }
    }
    let label = look_up(app, provider);
    if let Ok(mut cache) = CACHE.lock() {
        let cache = cache.get_or_insert_with(Default::default);
        cache.retain(|_, (at, _)| at.elapsed() < FRESH_FOR);
        cache.insert(key, (std::time::Instant::now(), label.clone()));
    }
    label
}

fn look_up(app: &AppType, provider: &Provider) -> Option<String> {
    let meta = provider.meta.as_ref();
    let bound = meta
        .and_then(|meta| meta.auth_binding.as_ref())
        .and_then(|binding| binding.account_id.as_deref())
        .map(str::trim)
        .filter(|id| !id.is_empty());
    match meta.and_then(|meta| meta.provider_type.as_deref()) {
        Some(auth_provider @ ("codex_oauth" | "xai_oauth")) => {
            // A card for an account that is gone shows no account, not the
            // app's own login.
            let fallback = bound.is_none();
            return managed_login(auth_provider, bound).or_else(|| {
                if !fallback {
                    None
                } else if auth_provider == "codex_oauth" {
                    native_chatgpt_email()
                } else {
                    native_grok_email()
                }
            });
        }
        Some(_) => return None,
        None => {}
    }
    let official = provider
        .category
        .as_deref()
        .is_some_and(|category| category.eq_ignore_ascii_case("official"))
        || (matches!(app, AppType::Codex) && provider.is_codex_official());
    if !official {
        return None;
    }
    match app {
        AppType::Claude => claude_email(),
        AppType::Codex => bound
            .and_then(|id| managed_login("codex_oauth", Some(id)))
            .or_else(native_chatgpt_email),
        AppType::GrokBuild => native_grok_email(),
        AppType::Agy => managed_login("agy_oauth", bound),
        AppType::Gemini => gemini_email(),
        _ => None,
    }
}

/// The login of managed account `account` (`None`: the default account).
fn managed_login(auth_provider: &str, account: Option<&str>) -> Option<String> {
    let accounts =
        crate::blocking::run_async(crate::services::AuthService::list_accounts(auth_provider))
            .ok()?;
    accounts
        .into_iter()
        .find(|candidate| match account {
            Some(id) => candidate.id == id,
            None => candidate.is_default,
        })
        .map(|account| account.login)
        .filter(|login| !login.trim().is_empty())
}

fn native_chatgpt_email() -> Option<String> {
    let login = crate::codex_config::read_codex_own_login().ok()??;
    crate::proxy::providers::codex_oauth_auth::id_token_email(&login.id_token)
}

fn native_grok_email() -> Option<String> {
    crate::grok_auth::read_login(&crate::grok_auth::auth_path())
        .ok()??
        .email
        .filter(|email| !email.trim().is_empty())
}

fn read_json(path: &std::path::Path) -> Option<Value> {
    serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()
}

/// Claude Code keeps the signed-in account in `~/.claude.json`.
fn claude_email() -> Option<String> {
    let config = read_json(&crate::config::get_default_claude_mcp_path())?;
    let account = config.get("oauthAccount")?;
    account
        .get("emailAddress")
        .and_then(Value::as_str)
        .map(str::to_string)
        .filter(|email| !email.trim().is_empty())
}

/// Gemini CLI keeps the signed-in account in `~/.gemini/google_accounts.json`.
fn gemini_email() -> Option<String> {
    let path = crate::gemini_config::get_gemini_dir().join("google_accounts.json");
    read_json(&path)?
        .get("active")
        .and_then(Value::as_str)
        .map(str::to_string)
        .filter(|email| !email.trim().is_empty())
}
