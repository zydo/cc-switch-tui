//! Native Grok OIDC credentials shared with the xAI OAuth client.
//! Only refresh the session we actually consumed; never replace a new login.
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::live::engine;
use crate::live::patch::json;
use crate::proxy::providers::xai_oauth_auth::{XaiOAuthError, XAI_CLIENT_ID};

pub(crate) fn auth_path() -> PathBuf {
    crate::grok_config::get_grok_config_dir().join("auth.json")
}

fn scope() -> String {
    format!("https://auth.x.ai::{XAI_CLIENT_ID}")
}

#[derive(Clone)]
pub(crate) struct LiveLogin {
    pub account_id: String,
    pub email: Option<String>,
    pub refresh_token: String,
    entry: Value,
}

fn invalid() -> XaiOAuthError {
    XaiOAuthError::ParseError(
        crate::t!(
            "Invalid Grok OIDC credentials; run `grok login` or `cc-switch-tui auth xai login`",
            "Grok OIDC 凭据无效；请运行 `grok login` 或 `cc-switch-tui auth xai login`"
        )
        .into(),
    )
}

pub(crate) fn read_login(path: &Path) -> Result<Option<LiveLogin>, XaiOAuthError> {
    let Some(bytes) = engine::read_current(path).map_err(|_| invalid())? else {
        return Ok(None);
    };
    let root: Value = serde_json::from_slice(&bytes).map_err(|_| invalid())?;
    let root = root.as_object().ok_or_else(invalid)?;
    let Some(entry) = root.get(&scope()) else {
        return Ok(None);
    };
    let text = |key| {
        entry
            .get(key)
            .and_then(Value::as_str)
            .filter(|s| !s.trim().is_empty())
    };
    Ok(Some(LiveLogin {
        account_id: text("user_id").ok_or_else(invalid)?.to_owned(),
        email: text("email").map(str::to_owned),
        refresh_token: text("refresh_token").ok_or_else(invalid)?.to_owned(),
        entry: entry.clone(),
    }))
}

/// Optimistic publication follows the live engine's final byte comparison.
/// A native login/refresh during the network request wins. Unrelated entries
/// are preserved, and staged secrets use mode 0600. As with the live engine,
/// external writers do not participate in our locks; rename has a narrow race.
pub(crate) fn sync_refresh(
    path: &Path,
    expected: &LiveLogin,
    access_token: &str,
    refresh_token: &str,
    expires_at_ms: i64,
) -> Result<bool, XaiOAuthError> {
    let Some(pre) = engine::read_current(path).map_err(|_| invalid())? else {
        return Ok(false);
    };
    let (mut root, style) = json::parse(path, Some(&pre)).map_err(|_| invalid())?;
    if root.get(scope()) != Some(&expected.entry) {
        return Ok(false);
    }
    let entry = root
        .get_mut(scope())
        .and_then(Value::as_object_mut)
        .ok_or_else(invalid)?;
    entry.insert("key".into(), Value::String(access_token.into()));
    entry.insert("refresh_token".into(), Value::String(refresh_token.into()));
    let expiry = chrono::DateTime::from_timestamp_millis(expires_at_ms).ok_or_else(invalid)?;
    entry.insert(
        "expires_at".into(),
        Value::String(expiry.to_rfc3339_opts(chrono::SecondsFormat::Micros, true)),
    );
    let bytes = json::serialize(path, &root, &style).map_err(|_| invalid())?;
    let staged = crate::config::stage_write(path, &bytes, Some(0o600), true).map_err(|_| {
        XaiOAuthError::IoError(
            crate::t!(
                "Could not stage refreshed Grok credentials",
                "无法暂存刷新后的 Grok 凭据"
            )
            .into(),
        )
    })?;
    if engine::read_current(path)
        .map_err(|_| invalid())?
        .as_deref()
        != Some(pre.as_slice())
    {
        let _ = std::fs::remove_file(staged.tmp_path());
        return Ok(false);
    }
    staged.commit().map_err(|_| {
        XaiOAuthError::IoError(
            crate::t!(
                "Could not save refreshed Grok credentials",
                "无法保存刷新后的 Grok 凭据"
            )
            .into(),
        )
    })?;
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn native_auth_language_error_follows_selected_language() {
        use crate::i18n::{use_test_language, Language};
        for (language, expected) in [
            (Language::English, "Parse error: Invalid Grok OIDC credentials; run `grok login` or `cc-switch-tui auth xai login`"),
            (Language::Chinese, "解析错误: Grok OIDC 凭据无效；请运行 `grok login` 或 `cc-switch-tui auth xai login`"),
        ] {
            let _language = use_test_language(language);
            assert_eq!(invalid().to_string(), expected);
        }
    }

    #[test]
    fn native_refresh_preserves_other_fields_and_rejects_new_login() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("auth.json");
        let original = json!({scope(): {"user_id":"a", "refresh_token":"r0", "key":"a0", "avatar":"keep"}, "other":{"key":"untouched"}});
        std::fs::write(&path, original.to_string()).unwrap();
        let live = read_login(&path).unwrap().unwrap();
        assert!(sync_refresh(&path, &live, "a1", "r1", 1_800_000_000_000).unwrap());
        let updated: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        assert_eq!(updated["other"], original["other"]);
        assert_eq!(updated[scope()]["avatar"], "keep");
        assert_eq!(updated[scope()]["refresh_token"], "r1");
        assert!(!sync_refresh(&path, &live, "stale", "stale", 1_800_000_000_000).unwrap());
        assert_eq!(
            serde_json::from_slice::<Value>(&std::fs::read(&path).unwrap()).unwrap(),
            updated
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,
                0o600
            );
        }
    }

    #[test]
    fn malformed_native_credentials_fail_closed() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("auth.json");
        assert!(read_login(&path).unwrap().is_none());
        for text in [
            "",
            "[]",
            "{secret",
            "{\"https://auth.x.ai::b1a00492-073a-47ea-816f-4c329264a828\":{}}",
        ] {
            std::fs::write(&path, text).unwrap();
            assert!(read_login(&path).is_err());
        }
    }
}
