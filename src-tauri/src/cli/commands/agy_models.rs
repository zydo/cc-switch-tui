//! Model discovery for native Antigravity subscriptions and enterprise gateways.
use crate::{agy_config, error::AppError, provider::Provider};
use serde_json::Value;
use std::{collections::BTreeMap, path::Path, process::Stdio, time::Duration};
use tokio::io::AsyncReadExt;

const TIMEOUT: Duration = Duration::from_secs(20);
const MAX_OUTPUT: u64 = 1024 * 1024;

/// Carries a form snapshot without exposing credentials in debug diagnostics.
#[derive(Clone)]
pub(crate) struct ModelRequest(pub(crate) Provider);

impl std::fmt::Debug for ModelRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("AntigravityModelRequest(<redacted>)")
    }
}

pub(crate) async fn fetch(provider: &Provider) -> Result<Vec<String>, AppError> {
    if provider.is_codex_oauth() {
        let account = provider.codex_oauth_account_id();
        let catalog = crate::provider_preset_models::codex_account_catalog_for(account.as_deref());
        if !catalog.is_empty() {
            return Ok(catalog.into_iter().map(|model| model.id).collect());
        }
        // The picker shows the same account catalog the route publishes; fetch
        // it when the resolved account has no cached list yet.
        if let Ok(models) = crate::services::CodexOAuthService::get_models(account.as_deref()).await
        {
            if !models.is_empty() {
                return Ok(models.into_iter().map(|model| model.id).collect());
            }
        }
        let template = provider
            .settings_config
            .pointer("/gateway/defaultModel")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|id| !id.is_empty())
            .map(str::to_string);
        return Ok(template.into_iter().collect());
    }
    if provider.is_xai_oauth() {
        let manager = crate::proxy::providers::xai_oauth_auth::XaiOAuthManager::shared();
        let account = provider
            .meta
            .as_ref()
            .and_then(|meta| meta.managed_account_id_for("xai_oauth"));
        let token = match account {
            Some(id) => manager.get_valid_token_for_account(&id).await,
            None => manager.get_valid_token().await,
        }
        .map_err(|error| AppError::Message(error.to_string()))?;
        let mut discovery = provider.clone();
        discovery.settings_config =
            crate::provider_preset_models::cross_subscription_settings(&crate::AppType::Agy, false);
        discovery.settings_config["env"]["GEMINI_API_KEY"] = Value::String(token);
        let projection = agy_config::projection(&discovery)?;
        return gateway_models(&projection, &discovery).await;
    }
    let projection = agy_config::projection(provider)?;
    if projection.is_login() {
        let _native_guard = agy_config::lock_native_transition()?;
        // `agy models` follows the active live gateway even for a different
        // provider card. Never present those IDs as native subscription models.
        if agy_config::read_raw_config()?
            .pointer("/gateway/enabled")
            .and_then(Value::as_bool)
            == Some(true)
        {
            return Err(AppError::Message(
                crate::t!(
                "Switch to an Antigravity native profile before discovering subscription models.",
                "请先切换到 Antigravity 原生配置，再获取订阅模型。"
            )
                .into(),
            ));
        }
        if agy_config::settings_path().exists() {
            agy_config::read_live_settings()?;
        }
        let bin = agy_config::real_agy_bin().ok_or_else(|| {
            AppError::Message(
                crate::t!(
                    "Antigravity CLI is unavailable; check its installation and executable permissions",
                    "Antigravity CLI 不可用，请检查安装位置和执行权限"
                )
                .into(),
            )
        })?;
        return native_models(&bin, TIMEOUT).await;
    }
    gateway_models(&projection, provider).await
}

async fn native_models(bin: &Path, timeout: Duration) -> Result<Vec<String>, AppError> {
    let mut command = agy_config::background_command(bin);
    agy_config::isolate_windows_background_exe(&mut command, bin);
    agy_config::apply_neutral_current_dir(&mut command);
    command
        .arg("models")
        .env_remove("GEMINI_API_KEY")
        .env_remove("GOOGLE_GEMINI_BASE_URL")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true);
    let mut child = command.spawn().map_err(|_| native_error())?;
    let mut stdout = child
        .stdout
        .take()
        .ok_or_else(native_error)?
        .take(MAX_OUTPUT + 1);
    let mut bytes = Vec::new();
    let result = tokio::time::timeout(timeout, async {
        stdout.read_to_end(&mut bytes).await?;
        if bytes.len() as u64 > MAX_OUTPUT {
            return Err(std::io::Error::other("output limit"));
        }
        child.wait().await
    })
    .await;
    match result {
        Ok(Ok(status)) if status.success() => {
            Ok(parse_native_models(&String::from_utf8_lossy(&bytes)))
        }
        other => {
            let _ = child.kill().await;
            let _ = child.wait().await;
            if other.is_err() {
                Err(AppError::Message(
                    crate::t!(
                        "Antigravity model discovery timed out",
                        "Antigravity 模型发现超时"
                    )
                    .into(),
                ))
            } else {
                Err(native_error())
            }
        }
    }
}

fn native_error() -> AppError {
    AppError::Message(
        crate::t!(
            "Antigravity could not list models. Check the agy installation, configuration and command output.",
            "Antigravity 无法列出模型，请检查 agy 安装、配置和命令输出。"
        )
        .into(),
    )
}

fn parse_native_models(output: &str) -> Vec<String> {
    let mut names = BTreeMap::new();
    for line in output.lines() {
        let Some((id, name)) = line.trim().split_once('\t') else {
            continue;
        };
        let name = name.trim();
        if id.is_empty()
            || !id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '/' | ':'))
            || name.is_empty()
            || name.chars().any(char::is_control)
        {
            continue;
        }
        names
            .entry(id.to_owned())
            .or_insert_with(|| name.to_owned());
    }
    // Native settings persist the display name, not the CLI alias.
    names.into_values().collect()
}

async fn gateway_models(
    projection: &crate::live::project::agy::AgyProjection,
    provider: &Provider,
) -> Result<Vec<String>, AppError> {
    let gateway = &projection.top["gateway"];
    let genai = projection.wire_protocol() == Some("genai");
    let base = crate::live::project::agy::upstream_base_url(&provider.settings_config);
    let url = format!("{base}/{}", if genai { "v1beta/models" } else { "models" });
    let mut builder = reqwest::Client::builder()
        .timeout(TIMEOUT)
        .redirect(reqwest::redirect::Policy::none());
    if let Some(proxy) = crate::proxy::http_client::get_current_proxy_url() {
        builder = builder.proxy(reqwest::Proxy::all(proxy).map_err(|_| gateway_error())?);
    }
    if let Some(path) = projection
        .exclusive
        .get("caCertPath")
        .and_then(Value::as_str)
    {
        let bytes = read_custom_ca(Path::new(path)).await?;
        let certificates =
            reqwest::Certificate::from_pem_bundle(&bytes).map_err(|_| gateway_error())?;
        if certificates.is_empty() {
            return Err(gateway_error());
        }
        for certificate in certificates {
            builder = builder.add_root_certificate(certificate);
        }
    }
    let client = builder.build().map_err(|_| gateway_error())?;
    let mut headers = reqwest::header::HeaderMap::new();
    headers.insert(
        reqwest::header::AUTHORIZATION,
        format!("Bearer {}", gateway["apiKey"].as_str().unwrap_or_default())
            .parse()
            .map_err(|_| gateway_error())?,
    );
    if crate::proxy::providers::agy::uses_anthropic(provider) {
        headers.remove(reqwest::header::AUTHORIZATION);
        headers.insert(
            "x-api-key",
            gateway["apiKey"]
                .as_str()
                .unwrap_or_default()
                .parse()
                .map_err(|_| gateway_error())?,
        );
        headers.insert(
            "anthropic-version",
            "2023-06-01".parse().expect("static header"),
        );
    }
    if let Some(custom) = gateway.get("customHeaders").and_then(Value::as_object) {
        for (name, value) in custom {
            headers.insert(
                reqwest::header::HeaderName::from_bytes(name.as_bytes())
                    .map_err(|_| gateway_error())?,
                value
                    .as_str()
                    .ok_or_else(gateway_error)?
                    .parse()
                    .map_err(|_| gateway_error())?,
            );
        }
    }
    if let Some(ua) = provider
        .meta
        .as_ref()
        .and_then(|m| m.custom_user_agent.as_deref())
    {
        if let Ok(Some(ua)) = crate::provider::parse_custom_user_agent(Some(ua)) {
            headers.insert(reqwest::header::USER_AGENT, ua);
        }
    }
    let mut response = client
        .get(url)
        .headers(headers)
        .send()
        .await
        .map_err(|_| gateway_error())?;
    if !response.status().is_success() {
        return Err(gateway_error());
    }
    let mut bytes = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|_| gateway_error())? {
        if bytes.len() + chunk.len() > MAX_OUTPUT as usize {
            return Err(gateway_error());
        }
        bytes.extend_from_slice(&chunk);
    }
    let payload: Value = serde_json::from_slice(&bytes).map_err(|_| gateway_error())?;
    let list = payload
        .get(if genai { "models" } else { "data" })
        .and_then(Value::as_array)
        .ok_or_else(gateway_error)?;
    let mut models = std::collections::BTreeSet::new();
    for model in list {
        if let Some(id) = model
            .get(if genai { "name" } else { "id" })
            .and_then(Value::as_str)
        {
            let id = if genai {
                id.strip_prefix("models/").unwrap_or(id)
            } else {
                id
            };
            if !id.is_empty() && !id.chars().any(char::is_control) {
                models.insert(id.to_owned());
            }
        }
    }
    if models.is_empty() {
        return Err(gateway_error());
    }
    Ok(models.into_iter().collect())
}

async fn read_custom_ca(path: &Path) -> Result<Vec<u8>, AppError> {
    let invalid = || {
        AppError::InvalidInput(
            crate::t!(
                "Custom CA must be a readable regular file no larger than 1 MiB",
                "自定义 CA 必须是可读取、大小不超过 1 MiB 的普通文件"
            )
            .into(),
        )
    };
    let mut options = tokio::fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    options.custom_flags(libc::O_NONBLOCK);
    let file = options.open(path).await.map_err(|_| invalid())?;
    // Validate the opened object, not a pathname that can be replaced before open.
    let metadata = file.metadata().await.map_err(|_| invalid())?;
    if !metadata.is_file() || metadata.len() > MAX_OUTPUT {
        return Err(invalid());
    }
    let mut reader = file.take(MAX_OUTPUT + 1);
    let mut bytes = Vec::new();
    reader
        .read_to_end(&mut bytes)
        .await
        .map_err(|_| invalid())?;
    if bytes.len() as u64 > MAX_OUTPUT {
        return Err(invalid());
    }
    Ok(bytes)
}

fn gateway_error() -> AppError {
    AppError::Message(crate::t!(
        "Antigravity gateway model discovery failed. Check the endpoint, API key, headers and CA certificate.",
        "Antigravity 网关模型发现失败。请检查地址、API Key、请求头和 CA 证书。"
    ).into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn agy_model_custom_ca_rejects_non_files_and_oversized_inputs() {
        let dir = tempfile::tempdir().unwrap();
        let _env = crate::test_support::TestEnvGuard::isolated(dir.path());
        let large = dir.path().join("large.pem");
        std::fs::File::create(&large)
            .unwrap()
            .set_len(MAX_OUTPUT + 1)
            .unwrap();
        for path in [&large, dir.path()] {
            let provider = Provider::with_id(
                "ca".into(),
                "CA".into(),
                serde_json::json!({"env":{"GEMINI_API_KEY":"fixture","GOOGLE_GEMINI_BASE_URL":"https://example.test"},"gateway":{"wireProtocol":"openai","caCertPath":path}}),
                None,
            );
            let error = fetch(&provider).await.unwrap_err();
            assert!(matches!(error, AppError::InvalidInput(_)));
            assert!(error.to_string().contains("1 MiB"));
        }
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn agy_model_ca_replacement_with_fifo_cannot_block_open() {
        use std::os::unix::ffi::OsStrExt;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ca.pem");
        std::fs::write(&path, b"original regular file").unwrap();
        assert!(std::fs::metadata(&path).unwrap().is_file());
        std::fs::remove_file(&path).unwrap();
        let cpath = std::ffi::CString::new(path.as_os_str().as_bytes()).unwrap();
        // The replacement happens after a successful path check but before opening.
        assert_eq!(unsafe { libc::mkfifo(cpath.as_ptr(), 0o600) }, 0);
        struct Unblock(std::path::PathBuf);
        impl Drop for Unblock {
            fn drop(&mut self) {
                use std::os::unix::fs::OpenOptionsExt;
                let _ = std::fs::OpenOptions::new()
                    .write(true)
                    .custom_flags(libc::O_NONBLOCK)
                    .open(&self.0);
            }
        }
        let _unblock = Unblock(path.clone());
        let error = tokio::time::timeout(Duration::from_secs(1), read_custom_ca(&path))
            .await
            .expect("FIFO must not block")
            .unwrap_err();
        assert!(matches!(error, AppError::InvalidInput(_)));
    }

    #[test]
    fn agy_model_parser_uses_native_display_names() {
        assert_eq!(parse_native_models("banner\nz-alias\tGemini Pro (High)\na-alias\tFlash\na-alias\tIgnored\nbad id\tNo\nbad\tName\tcontrol\n"), vec!["Flash", "Gemini Pro (High)"]);
    }

    #[tokio::test]
    async fn agy_native_discovery_rejects_active_gateway_without_mutating_config() {
        let dir = tempfile::tempdir().unwrap();
        let _env = crate::test_support::TestEnvGuard::isolated(dir.path());
        let path = agy_config::gateway_config_path();
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let original =
            br#"{"gateway":{"enabled":true,"url":"http://127.0.0.1:9","apiKey":"fixture"}}"#;
        std::fs::write(&path, original).unwrap();
        let mut provider = Provider::with_id(
            "native".into(),
            "Native".into(),
            serde_json::json!({"env":{}}),
            None,
        );
        provider.category = Some("official".into());
        assert!(fetch(&provider).await.is_err());
        assert_eq!(std::fs::read(&path).unwrap(), original);
    }

    #[tokio::test]
    async fn agy_gateway_models_use_projected_protocol_headers_and_prefix() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        for (protocol, suffix, body, expected) in [
            (
                "genai",
                "v1beta",
                r#"{"models":[{"name":"models/gemini-test"}]}"#,
                "gemini-test",
            ),
            (
                "openai",
                "v1",
                r#"{"data":[{"id":"chat-test"}]}"#,
                "chat-test",
            ),
        ] {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let address = listener.local_addr().unwrap();
            let server = tokio::spawn(async move {
                let (mut socket, _) = listener.accept().await.unwrap();
                let mut bytes = vec![0; 8192];
                let count = socket.read(&mut bytes).await.unwrap();
                let request = String::from_utf8_lossy(&bytes[..count]).to_ascii_lowercase();
                assert!(request.starts_with(&format!("get /prefix/{suffix}/models ")));
                assert!(request.contains("authorization: bearer fixture-key"));
                assert!(request.contains("x-fixture: custom"));
                assert_eq!(
                    request.contains("x-goog-api-key: fixture-key"),
                    protocol == "genai"
                );
                let response = format!("HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}", body.len(), body);
                socket.write_all(response.as_bytes()).await.unwrap();
            });
            let provider = Provider::with_id(
                "fixture".into(),
                "Fixture".into(),
                serde_json::json!({
                    "env": {"GEMINI_API_KEY": "fixture-key", "GOOGLE_GEMINI_BASE_URL": format!("http://{address}/prefix/{suffix}")},
                    "gateway": {"wireProtocol": protocol, "customHeaders": {"X-Fixture": "custom"}}
                }),
                None,
            );
            assert_eq!(fetch(&provider).await.unwrap(), vec![expected]);
            server.await.unwrap();
        }
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn agy_models_fixture_observes_safe_process_contract_and_timeout() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let bin = dir.path().join("agy-fixture");
        std::fs::write(&bin, "#!/bin/sh\n[ \"$1\" = models ] || exit 1\n[ \"$AGY_CLI_DISABLE_AUTO_UPDATE\" = true ] || exit 2\n[ -z \"$GEMINI_API_KEY$GOOGLE_GEMINI_BASE_URL\" ] || exit 3\nprintf 'alias\\tNative Display Name\\n'\n").unwrap();
        std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o700)).unwrap();
        assert_eq!(
            native_models(&bin, TIMEOUT).await.unwrap(),
            vec!["Native Display Name"]
        );
        std::fs::write(&bin, "#!/bin/sh\nexec sleep 30\n").unwrap();
        let start = std::time::Instant::now();
        assert!(native_models(&bin, Duration::from_millis(50))
            .await
            .is_err());
        assert!(start.elapsed() < Duration::from_secs(3));
    }
}

#[cfg(test)]
mod message_audit_regressions {
    #[test]
    fn message_audit_model_discovery_does_not_invent_an_authentication_failure() {
        let _lang = crate::i18n::use_test_language(crate::i18n::Language::English);
        let message = super::native_error().to_string();
        assert!(!message.contains("Sign in with agy"), "{message}");
        assert!(message.contains("configuration"), "{message}");
    }
}
