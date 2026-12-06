//! Codex OAuth model list service.
//!
//! ChatGPT Codex exposes models through `chatgpt.com/backend-api/codex/models`,
//! which is not an OpenAI-compatible `/v1/models` endpoint.

use crate::provider_preset_models::CodexCatalogModel;
use crate::proxy::providers::codex_oauth_auth::{
    CODEX_OAUTH_CLIENT_VERSION, CODEX_OAUTH_ORIGINATOR,
};
#[cfg(test)]
use crate::services::model_fetch::FetchedModel;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::time::Duration;

const CODEX_OAUTH_MODELS_URL: &str = "https://chatgpt.com/backend-api/codex/models";
const CODEX_OAUTH_FETCH_TIMEOUT_SECS: u64 = 15;
const ERROR_BODY_MAX_CHARS: usize = 512;
/// Per-account catalog fetched from the account endpoint. The Codex CLI cache
/// is machine-wide and belongs to whoever last ran `codex login`; a managed
/// account may differ or have no CLI cache at all.
const CATALOG_CACHE_FILE: &str = "codex_oauth_models_cache.json";

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
struct CatalogCacheFile {
    #[serde(default)]
    accounts: std::collections::BTreeMap<String, Vec<CodexCatalogModel>>,
}

#[derive(Clone)]
struct CachedCatalogFile {
    path: std::path::PathBuf,
    modified: Option<std::time::SystemTime>,
    len: u64,
    file: CatalogCacheFile,
}

static CATALOG_FILE_CACHE: std::sync::OnceLock<std::sync::Mutex<Option<CachedCatalogFile>>> =
    std::sync::OnceLock::new();

fn catalog_cache_path() -> std::path::PathBuf {
    crate::config::get_app_config_dir().join(CATALOG_CACHE_FILE)
}

fn catalog_lock_path() -> std::path::PathBuf {
    crate::config::get_app_config_dir().join("codex_oauth_models_cache.lock")
}

/// Serialize the read-modify-write across processes (daemon, TUI, CLI). The
/// in-process mutex only protects the parsed snapshot, so without this lock two
/// fetches can each write their account and drop the other.
fn lock_catalog_cache() -> Option<std::fs::File> {
    let path = catalog_lock_path();
    if let Some(parent) = path.parent() {
        if let Err(error) = crate::config::create_managed_config_dir_all(parent) {
            log::warn!("create Codex catalog lock directory failed: {error}");
            return None;
        }
    }
    let file = match std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(&path)
    {
        Ok(file) => file,
        Err(error) => {
            log::warn!("open Codex catalog lock failed: {error}");
            return None;
        }
    };
    if let Err(error) = file.lock() {
        log::warn!("lock Codex catalog cache failed: {error}");
        return None;
    }
    Some(file)
}

fn read_catalog_cache_from_disk(path: &std::path::Path) -> CatalogCacheFile {
    std::fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str::<CatalogCacheFile>(&text).ok())
        .unwrap_or_default()
}

fn read_catalog_cache() -> CatalogCacheFile {
    let path = catalog_cache_path();
    let metadata = std::fs::metadata(&path).ok();
    let modified = metadata.as_ref().and_then(|meta| meta.modified().ok());
    let len = metadata.as_ref().map(|meta| meta.len()).unwrap_or(0);
    let mut guard = CATALOG_FILE_CACHE
        .get_or_init(|| std::sync::Mutex::new(None))
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    if let Some(cached) = guard.as_ref() {
        if cached.path == path && cached.modified == modified && cached.len == len {
            return cached.file.clone();
        }
    }
    let file = read_catalog_cache_from_disk(&path);
    *guard = Some(CachedCatalogFile {
        path,
        modified,
        len,
        file: file.clone(),
    });
    file
}

pub(crate) fn store_catalog(account_id: &str, models: &[CodexCatalogModel]) {
    if models.is_empty() {
        return;
    }
    let _lock = lock_catalog_cache();
    let path = catalog_cache_path();
    let mut file = read_catalog_cache_from_disk(&path);
    file.accounts
        .insert(account_id.to_string(), models.to_vec());
    let Ok(text) = serde_json::to_string_pretty(&file) else {
        return;
    };
    if let Err(error) = crate::config::write_text_file(&path, &text) {
        log::warn!("failed to store Codex model catalog for {account_id}: {error}");
        return;
    }
    // The metadata key can miss a rewrite within the filesystem timestamp
    // granularity; drop this process's snapshot so the next read sees it.
    if let Some(cache) = CATALOG_FILE_CACHE.get() {
        let mut guard = cache.lock().unwrap_or_else(|error| error.into_inner());
        *guard = None;
    }
}

/// Drop a removed account's cached catalog so an unbound route cannot keep
/// publishing models of an account that no longer exists.
pub(crate) fn forget_catalog(account_id: &str) {
    let _lock = lock_catalog_cache();
    let path = catalog_cache_path();
    let mut file = read_catalog_cache_from_disk(&path);
    if file.accounts.remove(account_id).is_none() {
        return;
    }
    let Ok(text) = serde_json::to_string_pretty(&file) else {
        return;
    };
    if let Err(error) = crate::config::write_text_file(&path, &text) {
        log::warn!("failed to remove Codex model catalog for {account_id}: {error}");
        return;
    }
    if let Some(cache) = CATALOG_FILE_CACHE.get() {
        let mut guard = cache.lock().unwrap_or_else(|error| error.into_inner());
        *guard = None;
    }
}

/// The account's catalog fetched from the endpoint, if it was stored before.
/// Callers resolve the effective account first; an unbound route uses the
/// managed default, so another account's peers are never returned here.
pub(crate) fn cached_catalog(account_id: &str) -> Vec<CodexCatalogModel> {
    read_catalog_cache()
        .accounts
        .get(account_id)
        .cloned()
        .unwrap_or_default()
}

pub async fn fetch_catalog_with_token(
    token: &str,
    workspace: &str,
) -> Result<Vec<CodexCatalogModel>, String> {
    let client = crate::proxy::http_client::get();
    let response = build_models_request(&client, token, workspace)
        .send()
        .await
        .map_err(|e| format!("Request failed: {e}"))?;

    let status = response.status();
    if !status.is_success() {
        let body = truncate_body(response.text().await.unwrap_or_default());
        return Err(format!("HTTP {status}: {body}"));
    }

    let value: Value = response
        .json()
        .await
        .map_err(|e| format!("Failed to parse response: {e}"))?;
    Ok(parse_catalog(&value))
}

fn parse_catalog(value: &Value) -> Vec<CodexCatalogModel> {
    let entries = value
        .get("data")
        .and_then(Value::as_array)
        .or_else(|| value.get("models").and_then(Value::as_array))
        .or_else(|| value.get("items").and_then(Value::as_array))
        .or_else(|| value.as_array());
    let mut catalog = Vec::new();
    let mut push = |entry: &Value, fallback_id: Option<&str>| {
        // Some relays list bare model ids instead of objects.
        if let Some(id) = entry.as_str().map(str::trim).filter(|id| !id.is_empty()) {
            if id != "codex-auto-review" {
                catalog.push(CodexCatalogModel {
                    id: id.to_string(),
                    display_name: id.to_string(),
                    context_window: 272_000,
                });
            }
            return;
        }
        let Some(object) = entry.as_object() else {
            return;
        };
        if object.get("visibility").and_then(Value::as_str) == Some("hide")
            || object.get("supported_in_api").and_then(Value::as_bool) == Some(false)
        {
            return;
        }
        let Some(id) = string_field(object, &["slug", "id", "model", "name"])
            .or_else(|| fallback_id.map(str::to_string))
        else {
            return;
        };
        if id == "codex-auto-review" {
            return;
        }
        let display_name = string_field(object, &["display_name", "displayName", "name"])
            .unwrap_or_else(|| id.clone());
        let context_window = object
            .get("context_window")
            .or_else(|| object.get("contextWindow"))
            .and_then(Value::as_i64)
            .filter(|value| *value > 0)
            .unwrap_or(272_000);
        catalog.push(CodexCatalogModel {
            id,
            display_name,
            context_window,
        });
    };
    if let Some(entries) = entries {
        for entry in entries {
            push(entry, None);
        }
    }
    if let Some(map) = value.get("models").and_then(Value::as_object) {
        for (key, entry) in map {
            push(entry, Some(key));
        }
    }
    catalog.sort_by(|a, b| a.id.cmp(&b.id));
    catalog.dedup_by(|a, b| a.id == b.id);
    catalog
}

fn build_models_request(
    client: &reqwest::Client,
    token: &str,
    account_id: &str,
) -> reqwest::RequestBuilder {
    client
        .get(CODEX_OAUTH_MODELS_URL)
        .query(&[("client_version", CODEX_OAUTH_CLIENT_VERSION)])
        .header("Authorization", format!("Bearer {token}"))
        .header("originator", CODEX_OAUTH_ORIGINATOR)
        .header("version", CODEX_OAUTH_CLIENT_VERSION)
        .header("chatgpt-account-id", account_id)
        .timeout(Duration::from_secs(CODEX_OAUTH_FETCH_TIMEOUT_SECS))
}

#[cfg(test)]
fn parse_models(value: Value) -> Vec<FetchedModel> {
    let entries = value
        .get("data")
        .and_then(Value::as_array)
        .or_else(|| value.get("models").and_then(Value::as_array))
        .or_else(|| value.get("items").and_then(Value::as_array))
        .or_else(|| value.as_array());

    let mut models = Vec::new();

    if let Some(entries) = entries {
        for entry in entries {
            push_model_entry(&mut models, entry, None);
        }
    }

    if let Some(model_map) = value.get("models").and_then(Value::as_object) {
        for (key, entry) in model_map {
            push_model_entry(&mut models, entry, Some(key));
        }
    }

    models.sort_by(|a, b| a.id.cmp(&b.id));
    models.dedup_by(|a, b| a.id == b.id);
    models
}

#[cfg(test)]
fn push_model_entry(models: &mut Vec<FetchedModel>, entry: &Value, fallback_id: Option<&str>) {
    if let Some(id) = entry.as_str().map(str::trim).filter(|id| !id.is_empty()) {
        models.push(FetchedModel {
            id: id.to_string(),
            owned_by: Some("Codex".to_string()),
        });
        return;
    }

    let Some(obj) = entry.as_object() else {
        if let Some(id) = fallback_id.map(str::trim).filter(|id| !id.is_empty()) {
            models.push(FetchedModel {
                id: id.to_string(),
                owned_by: Some("Codex".to_string()),
            });
        }
        return;
    };

    let Some(id) = string_field(obj, &["slug", "id", "model", "name"]).or_else(|| {
        fallback_id
            .map(str::trim)
            .filter(|id| !id.is_empty())
            .map(str::to_string)
    }) else {
        return;
    };
    let owned_by = string_field(
        obj,
        &[
            "owned_by", "ownedBy", "provider", "vendor", "category", "owner",
        ],
    )
    .or_else(|| Some("Codex".to_string()));

    models.push(FetchedModel { id, owned_by });
}

fn string_field(obj: &serde_json::Map<String, Value>, keys: &[&str]) -> Option<String> {
    keys.iter()
        .filter_map(|key| obj.get(*key))
        .filter_map(Value::as_str)
        .map(str::trim)
        .find(|value| !value.is_empty())
        .map(str::to_string)
}

fn truncate_body(body: String) -> String {
    if body.chars().count() <= ERROR_BODY_MAX_CHARS {
        body
    } else {
        let mut s: String = body.chars().take(ERROR_BODY_MAX_CHARS).collect();
        s.push_str("...");
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn codex_oauth_model_discovery_uses_gpt6_compatible_identity() {
        let request = build_models_request(&reqwest::Client::new(), "test-token", "test-account")
            .build()
            .unwrap();
        assert_eq!(request.headers()["authorization"], "Bearer test-token");
        assert_eq!(request.headers()["chatgpt-account-id"], "test-account");
        assert_eq!(request.headers()["originator"], "codex_cli_rs");
        let version = request
            .url()
            .query_pairs()
            .find(|(key, _)| key == "client_version")
            .unwrap()
            .1
            .into_owned();
        let parts: Vec<u32> = version
            .split('.')
            .map(|part| part.parse().unwrap())
            .collect();
        // Official rust-v0.153.4 catalog: gpt-6-astra requires 0.153.0.
        assert!(parts.as_slice() >= [0, 153, 0].as_slice());
        assert_eq!(request.headers()["version"], version);
        let models = parse_models(json!({"models": [{
            "slug": "gpt-6-astra", "minimal_client_version": "0.153.0"
        }]}));
        assert_eq!(models[0].id, "gpt-6-astra");
    }

    #[test]
    fn parse_codex_oauth_models_accepts_openai_style_data() {
        let models = parse_models(json!({
            "data": [
                { "id": "gpt-5.4", "owned_by": "openai" },
                { "id": "gpt-5.4-mini", "ownedBy": "openai" }
            ]
        }));

        assert_eq!(models.len(), 2);
        assert_eq!(models[0].id, "gpt-5.4");
        assert_eq!(models[0].owned_by.as_deref(), Some("openai"));
        assert_eq!(models[1].id, "gpt-5.4-mini");
        assert_eq!(models[1].owned_by.as_deref(), Some("openai"));
    }

    #[test]
    fn parse_codex_oauth_models_accepts_model_list_shape() {
        let models = parse_models(json!({
            "models": [
                { "slug": "gpt-5.3-codex", "display_name": "GPT-5.3 Codex" },
                "gpt-5.5"
            ]
        }));

        assert_eq!(
            models.into_iter().map(|model| model.id).collect::<Vec<_>>(),
            vec!["gpt-5.3-codex".to_string(), "gpt-5.5".to_string()]
        );
    }

    #[test]
    fn parse_codex_oauth_models_deduplicates_ids() {
        let models = parse_models(json!({
            "data": [
                { "id": "gpt-5.4" },
                { "model": "gpt-5.4" }
            ]
        }));

        assert_eq!(models.len(), 1);
        assert_eq!(models[0].id, "gpt-5.4");
    }

    #[test]
    fn parse_codex_oauth_models_accepts_model_map_shape() {
        let models = parse_models(json!({
            "models": {
                "gpt-5.4": { "display_name": "GPT-5.4" },
                "gpt-5.5": { "slug": "gpt-5.5" }
            }
        }));

        assert_eq!(
            models.into_iter().map(|model| model.id).collect::<Vec<_>>(),
            vec!["gpt-5.4".to_string(), "gpt-5.5".to_string()]
        );
    }

    #[test]
    fn stored_catalog_is_visible_to_the_next_read() {
        let home = tempfile::tempdir().unwrap();
        let _env = crate::test_support::TestEnvGuard::isolated(home.path());
        let model = |id: &str, name: &str| CodexCatalogModel {
            id: id.into(),
            display_name: name.into(),
            context_window: 1_000,
        };
        store_catalog("acc-a", &[model("gpt-6.2-sol", "GPT-6.2 Sol")]);
        assert_eq!(cached_catalog("acc-a")[0].id, "gpt-6.2-sol");

        // Equal-length values leave the file size unchanged; the writer drops
        // this process's snapshot so the next read sees the new catalog.
        store_catalog("acc-a", &[model("gpt-6.2-sun", "GPT-6.2 Sun")]);
        assert_eq!(cached_catalog("acc-a")[0].id, "gpt-6.2-sun");
        assert!(cached_catalog("acc-b").is_empty());
    }

    #[test]
    fn legacy_cache_with_a_default_marker_still_loads() {
        let home = tempfile::tempdir().unwrap();
        let _env = crate::test_support::TestEnvGuard::isolated(home.path());
        let dir = home.path().join(".cc-switch-tui");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(
            dir.join(CATALOG_CACHE_FILE),
            r#"{"accounts":{"acc-a":[{"id":"gpt-6.2-sol","display_name":"GPT-6.2 Sol","context_window":1000}]},"default_account":"acc-a"}"#,
        )
        .unwrap();

        assert_eq!(cached_catalog("acc-a")[0].id, "gpt-6.2-sol");
        assert!(cached_catalog("acc-b").is_empty());
    }

    #[test]
    fn parse_catalog_keeps_peer_metadata_and_drops_hidden_entries() {
        let catalog = parse_catalog(&json!({
            "models": [
                {
                    "slug": "gpt-6.2-sol",
                    "display_name": "GPT-6.2 Sol",
                    "context_window": 1000000,
                    "visibility": "list"
                },
                {"slug": "gpt-reserve", "visibility": "hide"},
                {"slug": "api-off", "supported_in_api": false},
                {"slug": "codex-auto-review"}
            ]
        }));

        assert_eq!(catalog.len(), 1);
        assert_eq!(catalog[0].id, "gpt-6.2-sol");
        assert_eq!(catalog[0].display_name, "GPT-6.2 Sol");
        assert_eq!(catalog[0].context_window, 1_000_000);
    }

    #[test]
    fn parse_catalog_accepts_bare_string_ids() {
        let catalog = parse_catalog(&json!({
            "data": ["gpt-6.2-sol", {"slug": "gpt-6.1-terra"}]
        }));
        assert_eq!(
            catalog
                .iter()
                .map(|model| model.id.as_str())
                .collect::<Vec<_>>(),
            ["gpt-6.1-terra", "gpt-6.2-sol"]
        );
        assert_eq!(catalog[1].display_name, "gpt-6.2-sol");
    }
}
