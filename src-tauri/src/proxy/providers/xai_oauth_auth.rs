//! xAI OAuth authentication manager.
//!
//! xAI uses the OAuth 2.0 Device Authorization Grant. Endpoints are resolved
//! from xAI's OpenID Connect discovery document so authentication protocol
//! changes do not require duplicating endpoint constants across the app.

use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::io::Write;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::{Mutex, RwLock};

const XAI_ISSUER: &str = "https://auth.x.ai";
const XAI_DISCOVERY_URL: &str = "https://auth.x.ai/.well-known/openid-configuration";
pub(crate) const XAI_CLIENT_ID: &str = "b1a00492-073a-47ea-816f-4c329264a828";
const XAI_SCOPE: &str = "openid profile email offline_access grok-cli:access api:access";
const XAI_USER_AGENT: &str = "cc-switch-tui-xai-oauth";
const TOKEN_REFRESH_BUFFER_MS: i64 = 60_000;
const DEFAULT_TOKEN_LIFETIME_SECS: i64 = 3_600;
const POLLING_SAFETY_MARGIN_SECS: u64 = 3;
const MAX_DEVICE_CODE_LIFETIME_SECS: u64 = 24 * 60 * 60;
const MAX_POLL_INTERVAL_SECS: u64 = 60;
const MAX_OAUTH_RESPONSE_BYTES: usize = 64 * 1024;

#[derive(Debug, thiserror::Error)]
pub enum XaiOAuthError {
    #[error("{message}", message = crate::t!("Waiting for user authorization", "等待用户授权中"))]
    AuthorizationPending,
    #[error("{message}", message = crate::t!("Authorization denied", "用户拒绝授权"))]
    AccessDenied,
    #[error("{message}", message = crate::t!("Device code expired", "Device Code 已过期"))]
    ExpiredToken,
    #[error("{label}: {0}", label = crate::t!("OAuth token request failed", "OAuth Token 获取失败"))]
    TokenFetchFailed(String),
    #[error("{message}", message = crate::t!("Refresh token is invalid or expired; run `grok login` or `cc-switch-tui auth xai login`", "Refresh Token 失效或已过期，请运行 `grok login` 或 `cc-switch-tui auth xai login`"))]
    RefreshTokenInvalid,
    #[error("{label}: {0}; {hint}", label = crate::t!("Account requires login", "账号需要重新登录"), hint = crate::t!("sign in to this account with `grok login` or `cc-switch-tui auth xai login`", "请使用 `grok login` 或 `cc-switch-tui auth xai login` 登录此账号"))]
    ReauthRequired(String),
    #[error("{label}: {0}", label = crate::t!("Network error", "网络错误"))]
    NetworkError(String),
    #[error("{label}: {0}", label = crate::t!("Parse error", "解析错误"))]
    ParseError(String),
    #[error("{label}: {0}", label = crate::t!("I/O error", "IO 错误"))]
    IoError(String),
    #[error("{label}: {0}", label = crate::t!("Account not found", "账号不存在"))]
    AccountNotFound(String),
}

impl From<reqwest::Error> for XaiOAuthError {
    fn from(err: reqwest::Error) -> Self {
        Self::NetworkError(err.to_string())
    }
}

impl From<std::io::Error> for XaiOAuthError {
    fn from(err: std::io::Error) -> Self {
        Self::IoError(err.to_string())
    }
}

#[derive(Debug, Clone, Deserialize)]
struct DiscoveryDocument {
    issuer: String,
    token_endpoint: String,
    device_authorization_endpoint: String,
}

#[derive(Debug, Clone)]
struct OAuthEndpoints {
    token_endpoint: String,
    device_authorization_endpoint: String,
}

#[derive(Debug, Clone, Deserialize)]
struct DeviceCodeResponse {
    device_code: String,
    user_code: String,
    verification_uri: String,
    #[serde(default)]
    verification_uri_complete: Option<String>,
    expires_in: u64,
    #[serde(default = "default_poll_interval")]
    interval: u64,
}

#[derive(Debug, Clone, Deserialize)]
struct OAuthTokenResponse {
    access_token: String,
    #[serde(default)]
    refresh_token: Option<String>,
    #[serde(default)]
    id_token: Option<String>,
    #[serde(default)]
    expires_in: Option<i64>,
}

#[derive(Debug, Clone, Default, Deserialize)]
struct XaiTokenClaims {
    #[serde(default)]
    sub: Option<String>,
    #[serde(default)]
    email: Option<String>,
    #[serde(default)]
    preferred_username: Option<String>,
    #[serde(default)]
    name: Option<String>,
}

#[derive(Debug, Clone)]
struct CachedAccessToken {
    token: String,
    expires_at_ms: i64,
}

impl CachedAccessToken {
    fn is_expiring_soon(&self) -> bool {
        self.expires_at_ms - chrono::Utc::now().timestamp_millis() < TOKEN_REFRESH_BUFFER_MS
    }
}

#[derive(Debug, Clone)]
struct PendingDeviceCode {
    token_endpoint: String,
    expires_at_ms: i64,
    interval_secs: u64,
    next_poll_at_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct XaiAccountData {
    account_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    login: Option<String>,
    refresh_token: String,
    authenticated_at: i64,
    #[serde(default)]
    requires_reauth: bool,
    /// Taken over from Grok's own login rather than signed in to here: it
    /// counts as signed in only while that login does.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    adopted: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct XaiOAuthAccount {
    pub id: String,
    pub login: String,
    pub avatar_url: Option<String>,
    pub authenticated_at: i64,
    pub github_domain: String,
    pub requires_reauth: bool,
}

impl From<&XaiAccountData> for XaiOAuthAccount {
    fn from(data: &XaiAccountData) -> Self {
        let short_id: String = data.account_id.chars().take(12).collect();
        Self {
            id: data.account_id.clone(),
            login: data
                .login
                .clone()
                .unwrap_or_else(|| format!("xAI ({short_id})")),
            avatar_url: None,
            authenticated_at: data.authenticated_at,
            github_domain: "x.ai".to_string(),
            requires_reauth: data.requires_reauth,
        }
    }
}

/// Negative native-session state is separate from successfully adopted accounts.
/// The native file has one OIDC session; remember its last rejected identity and
/// token digest without importing unverified credentials into the account list.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct RejectedNativeSession {
    account_id: String,
    refresh_token_sha256: String,
}

impl RejectedNativeSession {
    fn from_login(live: &crate::grok_auth::LiveLogin) -> Self {
        Self {
            account_id: live.account_id.clone(),
            refresh_token_sha256: crate::live::engine::sha256_hex(live.refresh_token.as_bytes()),
        }
    }

    fn matches(&self, live: &crate::grok_auth::LiveLogin) -> bool {
        self.account_id == live.account_id
            && self.refresh_token_sha256
                == crate::live::engine::sha256_hex(live.refresh_token.as_bytes())
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct XaiOAuthStore {
    #[serde(default)]
    version: u32,
    #[serde(default)]
    accounts: HashMap<String, XaiAccountData>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    default_account_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    rejected_native_session: Option<RejectedNativeSession>,
}

/// Device-flow start payload (decoupled from the Copilot carrier struct).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct XaiDeviceCodeResponse {
    pub device_code: String,
    pub user_code: String,
    pub verification_uri: String,
    pub expires_in: u64,
    pub interval: u64,
}

const XAI_REFRESH_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(30);

pub struct XaiOAuthManager {
    accounts: Arc<RwLock<HashMap<String, XaiAccountData>>>,
    default_account_id: Arc<RwLock<Option<String>>>,
    rejected_native_session: Arc<RwLock<Option<RejectedNativeSession>>>,
    access_tokens: Arc<RwLock<HashMap<String, CachedAccessToken>>>,
    refresh_locks: Arc<RwLock<HashMap<String, Arc<Mutex<()>>>>>,
    pending_device_codes: Arc<RwLock<HashMap<String, PendingDeviceCode>>>,
    discovered_endpoints: Arc<RwLock<Option<OAuthEndpoints>>>,
    mutation_lock: Arc<Mutex<()>>,
    storage_path: PathBuf,
    #[cfg(test)]
    native_auth_path: Option<PathBuf>,
}

impl XaiOAuthManager {
    /// 进程级共享实例：CLI 无 Tauri 状态树，凭据存储固定在 cc-switch-tui 配置目录。
    pub fn shared() -> &'static XaiOAuthManager {
        static MANAGER: std::sync::OnceLock<XaiOAuthManager> = std::sync::OnceLock::new();
        MANAGER.get_or_init(|| XaiOAuthManager::new(crate::config::get_app_config_dir()))
    }

    pub fn new(data_dir: PathBuf) -> Self {
        let manager = Self {
            accounts: Arc::new(RwLock::new(HashMap::new())),
            default_account_id: Arc::new(RwLock::new(None)),
            rejected_native_session: Arc::new(RwLock::new(None)),
            access_tokens: Arc::new(RwLock::new(HashMap::new())),
            refresh_locks: Arc::new(RwLock::new(HashMap::new())),
            pending_device_codes: Arc::new(RwLock::new(HashMap::new())),
            discovered_endpoints: Arc::new(RwLock::new(None)),
            mutation_lock: Arc::new(Mutex::new(())),
            storage_path: data_dir.join("xai_oauth_auth.json"),
            #[cfg(test)]
            native_auth_path: Some(data_dir.join("native-grok-auth.json")),
        };

        if let Err(error) = manager.load_from_disk_sync() {
            log::warn!(
                "[XaiOAuth] {}: {error}",
                crate::t!("Failed to load credential store", "加载凭据存储失败")
            );
        }
        manager
    }

    /// Claude and Codex run in separate workers. Serialize refresh-token rotation
    /// with login/remove/default mutations, and reload after locking so a worker
    /// never overwrites credentials saved by another process.
    async fn lock_store(&self) -> Result<fs::File, XaiOAuthError> {
        let path = self.storage_path.with_extension("lock");
        tokio::task::spawn_blocking(move || -> Result<fs::File, XaiOAuthError> {
            let parent = path.parent().ok_or_else(|| {
                XaiOAuthError::IoError(crate::t!("Invalid store path", "无效的存储路径").into())
            })?;
            fs::create_dir_all(parent)?;
            let mut options = fs::OpenOptions::new();
            options.create(true).truncate(false).read(true).write(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                options.mode(0o600);
            }
            let file = options.open(&path)?;
            file.lock()?;
            Ok(file)
        })
        .await
        .map_err(|error| XaiOAuthError::IoError(error.to_string()))?
    }

    async fn reload_store(&self) -> Result<(), XaiOAuthError> {
        let store = match fs::read_to_string(&self.storage_path) {
            Ok(text) => serde_json::from_str::<XaiOAuthStore>(&text).map_err(|_| {
                XaiOAuthError::ParseError(
                    crate::t!("Invalid xAI credential store", "xAI 凭据存储无效").into(),
                )
            })?,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => XaiOAuthStore::default(),
            Err(error) => return Err(error.into()),
        };
        // 其它 worker 刷新会轮换 refresh token，但本进程已缓存的 access token
        // 在过期前依然有效；只在账号被删除或需要重新登录时丢弃，避免各 worker
        // 互相触发刷新。
        self.access_tokens
            .write()
            .await
            .retain(|id, _| Self::is_usable_account(&store.accounts, id));
        *self.accounts.write().await = store.accounts;
        *self.default_account_id.write().await = store.default_account_id;
        *self.rejected_native_session.write().await = store.rejected_native_session;
        Ok(())
    }

    /// 只读路径的重新加载：存储文件通过临时文件 + rename 原子替换，读取无需
    /// 跨进程锁（否则另一个 worker 的慢刷新会阻塞所有请求）；进程内仍与变更串行。
    async fn sync_store(&self) -> Result<(), XaiOAuthError> {
        let _mutation_guard = self.mutation_lock.lock().await;
        self.reload_store().await
    }

    pub async fn start_device_flow(&self) -> Result<XaiDeviceCodeResponse, XaiOAuthError> {
        let endpoints = self.discover_endpoints().await?;
        let response = crate::proxy::http_client::get()
            .post(&endpoints.device_authorization_endpoint)
            .header("User-Agent", XAI_USER_AGENT)
            .form(&[("client_id", XAI_CLIENT_ID), ("scope", XAI_SCOPE)])
            .send()
            .await?;

        let status = response.status();
        let value = read_json_response(response).await?;
        if !status.is_success() {
            return Err(XaiOAuthError::TokenFetchFailed(format_oauth_error(
                status, &value,
            )));
        }
        let device = parse_device_code_response(value)?;
        let interval = device
            .interval
            .clamp(1, MAX_POLL_INTERVAL_SECS)
            .saturating_add(POLLING_SAFETY_MARGIN_SECS);
        let expires_in = device.expires_in.clamp(1, MAX_DEVICE_CODE_LIFETIME_SECS);
        let now_ms = chrono::Utc::now().timestamp_millis();

        {
            let mut pending = self.pending_device_codes.write().await;
            pending.retain(|_, entry| entry.expires_at_ms > now_ms);
            pending.insert(
                device.device_code.clone(),
                PendingDeviceCode {
                    token_endpoint: endpoints.token_endpoint,
                    expires_at_ms: now_ms.saturating_add(
                        i64::try_from(expires_in)
                            .unwrap_or(i64::MAX)
                            .saturating_mul(1_000),
                    ),
                    interval_secs: interval,
                    next_poll_at_ms: now_ms,
                },
            );
        }

        Ok(XaiDeviceCodeResponse {
            device_code: device.device_code,
            user_code: device.user_code,
            verification_uri: device
                .verification_uri_complete
                .unwrap_or(device.verification_uri),
            expires_in,
            interval,
        })
    }

    pub async fn poll_for_token(
        &self,
        device_code: &str,
    ) -> Result<Option<XaiOAuthAccount>, XaiOAuthError> {
        let now_ms = chrono::Utc::now().timestamp_millis();
        let entry = {
            let pending = self.pending_device_codes.read().await;
            pending.get(device_code).cloned()
        }
        .ok_or_else(|| {
            XaiOAuthError::TokenFetchFailed(
                crate::t!(
                    "Device code not found; restart login",
                    "Device Code 不存在，请重新启动登录"
                )
                .to_string(),
            )
        })?;

        if entry.expires_at_ms <= now_ms {
            self.pending_device_codes.write().await.remove(device_code);
            return Err(XaiOAuthError::ExpiredToken);
        }
        if entry.next_poll_at_ms > now_ms {
            return Err(XaiOAuthError::AuthorizationPending);
        }
        self.schedule_next_poll(device_code, entry.interval_secs)
            .await;

        let response = crate::proxy::http_client::get()
            .post(&entry.token_endpoint)
            .header("User-Agent", XAI_USER_AGENT)
            .form(&[
                ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
                ("client_id", XAI_CLIENT_ID),
                ("device_code", device_code),
            ])
            .send()
            .await?;
        let status = response.status();
        let value = read_json_response(response).await?;

        if let Some(error_code) = oauth_error_code(&value) {
            return match error_code.as_str() {
                "authorization_pending" => Err(XaiOAuthError::AuthorizationPending),
                "slow_down" => {
                    self.increase_poll_interval(device_code).await;
                    Err(XaiOAuthError::AuthorizationPending)
                }
                "access_denied" => {
                    self.pending_device_codes.write().await.remove(device_code);
                    Err(XaiOAuthError::AccessDenied)
                }
                "expired_token" => {
                    self.pending_device_codes.write().await.remove(device_code);
                    Err(XaiOAuthError::ExpiredToken)
                }
                _ => Err(XaiOAuthError::TokenFetchFailed(format_oauth_error(
                    status, &value,
                ))),
            };
        }
        if !status.is_success() {
            return Err(XaiOAuthError::TokenFetchFailed(format_oauth_error(
                status, &value,
            )));
        }

        let tokens = parse_token_response(value)?;
        validate_access_token(&tokens.access_token)?;
        let refresh_token = tokens
            .refresh_token
            .as_deref()
            .filter(|token| !token.trim().is_empty())
            .map(ToString::to_string)
            .ok_or_else(|| {
                XaiOAuthError::TokenFetchFailed(
                    crate::t!(
                        "Success response is missing refresh_token",
                        "成功响应缺少 refresh_token"
                    )
                    .to_string(),
                )
            })?;
        let (account_id, login) = extract_identity_from_tokens(&tokens).ok_or_else(|| {
            XaiOAuthError::ParseError(
                crate::t!(
                    "xAI token has no stable sub claim; account was not saved",
                    "xAI token 缺少稳定的 sub claim，未保存账号"
                )
                .to_string(),
            )
        })?;

        let cached_access_token = CachedAccessToken {
            token: tokens.access_token,
            expires_at_ms: compute_expires_at_ms(tokens.expires_in),
        };
        let account = self
            .add_account_internal(
                account_id,
                login,
                refresh_token,
                Some(device_code),
                Some(cached_access_token),
            )
            .await?;
        Ok(Some(account))
    }

    pub async fn get_valid_token_for_account(
        &self,
        account_id: &str,
    ) -> Result<String, XaiOAuthError> {
        // Cached reads avoid the cross-process lock, while store publication
        // remains serialized with in-process account mutations.
        self.sync_store().await?;
        if let Some(token) = self.cached_token_for_usable_account(account_id).await {
            return Ok(token);
        }
        let _file_guard = self.lock_store().await?;
        self.sync_store().await?;
        if let Some(token) = self.cached_token_for_usable_account(account_id).await {
            return Ok(token);
        }

        let refresh_lock = self.get_refresh_lock(account_id).await;
        let _refresh_guard = refresh_lock.lock().await;
        if let Some(token) = self.cached_token_for_usable_account(account_id).await {
            return Ok(token);
        }

        let account = self
            .accounts
            .read()
            .await
            .get(account_id)
            .cloned()
            .ok_or_else(|| XaiOAuthError::AccountNotFound(account_id.to_string()))?;
        let native_path = self.grok_auth_path();
        // Capture native state before either network request. A malformed native
        // file cannot disable an independently authenticated managed account.
        let native_snapshot = crate::grok_auth::read_login(&native_path);
        if account.requires_reauth {
            let live = native_snapshot?
                .filter(|live| {
                    live.account_id == account_id && live.refresh_token != account.refresh_token
                })
                .ok_or_else(|| XaiOAuthError::ReauthRequired(account_id.to_string()))?;
            return self.adopt_native_login_locked(&live).await;
        }

        let mut tokens = match self.refresh_with_token(&account.refresh_token).await {
            Ok(tokens) => tokens,
            Err(XaiOAuthError::RefreshTokenInvalid) => {
                // Only the managed session was verified and then rejected. Keep
                // its credential separate from any unverified native session.
                self.mark_reauth_required(account_id).await?;
                // This snapshot belongs to the upcoming native refresh, never
                // to the rejected managed request. Freeze it before networking.
                let live = crate::grok_auth::read_login(&native_path)?
                    .filter(|live| {
                        live.account_id == account_id && live.refresh_token != account.refresh_token
                    })
                    .ok_or_else(|| XaiOAuthError::ReauthRequired(account_id.to_string()))?;
                return self.adopt_native_login_locked(&live).await;
            }
            Err(error) => return Err(error),
        };
        Self::validate_refresh_identity(account_id, &tokens, false)?;
        if tokens
            .refresh_token
            .as_deref()
            .is_none_or(|v| v.trim().is_empty())
        {
            tokens.refresh_token = Some(account.refresh_token.clone());
        }
        // Synchronization is optional for managed refreshes. If native state
        // was unreadable, changed identity/session, or became malformed during
        // the request, leave it untouched and retain the managed credentials.
        let sync_result = native_snapshot
            .ok()
            .flatten()
            .filter(|live| {
                live.account_id == account_id && live.refresh_token == account.refresh_token
            })
            .map(|live| {
                crate::grok_auth::sync_refresh(
                    &native_path,
                    &live,
                    &tokens.access_token,
                    tokens.refresh_token.as_deref().unwrap(),
                    compute_expires_at_ms(tokens.expires_in),
                )
            })
            .transpose();
        // Native publication precedes managed persistence so a rotated token
        // survives a managed-store save failure whenever native sync succeeds.
        let access = self
            .commit_refreshed_tokens(account_id, &account.refresh_token, tokens)
            .await?;
        if let Err(error) = sync_result {
            log::warn!("[XaiOAuth] {}: {error}", crate::t!(
                "Managed login refreshed, but native Grok credentials were not synchronized; run `grok login` if needed",
                "托管登录已刷新，但未能同步原生 Grok 凭据；如有需要，请运行 `grok login`"
            ));
        }
        Ok(access)
    }

    fn grok_auth_path(&self) -> PathBuf {
        #[cfg(test)]
        if let Some(path) = &self.native_auth_path {
            return path.clone();
        }
        crate::grok_auth::auth_path()
    }

    fn validate_refresh_identity(
        account_id: &str,
        tokens: &OAuthTokenResponse,
        require_subject: bool,
    ) -> Result<(), XaiOAuthError> {
        let subjects = tokens
            .id_token
            .as_deref()
            .into_iter()
            .chain(std::iter::once(tokens.access_token.as_str()))
            .filter_map(|token| {
                // Identity evidence must not disappear because an unrelated
                // profile claim has an unexpected shape.
                let mut parts = token.split('.');
                let header = parts.next()?;
                let payload = parts.next()?;
                let _signature = parts.next()?;
                if parts.next().is_some() {
                    return None;
                }
                let header = URL_SAFE_NO_PAD.decode(header).ok()?;
                if !serde_json::from_slice::<serde_json::Value>(&header)
                    .ok()?
                    .is_object()
                {
                    return None;
                }
                let decoded = URL_SAFE_NO_PAD.decode(payload).ok()?;
                let claims: serde_json::Value = serde_json::from_slice(&decoded).ok()?;
                claims
                    .get("sub")
                    .and_then(serde_json::Value::as_str)
                    .map(str::to_owned)
            })
            // Subject identifiers are opaque: whitespace only determines an
            // absent subject, never a normalization of a nonempty identity.
            .filter(|subject| !subject.trim().is_empty());
        let mut has_subject = false;
        for subject in subjects {
            has_subject = true;
            if subject != account_id {
                return Err(XaiOAuthError::TokenFetchFailed(crate::t!(
                    "Refreshed xAI account identity does not match; run `grok login` or `cc-switch-tui auth xai login`",
                    "刷新后的 xAI 账号身份不匹配；请运行 `grok login` 或 `cc-switch-tui auth xai login`"
                ).into()));
            }
        }
        if require_subject && !has_subject {
            return Err(XaiOAuthError::TokenFetchFailed(crate::t!(
                "Refreshed native Grok login has no verifiable account identity; run `grok login` or `cc-switch-tui auth xai login`",
                "刷新后的原生 Grok 登录缺少可验证的账号身份；请运行 `grok login` 或 `cc-switch-tui auth xai login`"
            ).into()));
        }
        Ok(())
    }

    pub async fn get_valid_token(&self) -> Result<String, XaiOAuthError> {
        self.sync_store().await?;
        if let Some(account_id) = self.resolve_default_account_id().await {
            return self.get_valid_token_for_account(&account_id).await;
        }
        // Serialize native adoption with every managed login/refresh/removal,
        // and recheck after acquiring the cross-process lock.
        let file_guard = self.lock_store().await?;
        self.sync_store().await?;
        if let Some(account_id) = self.resolve_default_account_id().await {
            drop(file_guard);
            return self.get_valid_token_for_account(&account_id).await;
        }
        let native_path = self.grok_auth_path();
        let live = crate::grok_auth::read_login(&native_path)?.ok_or_else(|| {
            XaiOAuthError::AccountNotFound(
                crate::t!(
                    "No usable xAI account; run `grok login` or `cc-switch-tui auth xai login`",
                    "没有可用的 xAI 账号；请运行 `grok login` 或 `cc-switch-tui auth xai login`"
                )
                .into(),
            )
        })?;
        if self
            .accounts
            .read()
            .await
            .get(&live.account_id)
            .is_some_and(|account| {
                account.requires_reauth && account.refresh_token == live.refresh_token
            })
        {
            return Err(XaiOAuthError::ReauthRequired(live.account_id));
        }
        self.adopt_native_login_locked(&live).await
    }

    /// Caller holds the cross-process store lock and has selected the exact
    /// permitted identity (default adoption or repair of that same binding).
    async fn adopt_native_login_locked(
        &self,
        live: &crate::grok_auth::LiveLogin,
    ) -> Result<String, XaiOAuthError> {
        if self.native_session_was_rejected(live).await {
            return Err(XaiOAuthError::ReauthRequired(live.account_id.clone()));
        }
        let native_path = self.grok_auth_path();
        let tokens = match self.refresh_with_token(&live.refresh_token).await {
            Err(XaiOAuthError::RefreshTokenInvalid) => {
                self.record_native_rejection(live).await?;
                return Err(XaiOAuthError::ReauthRequired(live.account_id.clone()));
            }
            result => result?,
        };
        if let Err(error) = Self::validate_refresh_identity(&live.account_id, &tokens, true) {
            self.record_native_rejection(live).await?;
            return Err(error);
        }
        let refresh = tokens
            .refresh_token
            .as_deref()
            .filter(|v| !v.trim().is_empty())
            .unwrap_or(&live.refresh_token)
            .to_owned();
        let cached = CachedAccessToken {
            token: tokens.access_token,
            expires_at_ms: compute_expires_at_ms(tokens.expires_in),
        };
        // Write back before saving the managed account: if managed storage
        // fails, Grok still owns the newly rotated refresh token.
        let sync_result = crate::grok_auth::sync_refresh(
            &native_path,
            &live,
            &cached.token,
            &refresh,
            cached.expires_at_ms,
        );
        self.add_account_locked(
            live.account_id.clone(),
            live.email.clone(),
            refresh,
            None,
            Some(cached.clone()),
            true,
        )
        .await?;
        sync_result?;
        Ok(cached.token)
    }

    /// 存储文件存在但无法读取/解析时返回错误说明；未登录（文件不存在）返回
    /// None。用于把"存储损坏"与"未登录"在诊断输出里区分开。
    pub async fn store_load_error(&self) -> Option<String> {
        let path = &self.storage_path;
        let meta = fs::metadata(path).ok()?;
        if !meta.is_file() {
            return Some(crate::t!(
                format!("{} is not a regular file", path.display()),
                format!("{} 不是普通文件", path.display())
            ));
        }
        let text = match fs::read_to_string(path) {
            Ok(text) => text,
            Err(error) => return Some(format!("{}: {error}", path.display())),
        };
        if serde_json::from_str::<XaiOAuthStore>(&text).is_err() {
            return Some(crate::t!(
                format!("{} is not a valid credential store", path.display()),
                format!("{} 不是有效的凭据存储", path.display())
            ));
        }
        None
    }

    pub async fn default_account_id(&self) -> Option<String> {
        self.sync_store().await.ok()?;
        self.resolve_default_account_id().await
    }

    /// Whether an account was signed in to here (not taken over from Grok's
    /// own login).
    pub async fn has_own_sign_in(&self) -> bool {
        let _ = self.sync_store().await;
        self.accounts
            .read()
            .await
            .values()
            .any(|account| !account.adopted && !account.requires_reauth)
    }

    pub async fn list_accounts(&self) -> Vec<XaiOAuthAccount> {
        if self.sync_store().await.is_err() {
            return Vec::new();
        }
        let accounts = self.accounts.read().await.clone();
        let default_account_id = self.resolve_default_account_id().await;
        Self::sorted_accounts(&accounts, default_account_id.as_deref())
    }

    pub async fn remove_account(&self, account_id: &str) -> Result<(), XaiOAuthError> {
        let _file_guard = self.lock_store().await?;
        let _mutation_guard = self.mutation_lock.lock().await;
        self.reload_store().await?;
        let mut accounts = self.accounts.read().await.clone();
        if accounts.remove(account_id).is_none() {
            return Err(XaiOAuthError::AccountNotFound(account_id.to_string()));
        }
        let stored_default = self.default_account_id.read().await.clone();
        let default_account_id = if stored_default.as_deref() == Some(account_id) {
            Self::fallback_default_account_id(&accounts)
        } else {
            stored_default.filter(|id| Self::is_usable_account(&accounts, id))
        };
        self.persist_and_commit(accounts, default_account_id)
            .await?;
        self.access_tokens.write().await.remove(account_id);
        self.refresh_locks.write().await.remove(account_id);
        Ok(())
    }

    pub async fn set_default_account(&self, account_id: &str) -> Result<(), XaiOAuthError> {
        let _file_guard = self.lock_store().await?;
        let _mutation_guard = self.mutation_lock.lock().await;
        self.reload_store().await?;
        let accounts = self.accounts.read().await.clone();
        let account = accounts
            .get(account_id)
            .ok_or_else(|| XaiOAuthError::AccountNotFound(account_id.to_string()))?;
        if account.requires_reauth {
            return Err(XaiOAuthError::ReauthRequired(account_id.to_string()));
        }
        self.persist_and_commit(accounts, Some(account_id.to_string()))
            .await
    }

    pub async fn clear_auth(&self) -> Result<(), XaiOAuthError> {
        let _file_guard = self.lock_store().await?;
        let _mutation_guard = self.mutation_lock.lock().await;
        if self.storage_path.exists() {
            fs::remove_file(&self.storage_path)?;
        }
        *self.accounts.write().await = HashMap::new();
        *self.default_account_id.write().await = None;
        *self.rejected_native_session.write().await = None;
        self.access_tokens.write().await.clear();
        self.refresh_locks.write().await.clear();
        self.pending_device_codes.write().await.clear();
        Ok(())
    }

    async fn discover_endpoints(&self) -> Result<OAuthEndpoints, XaiOAuthError> {
        if let Some(endpoints) = self.discovered_endpoints.read().await.clone() {
            return Ok(endpoints);
        }
        let response = crate::proxy::http_client::get()
            .get(XAI_DISCOVERY_URL)
            .header("User-Agent", XAI_USER_AGENT)
            .timeout(XAI_REFRESH_TIMEOUT)
            .send()
            .await?;
        let status = response.status();
        let value = read_json_response(response).await?;
        if !status.is_success() {
            return Err(XaiOAuthError::NetworkError(crate::t!(
                format!("xAI discovery request failed: HTTP {status}"),
                format!("xAI discovery 请求失败：HTTP {status}")
            )));
        }
        let document = parse_discovery_document(value)?;
        if document.issuer.trim_end_matches('/') != XAI_ISSUER {
            return Err(XaiOAuthError::ParseError(
                crate::t!(
                    "xAI discovery issuer does not match",
                    "xAI discovery issuer 不匹配"
                )
                .to_string(),
            ));
        }
        validate_xai_endpoint(&document.token_endpoint)?;
        validate_xai_endpoint(&document.device_authorization_endpoint)?;
        let endpoints = OAuthEndpoints {
            token_endpoint: document.token_endpoint,
            device_authorization_endpoint: document.device_authorization_endpoint,
        };
        *self.discovered_endpoints.write().await = Some(endpoints.clone());
        Ok(endpoints)
    }

    async fn refresh_with_token(
        &self,
        refresh_token: &str,
    ) -> Result<OAuthTokenResponse, XaiOAuthError> {
        let endpoints = self.discover_endpoints().await?;
        let response = crate::proxy::http_client::get()
            .post(&endpoints.token_endpoint)
            .header("User-Agent", XAI_USER_AGENT)
            // 刷新期间持有跨进程锁，必须有界，避免认证端点卡住时阻塞所有 worker。
            .timeout(XAI_REFRESH_TIMEOUT)
            .form(&[
                ("grant_type", "refresh_token"),
                ("client_id", XAI_CLIENT_ID),
                ("refresh_token", refresh_token),
                ("scope", XAI_SCOPE),
            ])
            .send()
            .await?;
        let status = response.status();
        let value_result = read_json_response(response).await;
        // Invalid credentials must transition the account to re-auth even when
        // the provider sends an empty, HTML, or otherwise malformed error body.
        if refresh_response_requires_reauth(status, value_result.is_err()) {
            return Err(XaiOAuthError::RefreshTokenInvalid);
        }
        let value = value_result?;
        let error_code = oauth_error_code(&value);
        if matches!(
            error_code.as_deref(),
            Some("invalid_grant" | "invalid_token")
        ) {
            return Err(XaiOAuthError::RefreshTokenInvalid);
        }
        if !status.is_success() || error_code.is_some() {
            return Err(XaiOAuthError::TokenFetchFailed(format_oauth_error(
                status, &value,
            )));
        }
        let tokens = parse_token_response(value)?;
        validate_access_token(&tokens.access_token)?;
        Ok(tokens)
    }

    async fn add_account_internal(
        &self,
        account_id: String,
        login: Option<String>,
        refresh_token: String,
        pending_device_code: Option<&str>,
        cached_access_token: Option<CachedAccessToken>,
    ) -> Result<XaiOAuthAccount, XaiOAuthError> {
        let _file_guard = self.lock_store().await?;
        self.add_account_locked(
            account_id,
            login,
            refresh_token,
            pending_device_code,
            cached_access_token,
            false,
        )
        .await
    }

    /// Caller holds the cross-process store lock.
    async fn add_account_locked(
        &self,
        account_id: String,
        login: Option<String>,
        refresh_token: String,
        pending_device_code: Option<&str>,
        cached_access_token: Option<CachedAccessToken>,
        taken_over: bool,
    ) -> Result<XaiOAuthAccount, XaiOAuthError> {
        let _mutation_guard = self.mutation_lock.lock().await;
        self.reload_store().await?;
        if let Some(device_code) = pending_device_code {
            let login_is_pending = self
                .pending_device_codes
                .read()
                .await
                .contains_key(device_code);
            if !login_is_pending {
                return Err(XaiOAuthError::TokenFetchFailed(
                    crate::t!(
                        "Login was cancelled; restart login",
                        "登录已取消，请重新启动登录"
                    )
                    .to_string(),
                ));
            }
        }
        let mut accounts = self.accounts.read().await.clone();
        // A sign-in made here is the user's own. Taking over Grok's login
        // marks a new account, and never demotes one the user signed in to.
        let adopted = pending_device_code.is_none()
            && match accounts.get(&account_id) {
                Some(existing) => existing.adopted,
                None => taken_over,
            };
        let data = XaiAccountData {
            account_id: account_id.clone(),
            login,
            refresh_token,
            authenticated_at: chrono::Utc::now().timestamp(),
            requires_reauth: false,
            adopted,
        };
        let account = XaiOAuthAccount::from(&data);
        accounts.insert(account_id.clone(), data);
        let current_default = self.default_account_id.read().await.clone();
        let default_account_id = match current_default {
            Some(id) if Self::is_usable_account(&accounts, &id) => Some(id),
            _ => Some(account_id.clone()),
        };
        self.persist_and_commit(accounts, default_account_id)
            .await?;
        if let Some(access_token) = cached_access_token {
            self.access_tokens
                .write()
                .await
                .insert(account_id, access_token);
        }
        if let Some(device_code) = pending_device_code {
            self.pending_device_codes.write().await.remove(device_code);
        }
        Ok(account)
    }

    async fn commit_refreshed_tokens(
        &self,
        account_id: &str,
        expected_refresh_token: &str,
        tokens: OAuthTokenResponse,
    ) -> Result<String, XaiOAuthError> {
        let _mutation_guard = self.mutation_lock.lock().await;
        let mut accounts = self.accounts.read().await.clone();
        let account = accounts
            .get_mut(account_id)
            .ok_or_else(|| XaiOAuthError::AccountNotFound(account_id.to_string()))?;
        if account.requires_reauth {
            return Err(XaiOAuthError::ReauthRequired(account_id.to_string()));
        }
        if account.refresh_token != expected_refresh_token {
            return Err(XaiOAuthError::TokenFetchFailed(
                crate::t!(
                    "Account authentication changed; retry the request",
                    "账号认证状态已变化，请重试请求"
                )
                .to_string(),
            ));
        }

        let refresh_token_changed = tokens
            .refresh_token
            .as_deref()
            .filter(|token| !token.trim().is_empty())
            .is_some_and(|refresh_token| {
                if refresh_token == account.refresh_token {
                    false
                } else {
                    account.refresh_token = refresh_token.to_string();
                    true
                }
            });
        if refresh_token_changed {
            let default_account_id = self.default_account_id.read().await.clone();
            self.persist_and_commit(accounts, default_account_id)
                .await?;
        }

        let access_token = tokens.access_token;
        self.access_tokens.write().await.insert(
            account_id.to_string(),
            CachedAccessToken {
                token: access_token.clone(),
                expires_at_ms: compute_expires_at_ms(tokens.expires_in),
            },
        );
        Ok(access_token)
    }

    async fn mark_reauth_required(&self, account_id: &str) -> Result<(), XaiOAuthError> {
        let _mutation_guard = self.mutation_lock.lock().await;
        let mut accounts = self.accounts.read().await.clone();
        let account = accounts
            .get_mut(account_id)
            .ok_or_else(|| XaiOAuthError::AccountNotFound(account_id.to_string()))?;
        account.requires_reauth = true;
        let default_account_id = Self::fallback_default_account_id(&accounts);
        self.persist_and_commit(accounts, default_account_id)
            .await?;
        self.access_tokens.write().await.remove(account_id);
        Ok(())
    }

    async fn native_session_was_rejected(&self, live: &crate::grok_auth::LiveLogin) -> bool {
        self.rejected_native_session
            .read()
            .await
            .as_ref()
            .is_some_and(|rejected| rejected.matches(live))
    }

    /// Caller holds the cross-process store lock. A rejected first login is not
    /// an account; persist only its fingerprint, alongside any existing accounts.
    async fn record_native_rejection(
        &self,
        live: &crate::grok_auth::LiveLogin,
    ) -> Result<(), XaiOAuthError> {
        let _mutation_guard = self.mutation_lock.lock().await;
        let accounts = self.accounts.read().await.clone();
        let default_account_id = self.default_account_id.read().await.clone();
        self.persist_store_and_commit(XaiOAuthStore {
            version: 1,
            accounts,
            default_account_id,
            rejected_native_session: Some(RejectedNativeSession::from_login(live)),
        })
        .await?;
        Ok(())
    }

    async fn persist_and_commit(
        &self,
        accounts: HashMap<String, XaiAccountData>,
        default_account_id: Option<String>,
    ) -> Result<(), XaiOAuthError> {
        let rejected_native_session = self.rejected_native_session.read().await.clone();
        self.persist_store_and_commit(XaiOAuthStore {
            version: 1,
            accounts,
            default_account_id,
            rejected_native_session,
        })
        .await
    }

    async fn persist_store_and_commit(&self, store: XaiOAuthStore) -> Result<(), XaiOAuthError> {
        let content = serde_json::to_string_pretty(&store)
            .map_err(|error| XaiOAuthError::ParseError(error.to_string()))?;
        self.write_store_atomic(&content)?;
        *self.accounts.write().await = store.accounts;
        *self.default_account_id.write().await = store.default_account_id;
        *self.rejected_native_session.write().await = store.rejected_native_session;
        Ok(())
    }

    async fn cached_token(&self, account_id: &str) -> Option<String> {
        self.access_tokens
            .read()
            .await
            .get(account_id)
            .filter(|token| !token.is_expiring_soon())
            .map(|token| token.token.clone())
    }

    async fn cached_token_for_usable_account(&self, account_id: &str) -> Option<String> {
        let account_is_usable = {
            let accounts = self.accounts.read().await;
            Self::is_usable_account(&accounts, account_id)
        };
        if !account_is_usable {
            return None;
        }
        self.cached_token(account_id).await
    }

    async fn schedule_next_poll(&self, device_code: &str, interval_secs: u64) {
        if let Some(entry) = self.pending_device_codes.write().await.get_mut(device_code) {
            entry.next_poll_at_ms = chrono::Utc::now().timestamp_millis().saturating_add(
                i64::try_from(interval_secs)
                    .unwrap_or(i64::MAX)
                    .saturating_mul(1_000),
            );
        }
    }

    async fn increase_poll_interval(&self, device_code: &str) {
        if let Some(entry) = self.pending_device_codes.write().await.get_mut(device_code) {
            entry.interval_secs = entry
                .interval_secs
                .saturating_add(5)
                .min(MAX_POLL_INTERVAL_SECS + POLLING_SAFETY_MARGIN_SECS);
            entry.next_poll_at_ms = chrono::Utc::now().timestamp_millis().saturating_add(
                i64::try_from(entry.interval_secs)
                    .unwrap_or(i64::MAX)
                    .saturating_mul(1_000),
            );
        }
    }

    async fn get_refresh_lock(&self, account_id: &str) -> Arc<Mutex<()>> {
        if let Some(lock) = self.refresh_locks.read().await.get(account_id).cloned() {
            return lock;
        }
        Arc::clone(
            self.refresh_locks
                .write()
                .await
                .entry(account_id.to_string())
                .or_insert_with(|| Arc::new(Mutex::new(()))),
        )
    }

    async fn resolve_default_account_id(&self) -> Option<String> {
        let stored = self.default_account_id.read().await.clone();
        let accounts = self.accounts.read().await;
        match stored {
            Some(id) if Self::is_usable_account(&accounts, &id) => Some(id),
            _ => Self::fallback_default_account_id(&accounts),
        }
    }

    fn fallback_default_account_id(accounts: &HashMap<String, XaiAccountData>) -> Option<String> {
        accounts
            .iter()
            .filter(|(_, account)| !account.requires_reauth)
            .max_by(|(id_a, account_a), (id_b, account_b)| {
                account_a
                    .authenticated_at
                    .cmp(&account_b.authenticated_at)
                    .then_with(|| id_b.cmp(id_a))
            })
            .map(|(id, _)| id.clone())
    }

    fn is_usable_account(accounts: &HashMap<String, XaiAccountData>, id: &str) -> bool {
        accounts
            .get(id)
            .is_some_and(|account| !account.requires_reauth)
    }

    fn sorted_accounts(
        accounts: &HashMap<String, XaiAccountData>,
        default_account_id: Option<&str>,
    ) -> Vec<XaiOAuthAccount> {
        let mut result: Vec<_> = accounts.values().map(XaiOAuthAccount::from).collect();
        result.sort_by(|a, b| {
            let a_default = default_account_id == Some(a.id.as_str());
            let b_default = default_account_id == Some(b.id.as_str());
            b_default
                .cmp(&a_default)
                .then_with(|| a.requires_reauth.cmp(&b.requires_reauth))
                .then_with(|| b.authenticated_at.cmp(&a.authenticated_at))
                .then_with(|| a.login.cmp(&b.login))
        });
        result
    }

    fn load_from_disk_sync(&self) -> Result<(), XaiOAuthError> {
        if !self.storage_path.exists() {
            return Ok(());
        }
        let content = fs::read_to_string(&self.storage_path)?;
        let store: XaiOAuthStore = serde_json::from_str(&content).map_err(|_| {
            XaiOAuthError::ParseError(
                crate::t!("Invalid xAI credential store", "xAI 凭据存储无效").into(),
            )
        })?;
        if let Ok(mut accounts) = self.accounts.try_write() {
            *accounts = store.accounts;
        }
        if let Ok(mut default_account_id) = self.default_account_id.try_write() {
            *default_account_id = store.default_account_id;
        }
        if let Ok(mut rejected) = self.rejected_native_session.try_write() {
            *rejected = store.rejected_native_session;
        }
        Ok(())
    }

    fn write_store_atomic(&self, content: &str) -> Result<(), XaiOAuthError> {
        let parent = self.storage_path.parent().ok_or_else(|| {
            XaiOAuthError::IoError(crate::t!("Invalid store path", "无效的存储路径").to_string())
        })?;
        fs::create_dir_all(parent)?;
        let file_name = self
            .storage_path
            .file_name()
            .ok_or_else(|| {
                XaiOAuthError::IoError(
                    crate::t!("Invalid store filename", "无效的存储文件名").to_string(),
                )
            })?
            .to_string_lossy();
        let nonce = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let temporary_path = parent.join(format!("{file_name}.tmp.{nonce}"));

        #[cfg(unix)]
        {
            use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
            let result = (|| -> Result<(), std::io::Error> {
                let mut file = fs::OpenOptions::new()
                    .create_new(true)
                    .write(true)
                    .mode(0o600)
                    .open(&temporary_path)?;
                file.write_all(content.as_bytes())?;
                file.flush()?;
                fs::rename(&temporary_path, &self.storage_path)?;
                fs::set_permissions(&self.storage_path, fs::Permissions::from_mode(0o600))?;
                Ok(())
            })();
            if result.is_err() {
                let _ = fs::remove_file(&temporary_path);
            }
            result?;
        }

        #[cfg(windows)]
        {
            let result = (|| -> Result<(), std::io::Error> {
                let mut file = fs::OpenOptions::new()
                    .create_new(true)
                    .write(true)
                    .open(&temporary_path)?;
                file.write_all(content.as_bytes())?;
                file.flush()?;
                if self.storage_path.exists() {
                    fs::remove_file(&self.storage_path)?;
                }
                fs::rename(&temporary_path, &self.storage_path)?;
                Ok(())
            })();
            if result.is_err() {
                let _ = fs::remove_file(&temporary_path);
            }
            result?;
        }
        Ok(())
    }
}

fn default_poll_interval() -> u64 {
    5
}

fn compute_expires_at_ms(expires_in: Option<i64>) -> i64 {
    chrono::Utc::now().timestamp_millis().saturating_add(
        expires_in
            .unwrap_or(DEFAULT_TOKEN_LIFETIME_SECS)
            .max(1)
            .saturating_mul(1_000),
    )
}

fn validate_access_token(access_token: &str) -> Result<(), XaiOAuthError> {
    if access_token.trim().is_empty() {
        return Err(XaiOAuthError::TokenFetchFailed(
            crate::t!(
                "Success response is missing access_token",
                "成功响应缺少 access_token"
            )
            .to_string(),
        ));
    }
    Ok(())
}

fn parse_device_code_response(
    value: serde_json::Value,
) -> Result<DeviceCodeResponse, XaiOAuthError> {
    serde_json::from_value(value).map_err(|_| {
        XaiOAuthError::ParseError(
            crate::t!(
                "Invalid device authorization response fields",
                "设备授权响应字段无效"
            )
            .to_string(),
        )
    })
}

fn parse_token_response(value: serde_json::Value) -> Result<OAuthTokenResponse, XaiOAuthError> {
    serde_json::from_value(value).map_err(|_| {
        XaiOAuthError::ParseError(
            crate::t!(
                "Invalid OAuth token response fields",
                "OAuth Token 响应字段无效"
            )
            .to_string(),
        )
    })
}

fn parse_discovery_document(value: serde_json::Value) -> Result<DiscoveryDocument, XaiOAuthError> {
    serde_json::from_value(value).map_err(|_| {
        XaiOAuthError::ParseError(
            crate::t!(
                "Invalid xAI discovery response fields",
                "xAI discovery 响应字段无效"
            )
            .to_string(),
        )
    })
}

fn refresh_response_requires_reauth(
    status: reqwest::StatusCode,
    response_body_is_invalid: bool,
) -> bool {
    matches!(
        status,
        reqwest::StatusCode::UNAUTHORIZED | reqwest::StatusCode::FORBIDDEN
    ) || (status == reqwest::StatusCode::BAD_REQUEST && response_body_is_invalid)
}

fn parse_jwt_claims(token: &str) -> Option<XaiTokenClaims> {
    let payload = token.split('.').nth(1)?;
    let decoded = URL_SAFE_NO_PAD.decode(payload).ok()?;
    serde_json::from_slice(&decoded).ok()
}

fn extract_identity_from_tokens(tokens: &OAuthTokenResponse) -> Option<(String, Option<String>)> {
    let claims = tokens
        .id_token
        .as_deref()
        .and_then(parse_jwt_claims)
        .or_else(|| parse_jwt_claims(&tokens.access_token))?;
    let account_id = claims.sub?.trim().to_string();
    if account_id.is_empty() {
        return None;
    }
    let login = claims
        .email
        .or(claims.preferred_username)
        .or(claims.name)
        .filter(|value| !value.trim().is_empty());
    Some((account_id, login))
}

fn validate_xai_endpoint(value: &str) -> Result<(), XaiOAuthError> {
    let url = reqwest::Url::parse(value).map_err(|_| {
        XaiOAuthError::ParseError(
            crate::t!(
                "Invalid xAI authentication endpoint URL",
                "xAI 认证端点 URL 无效"
            )
            .to_string(),
        )
    })?;
    if url.scheme() != "https"
        || url.host_str() != Some("auth.x.ai")
        || url.port_or_known_default() != Some(443)
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Err(XaiOAuthError::ParseError(
            crate::t!(
                "xAI discovery returned an untrusted authentication endpoint",
                "xAI discovery 返回了不受信任的认证端点"
            )
            .to_string(),
        ));
    }
    Ok(())
}

async fn read_json_response(
    response: reqwest::Response,
) -> Result<serde_json::Value, XaiOAuthError> {
    if response
        .content_length()
        .is_some_and(|length| length > MAX_OAUTH_RESPONSE_BYTES as u64)
    {
        return Err(XaiOAuthError::ParseError(
            crate::t!(
                "OAuth response exceeds the size limit",
                "OAuth 响应超过大小限制"
            )
            .to_string(),
        ));
    }
    let bytes = response.bytes().await?;
    if bytes.len() > MAX_OAUTH_RESPONSE_BYTES {
        return Err(XaiOAuthError::ParseError(
            crate::t!(
                "OAuth response exceeds the size limit",
                "OAuth 响应超过大小限制"
            )
            .to_string(),
        ));
    }
    serde_json::from_slice(&bytes).map_err(|_| {
        XaiOAuthError::ParseError(
            crate::t!(
                "OAuth response is not valid JSON",
                "OAuth 响应不是有效 JSON"
            )
            .to_string(),
        )
    })
}

fn oauth_error_code(value: &serde_json::Value) -> Option<String> {
    value
        .get("error")
        .and_then(serde_json::Value::as_str)
        .map(sanitize_oauth_error_code)
        .filter(|value| !value.is_empty())
}

fn sanitize_oauth_error_code(value: &str) -> String {
    value
        .chars()
        .filter(|character| character.is_ascii_alphanumeric() || "_.-".contains(*character))
        .take(64)
        .collect()
}

fn format_oauth_error(status: reqwest::StatusCode, value: &serde_json::Value) -> String {
    match oauth_error_code(value) {
        Some(code) => format!("HTTP {status} ({code})"),
        None => format!("HTTP {status}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xai_auth_language_labels_and_validation_follow_selected_language() {
        use crate::i18n::{use_test_language, Language};
        for (
            language,
            pending,
            denied,
            expired,
            token_prefix,
            refresh_fragment,
            reauth_prefix,
            network_prefix,
            parse_prefix,
            io_prefix,
            account_prefix,
        ) in [
            (
                Language::English,
                "Waiting for user authorization",
                "Authorization denied",
                "Device code expired",
                "OAuth token request failed:",
                "Refresh token is invalid",
                "Account requires login:",
                "Network error:",
                "Parse error:",
                "I/O error:",
                "Account not found:",
            ),
            (
                Language::Chinese,
                "等待用户授权中",
                "用户拒绝授权",
                "Device Code 已过期",
                "OAuth Token 获取失败:",
                "Refresh Token 失效",
                "账号需要重新登录:",
                "网络错误:",
                "解析错误:",
                "IO 错误:",
                "账号不存在:",
            ),
        ] {
            let _language = use_test_language(language);
            assert_eq!(XaiOAuthError::AuthorizationPending.to_string(), pending);
            assert_eq!(XaiOAuthError::AccessDenied.to_string(), denied);
            assert_eq!(XaiOAuthError::ExpiredToken.to_string(), expired);
            for (error, prefix) in [
                (
                    XaiOAuthError::TokenFetchFailed("HTTP 503".into()),
                    token_prefix,
                ),
                (
                    XaiOAuthError::ReauthRequired("account".into()),
                    reauth_prefix,
                ),
                (
                    XaiOAuthError::NetworkError("upstream detail".into()),
                    network_prefix,
                ),
                (XaiOAuthError::ParseError("detail".into()), parse_prefix),
                (XaiOAuthError::IoError("detail".into()), io_prefix),
                (
                    XaiOAuthError::AccountNotFound("account".into()),
                    account_prefix,
                ),
            ] {
                assert!(error.to_string().starts_with(prefix), "{error}");
            }
            let refresh = XaiOAuthError::RefreshTokenInvalid.to_string();
            assert!(refresh.contains(refresh_fragment));
            assert!(refresh.contains("grok login"));
            let malformed = parse_token_response(serde_json::json!({"access_token": ["secret"]}))
                .unwrap_err()
                .to_string();
            let endpoint = validate_xai_endpoint("http://untrusted.test")
                .unwrap_err()
                .to_string();
            if language == Language::English {
                assert_eq!(
                    malformed,
                    "Parse error: Invalid OAuth token response fields"
                );
                assert!(endpoint.contains("untrusted authentication endpoint"));
                assert!(!malformed
                    .chars()
                    .any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c)));
            } else {
                assert_eq!(malformed, "解析错误: OAuth Token 响应字段无效");
                assert!(endpoint.contains("不受信任的认证端点"));
                assert!(!malformed.contains("Parse error"));
            }
            assert!(!malformed.contains("secret"));
        }
    }

    #[tokio::test]
    async fn xai_auth_language_corrupt_store_errors_are_localized_and_safe() {
        use crate::i18n::{use_test_language, Language};
        for language in [Language::English, Language::Chinese] {
            let _language = use_test_language(language);
            let dir = tempfile::tempdir().unwrap();
            let manager = XaiOAuthManager::new(dir.path().into());
            fs::write(&manager.storage_path, "{do-not-echo-secret").unwrap();
            let error = manager.get_valid_token().await.unwrap_err().to_string();
            let diagnostic = manager.store_load_error().await.unwrap();
            match language {
                Language::English => {
                    assert_eq!(error, "Parse error: Invalid xAI credential store");
                    assert!(diagnostic.contains("not a valid credential store"));
                }
                Language::Chinese => {
                    assert_eq!(error, "解析错误: xAI 凭据存储无效");
                    assert!(diagnostic.contains("不是有效的凭据存储"));
                }
            }
            assert!(!error.contains("do-not-echo-secret"));
            assert!(!diagnostic.contains("do-not-echo-secret"));
        }
    }

    fn native_fixture(path: &std::path::Path, account: &str, refresh: &str) {
        let scope = format!("https://auth.x.ai::{XAI_CLIENT_ID}");
        fs::write(
            path,
            serde_json::json!({scope: {
            "user_id": account, "email": "fake@example.com", "refresh_token": refresh,
            "key": "old-access", "custom": "preserved"
        }, "legacy": {"key": "keep"}})
            .to_string(),
        )
        .unwrap();
    }

    async fn mock_refresh_reply(
        manager: &XaiOAuthManager,
        reply: impl Fn(&str, usize) -> (axum::http::StatusCode, serde_json::Value)
            + Send
            + Sync
            + 'static,
    ) -> (
        tokio::task::JoinHandle<()>,
        Arc<std::sync::atomic::AtomicUsize>,
    ) {
        use axum::{routing::post, Router};
        let calls = Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let count = calls.clone();
        let reply = Arc::new(reply);
        let app = Router::new().route(
            "/token",
            post(move |body: String| {
                let count = count.clone();
                let reply = reply.clone();
                async move {
                    let index = count.fetch_add(1, std::sync::atomic::Ordering::SeqCst) + 1;
                    let form: HashMap<_, _> = url::form_urlencoded::parse(body.as_bytes())
                        .into_owned()
                        .collect();
                    let (status, response) = reply(form.get("refresh_token").unwrap(), index);
                    (status, axum::Json(response))
                }
            }),
        );
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/token", listener.local_addr().unwrap());
        *manager.discovered_endpoints.write().await = Some(OAuthEndpoints {
            token_endpoint: url.clone(),
            device_authorization_endpoint: url,
        });
        let server = tokio::spawn(async move {
            axum::serve(listener, app).await.unwrap();
        });
        (server, calls)
    }

    async fn mock_refresh(
        manager: &XaiOAuthManager,
        verified_subject: &str,
        on_request: impl Fn() + Send + Sync + 'static,
    ) -> (
        tokio::task::JoinHandle<()>,
        Arc<std::sync::atomic::AtomicUsize>,
    ) {
        let id_token = unsigned_jwt(&serde_json::json!({"sub": verified_subject}));
        mock_refresh_reply(manager, move |refresh, _| {
            if matches!(refresh, "stale-refresh" | "stale-native-refresh") {
                return (
                    axum::http::StatusCode::BAD_REQUEST,
                    serde_json::json!({"error":"invalid_grant"}),
                );
            }
            assert_eq!(refresh, "native-refresh");
            on_request();
            (
                axum::http::StatusCode::OK,
                serde_json::json!({
                    "access_token":"new-access", "id_token":id_token,
                    "refresh_token":"rotated-refresh", "expires_in":3600
                }),
            )
        })
        .await
    }

    #[tokio::test]
    async fn native_login_is_validated_adopted_and_rotations_are_synced() {
        let dir = tempfile::tempdir().unwrap();
        let manager = XaiOAuthManager::new(dir.path().into());
        native_fixture(
            &manager.grok_auth_path(),
            "native-account",
            "native-refresh",
        );
        let (server, calls) = mock_refresh(&manager, "native-account", || {}).await;
        assert_eq!(manager.get_valid_token().await.unwrap(), "new-access");
        assert_eq!(manager.get_valid_token().await.unwrap(), "new-access");
        assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 1);
        let native = crate::grok_auth::read_login(&manager.grok_auth_path())
            .unwrap()
            .unwrap();
        assert_eq!(native.refresh_token, "rotated-refresh");
        let reloaded = XaiOAuthManager::new(dir.path().into());
        assert_eq!(
            reloaded.accounts.read().await["native-account"].refresh_token,
            "rotated-refresh"
        );
        // A taken-over login is Grok's, not a sign-in made here.
        assert!(reloaded.accounts.read().await["native-account"].adopted);
        assert!(!reloaded.has_own_sign_in().await);
        server.abort();
    }

    #[tokio::test]
    async fn explicit_binding_and_usable_managed_account_never_adopt_native() {
        let dir = tempfile::tempdir().unwrap();
        let manager = XaiOAuthManager::new(dir.path().into());
        native_fixture(
            &manager.grok_auth_path(),
            "native-account",
            "native-refresh",
        );
        let (server, calls) = mock_refresh(&manager, "native-account", || {}).await;
        assert!(matches!(
            manager.get_valid_token_for_account("missing").await,
            Err(XaiOAuthError::AccountNotFound(_))
        ));
        manager
            .add_account_internal(
                "managed".into(),
                None,
                "managed-refresh".into(),
                None,
                Some(CachedAccessToken {
                    token: "managed-access".into(),
                    expires_at_ms: compute_expires_at_ms(Some(3600)),
                }),
            )
            .await
            .unwrap();
        assert_eq!(manager.get_valid_token().await.unwrap(), "managed-access");
        assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 0);
        assert!(manager.has_own_sign_in().await);
        server.abort();
    }

    #[tokio::test]
    async fn corrupt_managed_store_does_not_fall_back_to_native() {
        let dir = tempfile::tempdir().unwrap();
        let manager = XaiOAuthManager::new(dir.path().into());
        native_fixture(
            &manager.grok_auth_path(),
            "native-account",
            "native-refresh",
        );
        fs::write(&manager.storage_path, "{broken").unwrap();
        let (server, calls) = mock_refresh(&manager, "native-account", || {}).await;
        assert!(matches!(
            manager.get_valid_token().await,
            Err(XaiOAuthError::ParseError(_))
        ));
        assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 0);
        assert_eq!(
            fs::read_to_string(&manager.storage_path).unwrap(),
            "{broken"
        );
        server.abort();
    }

    #[tokio::test]
    async fn native_adoption_preserves_login_changed_during_refresh() {
        let dir = tempfile::tempdir().unwrap();
        let manager = XaiOAuthManager::new(dir.path().into());
        let path = manager.grok_auth_path();
        native_fixture(&path, "native-account", "native-refresh");
        let (server, _) = mock_refresh(&manager, "native-account", move || {
            native_fixture(&path, "new-account", "new-session")
        })
        .await;
        assert_eq!(manager.get_valid_token().await.unwrap(), "new-access");
        let current = crate::grok_auth::read_login(&manager.grok_auth_path())
            .unwrap()
            .unwrap();
        assert_eq!(current.account_id, "new-account");
        assert_eq!(current.refresh_token, "new-session");
        assert_eq!(
            manager.accounts.read().await["native-account"].refresh_token,
            "rotated-refresh"
        );
        server.abort();
    }

    #[tokio::test]
    async fn native_rotation_survives_managed_storage_failure() {
        let dir = tempfile::tempdir().unwrap();
        let manager = XaiOAuthManager::new(dir.path().into());
        native_fixture(
            &manager.grok_auth_path(),
            "native-account",
            "native-refresh",
        );
        let store = manager.storage_path.clone();
        let (server, _) = mock_refresh(&manager, "native-account", move || {
            fs::create_dir(&store).unwrap()
        })
        .await;
        assert!(manager.get_valid_token().await.is_err());
        assert_eq!(
            crate::grok_auth::read_login(&manager.grok_auth_path())
                .unwrap()
                .unwrap()
                .refresh_token,
            "rotated-refresh"
        );
        server.abort();
    }

    #[tokio::test]
    async fn managed_refresh_recovers_same_native_account_rotation() {
        let dir = tempfile::tempdir().unwrap();
        let manager = XaiOAuthManager::new(dir.path().into());
        manager
            .add_account_internal(
                "native-account".into(),
                None,
                "stale-refresh".into(),
                None,
                None,
            )
            .await
            .unwrap();
        native_fixture(
            &manager.grok_auth_path(),
            "native-account",
            "native-refresh",
        );
        let (server, _) = mock_refresh(&manager, "native-account", || {}).await;
        assert_eq!(
            manager
                .get_valid_token_for_account("native-account")
                .await
                .unwrap(),
            "new-access"
        );
        assert_eq!(
            manager.accounts.read().await["native-account"].refresh_token,
            "rotated-refresh"
        );
        assert_eq!(
            crate::grok_auth::read_login(&manager.grok_auth_path())
                .unwrap()
                .unwrap()
                .refresh_token,
            "rotated-refresh"
        );
        server.abort();
    }

    #[tokio::test]
    async fn managed_token_wins_over_stale_native_session() {
        let dir = tempfile::tempdir().unwrap();
        let manager = XaiOAuthManager::new(dir.path().into());
        manager
            .add_account_internal(
                "native-account".into(),
                None,
                "native-refresh".into(),
                None,
                None,
            )
            .await
            .unwrap();
        native_fixture(
            &manager.grok_auth_path(),
            "native-account",
            "obsolete-native-refresh",
        );
        let (server, calls) = mock_refresh(&manager, "native-account", || {}).await;
        assert_eq!(
            manager
                .get_valid_token_for_account("native-account")
                .await
                .unwrap(),
            "new-access"
        );
        assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 1);
        assert_eq!(
            manager.accounts.read().await["native-account"].refresh_token,
            "rotated-refresh"
        );
        assert_eq!(
            crate::grok_auth::read_login(&manager.grok_auth_path())
                .unwrap()
                .unwrap()
                .refresh_token,
            "obsolete-native-refresh"
        );
        server.abort();
    }

    #[tokio::test]
    async fn bound_reauth_recovers_only_a_fresh_native_login_for_the_same_account() {
        let dir = tempfile::tempdir().unwrap();
        let manager = XaiOAuthManager::new(dir.path().into());
        manager
            .add_account_internal("bound".into(), None, "stale-refresh".into(), None, None)
            .await
            .unwrap();
        let (server, calls) = mock_refresh(&manager, "bound", || {}).await;
        assert!(matches!(
            manager.get_valid_token_for_account("bound").await,
            Err(XaiOAuthError::ReauthRequired(_))
        ));
        assert!(manager.accounts.read().await["bound"].requires_reauth);
        native_fixture(&manager.grok_auth_path(), "other", "native-refresh");
        assert!(matches!(
            manager.get_valid_token_for_account("bound").await,
            Err(XaiOAuthError::ReauthRequired(_))
        ));
        native_fixture(&manager.grok_auth_path(), "bound", "stale-refresh");
        assert!(matches!(
            manager.get_valid_token_for_account("bound").await,
            Err(XaiOAuthError::ReauthRequired(_))
        ));
        assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 1);
        native_fixture(&manager.grok_auth_path(), "bound", "native-refresh");
        assert_eq!(
            manager.get_valid_token_for_account("bound").await.unwrap(),
            "new-access"
        );
        let reloaded = XaiOAuthManager::new(dir.path().into());
        let accounts = reloaded.accounts.read().await;
        assert!(!accounts["bound"].requires_reauth);
        assert_eq!(accounts["bound"].refresh_token, "rotated-refresh");
        assert_eq!(
            crate::grok_auth::read_login(&manager.grok_auth_path())
                .unwrap()
                .unwrap()
                .account_id,
            "bound"
        );
        server.abort();
    }

    #[tokio::test]
    async fn rejected_native_session_is_not_retried_by_bound_or_default_selection() {
        let dir = tempfile::tempdir().unwrap();
        let manager = XaiOAuthManager::new(dir.path().into());
        manager
            .add_account_internal("bound".into(), None, "stale-refresh".into(), None, None)
            .await
            .unwrap();
        native_fixture(&manager.grok_auth_path(), "bound", "stale-native-refresh");
        let (server, calls) = mock_refresh(&manager, "bound", || {}).await;
        assert!(matches!(
            manager.get_valid_token_for_account("bound").await,
            Err(XaiOAuthError::ReauthRequired(_))
        ));
        assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 2);
        for _ in 0..2 {
            assert!(matches!(
                manager.get_valid_token_for_account("bound").await,
                Err(XaiOAuthError::ReauthRequired(_))
            ));
            assert!(matches!(
                manager.get_valid_token().await,
                Err(XaiOAuthError::ReauthRequired(_))
            ));
        }
        assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 2);
        let reloaded = XaiOAuthManager::new(dir.path().into());
        assert_eq!(
            reloaded.accounts.read().await["bound"].refresh_token,
            "stale-refresh"
        );
        assert!(matches!(
            reloaded.get_valid_token().await,
            Err(XaiOAuthError::ReauthRequired(_))
        ));
        native_fixture(&manager.grok_auth_path(), "bound", "native-refresh");
        assert_eq!(
            manager.get_valid_token_for_account("bound").await.unwrap(),
            "new-access"
        );
        assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 3);
        server.abort();
    }

    #[tokio::test]
    async fn empty_store_remembers_rejected_native_session_across_workers_without_adopting_it() {
        let dir = tempfile::tempdir().unwrap();
        let manager = XaiOAuthManager::new(dir.path().into());
        native_fixture(
            &manager.grok_auth_path(),
            "native-only",
            "stale-native-refresh",
        );
        let (server, calls) = mock_refresh(&manager, "new-identity", || {}).await;
        for _ in 0..2 {
            assert!(matches!(
                manager.get_valid_token().await,
                Err(XaiOAuthError::ReauthRequired(_))
            ));
        }
        assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 1);
        assert!(manager.list_accounts().await.is_empty());
        let stored = fs::read_to_string(&manager.storage_path).unwrap();
        assert!(!stored.contains("stale-native-refresh"));
        assert!(!stored.contains("old-access"));
        let reloaded = XaiOAuthManager::new(dir.path().into());
        *reloaded.discovered_endpoints.write().await =
            manager.discovered_endpoints.read().await.clone();
        assert!(matches!(
            reloaded.get_valid_token().await,
            Err(XaiOAuthError::ReauthRequired(_))
        ));
        assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 1);
        assert!(reloaded.list_accounts().await.is_empty());
        // An identity change is a different session, even if its token bytes match.
        native_fixture(
            &reloaded.grok_auth_path(),
            "new-identity",
            "stale-native-refresh",
        );
        assert!(matches!(
            reloaded.get_valid_token().await,
            Err(XaiOAuthError::ReauthRequired(_))
        ));
        assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 2);
        native_fixture(&reloaded.grok_auth_path(), "new-identity", "native-refresh");
        assert_eq!(reloaded.get_valid_token().await.unwrap(), "new-access");
        assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 3);
        assert_eq!(
            reloaded.accounts.read().await["new-identity"].refresh_token,
            "rotated-refresh"
        );
        server.abort();
    }

    #[tokio::test]
    async fn native_refresh_identity_requires_matching_subject_on_every_adoption_path() {
        let target = "native-account";
        let matching = unsigned_jwt(&serde_json::json!({"sub":target}));
        let other = unsigned_jwt(&serde_json::json!({"sub":"other-account"}));
        let missing = unsigned_jwt(&serde_json::json!({"email":"fake@example.test"}));
        let empty = unsigned_jwt(&serde_json::json!({"sub":"  "}));
        let responses = [
            serde_json::json!({"access_token":"opaque"}),
            serde_json::json!({"access_token":matching.trim_end_matches('.')}),
            serde_json::json!({"access_token":missing}),
            serde_json::json!({"access_token":empty}),
            serde_json::json!({"access_token":other}),
            serde_json::json!({"access_token":"opaque", "id_token":other}),
            serde_json::json!({"access_token":matching, "id_token":other}),
            serde_json::json!({"access_token":other, "id_token":matching}),
            serde_json::json!({"access_token":unsigned_jwt(&serde_json::json!({"sub":"other-account","email":{"unexpected":"profile"}})), "id_token":matching}),
            serde_json::json!({"access_token":unsigned_jwt(&serde_json::json!({"sub":" native-account "}))}),
        ];
        for route in ["initial", "bound-repair", "native-recovery"] {
            for response in &responses {
                let dir = tempfile::tempdir().unwrap();
                let manager = XaiOAuthManager::new(dir.path().into());
                if route != "initial" {
                    manager
                        .add_account_internal(
                            target.into(),
                            None,
                            "managed-verified".into(),
                            None,
                            None,
                        )
                        .await
                        .unwrap();
                    if route == "bound-repair" {
                        manager.mark_reauth_required(target).await.unwrap();
                    }
                }
                native_fixture(&manager.grok_auth_path(), target, "unverified-native");
                let before = fs::read(manager.grok_auth_path()).unwrap();
                let mut response = response.clone();
                response["refresh_token"] = serde_json::json!("unverified-rotation");
                let (server, calls) = mock_refresh_reply(&manager, move |refresh, _| {
                    if refresh == "managed-verified" {
                        return (
                            axum::http::StatusCode::BAD_REQUEST,
                            serde_json::json!({"error":"invalid_grant"}),
                        );
                    }
                    assert_eq!(refresh, "unverified-native");
                    (axum::http::StatusCode::OK, response.clone())
                })
                .await;
                let result = if route == "initial" {
                    manager.get_valid_token().await
                } else {
                    manager.get_valid_token_for_account(target).await
                };
                assert!(
                    matches!(result, Err(XaiOAuthError::TokenFetchFailed(_))),
                    "route={route}"
                );
                assert_eq!(
                    fs::read(manager.grok_auth_path()).unwrap(),
                    before,
                    "route={route}"
                );
                assert!(!manager.access_tokens.read().await.contains_key(target));
                let accounts = manager.accounts.read().await.clone();
                if route == "initial" {
                    assert!(accounts.is_empty());
                } else {
                    assert_eq!(accounts.len(), 1);
                    assert_eq!(accounts[target].refresh_token, "managed-verified");
                    assert!(accounts[target].requires_reauth);
                }
                let requests = calls.load(std::sync::atomic::Ordering::SeqCst);
                assert_eq!(requests, if route == "native-recovery" { 2 } else { 1 });
                let reloaded = XaiOAuthManager::new(dir.path().into());
                *reloaded.discovered_endpoints.write().await =
                    manager.discovered_endpoints.read().await.clone();
                assert!(matches!(
                    reloaded.get_valid_token().await,
                    Err(XaiOAuthError::ReauthRequired(_))
                ));
                if route != "initial" {
                    assert!(matches!(
                        reloaded.get_valid_token_for_account(target).await,
                        Err(XaiOAuthError::ReauthRequired(_))
                    ));
                }
                assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), requests);
                let stored = fs::read_to_string(&manager.storage_path).unwrap();
                assert!(!stored.contains("unverified-native"));
                assert!(!stored.contains("unverified-rotation"));
                server.abort();
            }
        }
    }

    #[tokio::test]
    async fn native_refresh_identity_accepts_access_jwt_without_id_token() {
        let dir = tempfile::tempdir().unwrap();
        let manager = XaiOAuthManager::new(dir.path().into());
        native_fixture(
            &manager.grok_auth_path(),
            "native-account",
            "native-refresh",
        );
        let access = unsigned_jwt(&serde_json::json!({"sub":"native-account"}));
        let reply_access = access.clone();
        let (server, calls) = mock_refresh_reply(&manager, move |refresh, _| {
            assert_eq!(refresh, "native-refresh");
            (axum::http::StatusCode::OK, serde_json::json!({"access_token":reply_access,"refresh_token":"rotated","expires_in":3600}))
        }).await;
        assert_eq!(manager.get_valid_token().await.unwrap(), access);
        assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 1);
        assert_eq!(
            manager.accounts.read().await["native-account"].refresh_token,
            "rotated"
        );
        assert_eq!(
            crate::grok_auth::read_login(&manager.grok_auth_path())
                .unwrap()
                .unwrap()
                .refresh_token,
            "rotated"
        );
        server.abort();
    }

    #[tokio::test]
    async fn managed_refresh_identity_allows_opaque_tokens_without_trusting_native_file() {
        for mode in [
            "malformed",
            "incomplete",
            "corrupted-during-refresh",
            "unwritable-native-path",
        ] {
            let dir = tempfile::tempdir().unwrap();
            let manager = XaiOAuthManager::new(dir.path().into());
            manager
                .add_account_internal(
                    "managed".into(),
                    None,
                    "managed-verified".into(),
                    None,
                    None,
                )
                .await
                .unwrap();
            let path = manager.grok_auth_path();
            let expected = if mode == "incomplete" {
                serde_json::json!({format!("https://auth.x.ai::{XAI_CLIENT_ID}"): {"user_id":"managed"}}).to_string().into_bytes()
            } else {
                b"{invalid-native-json".to_vec()
            };
            if matches!(mode, "corrupted-during-refresh" | "unwritable-native-path") {
                native_fixture(&path, "managed", "managed-verified");
            } else {
                fs::write(&path, &expected).unwrap();
            }
            let during = mode == "corrupted-during-refresh";
            let unwritable = mode == "unwritable-native-path";
            let overwrite = expected.clone();
            let (server, calls) = mock_refresh_reply(&manager, move |refresh, _| {
                assert_eq!(refresh, "managed-verified");
                if during { fs::write(&path, &overwrite).unwrap(); }
                if unwritable { fs::remove_file(&path).unwrap(); fs::create_dir(&path).unwrap(); }
                (axum::http::StatusCode::OK, serde_json::json!({"access_token":"opaque-managed-access","refresh_token":"verified-rotation","expires_in":3600}))
            }).await;
            assert_eq!(
                manager
                    .get_valid_token_for_account("managed")
                    .await
                    .unwrap(),
                "opaque-managed-access"
            );
            if unwritable {
                assert!(
                    manager.grok_auth_path().is_dir(),
                    "unwritable native path must remain untouched"
                );
            } else {
                assert_eq!(fs::read(manager.grok_auth_path()).unwrap(), expected);
            }
            assert_eq!(
                manager.accounts.read().await["managed"].refresh_token,
                "verified-rotation"
            );
            assert!(!manager.accounts.read().await["managed"].requires_reauth);
            assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 1);
            server.abort();
        }
    }

    #[tokio::test]
    async fn managed_refresh_identity_checks_present_subjects_even_without_native_login() {
        for tokens in [
            serde_json::json!({"access_token":unsigned_jwt(&serde_json::json!({"sub":"other"}))}),
            serde_json::json!({"access_token":unsigned_jwt(&serde_json::json!({"sub":"managed"})),"id_token":unsigned_jwt(&serde_json::json!({"sub":"other"}))}),
            serde_json::json!({"access_token":unsigned_jwt(&serde_json::json!({"sub":"other","email":{"unexpected":"profile"}})),"id_token":unsigned_jwt(&serde_json::json!({"sub":"managed"}))}),
            serde_json::json!({"access_token":unsigned_jwt(&serde_json::json!({"sub":" managed "}))}),
        ] {
            let dir = tempfile::tempdir().unwrap();
            let manager = XaiOAuthManager::new(dir.path().into());
            manager
                .add_account_internal(
                    "managed".into(),
                    None,
                    "managed-verified".into(),
                    None,
                    None,
                )
                .await
                .unwrap();
            let (server, _) = mock_refresh_reply(&manager, move |_, _| {
                (axum::http::StatusCode::OK, tokens.clone())
            })
            .await;
            assert!(matches!(
                manager.get_valid_token_for_account("managed").await,
                Err(XaiOAuthError::TokenFetchFailed(_))
            ));
            assert_eq!(
                manager.accounts.read().await["managed"].refresh_token,
                "managed-verified"
            );
            assert!(manager.access_tokens.read().await.is_empty());
            server.abort();
        }
    }

    #[tokio::test]
    async fn native_refresh_identity_recovery_freezes_its_own_snapshot_before_network() {
        let dir = tempfile::tempdir().unwrap();
        let manager = XaiOAuthManager::new(dir.path().into());
        manager
            .add_account_internal("bound".into(), None, "managed-old".into(), None, None)
            .await
            .unwrap();
        let path = manager.grok_auth_path();
        native_fixture(&path, "bound", "native-old");
        let access = unsigned_jwt(&serde_json::json!({"sub":"bound"}));
        let reply_access = access.clone();
        let (server, calls) = mock_refresh_reply(&manager, move |refresh, index| {
            if index == 1 {
                assert_eq!(refresh, "managed-old");
                // Grok rotates during the managed request, before the native
                // recovery candidate is selected.
                native_fixture(&path, "bound", "native-fresh");
                return (axum::http::StatusCode::BAD_REQUEST, serde_json::json!({"error":"invalid_grant"}));
            }
            assert_eq!(refresh, "native-fresh");
            // A different login arrives after the native recovery request starts.
            native_fixture(&path, "new-login", "new-session");
            (axum::http::StatusCode::OK, serde_json::json!({"access_token":reply_access,"refresh_token":"bound-rotation","expires_in":3600}))
        }).await;
        assert_eq!(
            manager.get_valid_token_for_account("bound").await.unwrap(),
            access
        );
        assert_eq!(calls.load(std::sync::atomic::Ordering::SeqCst), 2);
        let native = crate::grok_auth::read_login(&manager.grok_auth_path())
            .unwrap()
            .unwrap();
        assert_eq!(native.account_id, "new-login");
        assert_eq!(native.refresh_token, "new-session");
        let accounts = manager.accounts.read().await;
        assert_eq!(accounts.len(), 1);
        assert_eq!(accounts["bound"].refresh_token, "bound-rotation");
        assert!(!accounts["bound"].requires_reauth);
        server.abort();
    }

    #[test]
    fn native_refresh_identity_errors_follow_selected_language() {
        use crate::i18n::{use_test_language, Language};
        for (language, missing, mismatch) in [
            (
                Language::English,
                "no verifiable account identity",
                "identity does not match",
            ),
            (Language::Chinese, "缺少可验证的账号身份", "账号身份不匹配"),
        ] {
            let _language = use_test_language(language);
            let mut response = OAuthTokenResponse {
                access_token: "opaque".into(),
                refresh_token: None,
                id_token: None,
                expires_in: None,
            };
            let message = XaiOAuthManager::validate_refresh_identity("bound", &response, true)
                .unwrap_err()
                .to_string();
            assert!(message.contains(missing));
            assert!(message.contains("grok login"));
            assert!(XaiOAuthManager::validate_refresh_identity("bound", &response, false).is_ok());
            response.id_token = Some(unsigned_jwt(&serde_json::json!({"sub":"other"})));
            let message = XaiOAuthManager::validate_refresh_identity("bound", &response, true)
                .unwrap_err()
                .to_string();
            assert!(message.contains(mismatch));
            assert!(message.contains("cc-switch-tui auth xai login"));
        }
    }

    fn unsigned_jwt(payload: &serde_json::Value) -> String {
        let header = URL_SAFE_NO_PAD.encode(br#"{"alg":"none"}"#);
        let payload = URL_SAFE_NO_PAD.encode(serde_json::to_vec(payload).unwrap());
        format!("{header}.{payload}.")
    }

    #[tokio::test]
    async fn xai_workers_reload_logins_rotations_and_removals_from_other_instances() {
        let dir = tempfile::tempdir().unwrap();
        let claude = XaiOAuthManager::new(dir.path().into());
        let codex = XaiOAuthManager::new(dir.path().into());
        claude
            .add_account_internal("a".into(), Some("a".into()), "rt-a".into(), None, None)
            .await
            .unwrap();
        assert_eq!(codex.default_account_id().await.as_deref(), Some("a"));
        codex
            .add_account_internal("b".into(), Some("b".into()), "rt-b".into(), None, None)
            .await
            .unwrap();
        assert_eq!(claude.list_accounts().await.len(), 2);
        claude.set_default_account("b").await.unwrap();
        assert_eq!(codex.default_account_id().await.as_deref(), Some("b"));
        codex.remove_account("a").await.unwrap();
        assert_eq!(claude.list_accounts().await.len(), 1);
        codex.clear_auth().await.unwrap();
        assert!(claude.default_account_id().await.is_none());
    }

    #[tokio::test]
    async fn rotation_by_another_worker_keeps_this_workers_valid_cached_token() {
        let dir = tempfile::tempdir().unwrap();
        let claude = XaiOAuthManager::new(dir.path().into());
        let codex = XaiOAuthManager::new(dir.path().into());
        let valid = CachedAccessToken {
            token: "at-claude".into(),
            expires_at_ms: chrono::Utc::now().timestamp_millis() + 3_600_000,
        };
        claude
            .add_account_internal("a".into(), None, "rt-1".into(), None, Some(valid))
            .await
            .unwrap();
        // 另一个 worker 刷新后写入了新的 refresh token。
        codex
            .add_account_internal("a".into(), None, "rt-2".into(), None, None)
            .await
            .unwrap();
        // 不触发网络刷新，直接返回仍然有效的缓存 token。
        assert_eq!(claude.get_valid_token().await.unwrap(), "at-claude");
        codex.remove_account("a").await.unwrap();
        assert!(claude.get_valid_token().await.is_err());
    }

    #[test]
    fn identity_requires_nonempty_sub() {
        let tokens = OAuthTokenResponse {
            access_token: "opaque".to_string(),
            refresh_token: Some("refresh".to_string()),
            id_token: Some(unsigned_jwt(&serde_json::json!({"email":"a@b.c"}))),
            expires_in: Some(3_600),
        };
        assert!(extract_identity_from_tokens(&tokens).is_none());
    }

    #[test]
    fn identity_uses_sub_without_shared_fallback_id() {
        let tokens = OAuthTokenResponse {
            access_token: "opaque".to_string(),
            refresh_token: Some("refresh".to_string()),
            id_token: Some(unsigned_jwt(
                &serde_json::json!({"sub":"user-123","email":"a@b.c"}),
            )),
            expires_in: Some(3_600),
        };
        assert_eq!(
            extract_identity_from_tokens(&tokens),
            Some(("user-123".to_string(), Some("a@b.c".to_string())))
        );
    }

    #[test]
    fn oauth_error_never_embeds_upstream_body() {
        let value = serde_json::json!({
            "error": "invalid_grant<script>",
            "error_description": "refresh_token=super-secret"
        });
        let message = format_oauth_error(reqwest::StatusCode::BAD_REQUEST, &value);
        assert_eq!(message, "HTTP 400 Bad Request (invalid_grantscript)");
        assert!(!message.contains("super-secret"));
        assert!(!message.contains("refresh_token"));
    }

    #[test]
    fn malformed_token_response_never_embeds_upstream_values() {
        let result = parse_token_response(serde_json::json!({
            "access_token": ["upstream-secret"],
            "refresh_token": "another-secret",
            "expires_in": "refresh_token=third-secret"
        }));
        let error = result.unwrap_err().to_string();
        assert_eq!(error, "Parse error: Invalid OAuth token response fields");
        assert!(!error.contains("secret"));
        assert!(validate_access_token("  ").is_err());
    }

    #[test]
    fn refresh_auth_status_is_classified_before_body_parsing() {
        assert!(refresh_response_requires_reauth(
            reqwest::StatusCode::UNAUTHORIZED,
            true,
        ));
        assert!(refresh_response_requires_reauth(
            reqwest::StatusCode::FORBIDDEN,
            true,
        ));
        assert!(refresh_response_requires_reauth(
            reqwest::StatusCode::BAD_REQUEST,
            true,
        ));
        assert!(!refresh_response_requires_reauth(
            reqwest::StatusCode::BAD_REQUEST,
            false,
        ));
        assert!(!refresh_response_requires_reauth(
            reqwest::StatusCode::TOO_MANY_REQUESTS,
            true,
        ));
        assert!(!refresh_response_requires_reauth(
            reqwest::StatusCode::INTERNAL_SERVER_ERROR,
            true,
        ));
    }

    #[test]
    fn fallback_default_skips_accounts_requiring_reauth() {
        let mut accounts = HashMap::new();
        accounts.insert(
            "invalid".to_string(),
            XaiAccountData {
                account_id: "invalid".to_string(),
                login: None,
                refresh_token: "r1".to_string(),
                authenticated_at: 20,
                requires_reauth: true,
                adopted: false,
            },
        );
        accounts.insert(
            "valid".to_string(),
            XaiAccountData {
                account_id: "valid".to_string(),
                login: None,
                refresh_token: "r2".to_string(),
                authenticated_at: 10,
                requires_reauth: false,
                adopted: false,
            },
        );
        assert_eq!(
            XaiOAuthManager::fallback_default_account_id(&accounts),
            Some("valid".to_string())
        );
    }

    #[test]
    fn discovery_endpoints_must_stay_on_xai_origin() {
        assert!(validate_xai_endpoint("https://auth.x.ai/oauth2/token").is_ok());
        assert!(validate_xai_endpoint("http://auth.x.ai/oauth2/token").is_err());
        assert!(validate_xai_endpoint("https://auth.x.ai:8443/oauth2/token").is_err());
        assert!(validate_xai_endpoint("https://user@auth.x.ai/oauth2/token").is_err());
        assert!(validate_xai_endpoint("https://attacker.example/token").is_err());
    }

    #[tokio::test]
    async fn sweep_token_lookup_waits_for_store_mutation() {
        let directory = tempfile::tempdir().unwrap();
        let manager = Arc::new(XaiOAuthManager::new(directory.path().to_path_buf()));
        manager
            .add_account_internal(
                "account".into(),
                None,
                "refresh".into(),
                None,
                Some(CachedAccessToken {
                    token: "cached-access".into(),
                    expires_at_ms: chrono::Utc::now().timestamp_millis() + 3_600_000,
                }),
            )
            .await
            .unwrap();
        let mutation = manager.mutation_lock.lock().await;
        let reader = Arc::clone(&manager);
        let mut task =
            tokio::spawn(async move { reader.get_valid_token_for_account("account").await });
        let blocked = tokio::time::timeout(std::time::Duration::from_millis(100), &mut task)
            .await
            .is_err();
        drop(mutation);
        assert!(
            blocked,
            "token lookup published a store snapshot during an account mutation"
        );
        assert_eq!(task.await.unwrap().unwrap(), "cached-access");
    }

    #[tokio::test]
    async fn account_store_round_trips_and_persists_reauth_state() {
        let data_dir = tempfile::tempdir().unwrap();
        let manager = XaiOAuthManager::new(data_dir.path().to_path_buf());
        manager
            .add_account_internal(
                "account-one".to_string(),
                Some("one@example.com".to_string()),
                "refresh-one".to_string(),
                None,
                None,
            )
            .await
            .unwrap();
        manager
            .add_account_internal(
                "account-two".to_string(),
                Some("two@example.com".to_string()),
                "refresh-two".to_string(),
                None,
                None,
            )
            .await
            .unwrap();
        manager.set_default_account("account-one").await.unwrap();

        let reloaded = XaiOAuthManager::new(data_dir.path().to_path_buf());
        assert_eq!(reloaded.list_accounts().await.len(), 2);
        assert_eq!(
            reloaded.default_account_id().await.as_deref(),
            Some("account-one")
        );

        reloaded.mark_reauth_required("account-one").await.unwrap();
        let after_reauth = XaiOAuthManager::new(data_dir.path().to_path_buf());
        assert_eq!(
            after_reauth.default_account_id().await.as_deref(),
            Some("account-two")
        );
        assert!(after_reauth
            .list_accounts()
            .await
            .iter()
            .find(|account| account.id == "account-one")
            .is_some_and(|account| account.requires_reauth));

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(data_dir.path().join("xai_oauth_auth.json"))
                .unwrap()
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(mode, 0o600);
        }
    }

    #[tokio::test]
    async fn failed_persistence_does_not_commit_account_in_memory() {
        let data_dir = tempfile::tempdir().unwrap();
        let blocker = data_dir.path().join("not-a-directory");
        fs::write(&blocker, b"block").unwrap();
        let manager = XaiOAuthManager::new(blocker);

        let result = manager
            .add_account_internal(
                "account-one".to_string(),
                None,
                "refresh-one".to_string(),
                None,
                None,
            )
            .await;
        assert!(matches!(result, Err(XaiOAuthError::IoError(_))));
        assert!(manager.list_accounts().await.is_empty());
    }

    #[tokio::test]
    async fn cached_token_cannot_bypass_account_state() {
        let data_dir = tempfile::tempdir().unwrap();
        let manager = XaiOAuthManager::new(data_dir.path().to_path_buf());
        let cached_token = CachedAccessToken {
            token: "cached-access-token".to_string(),
            expires_at_ms: chrono::Utc::now().timestamp_millis() + 3_600_000,
        };

        manager
            .access_tokens
            .write()
            .await
            .insert("missing-account".to_string(), cached_token.clone());
        assert!(matches!(
            manager.get_valid_token_for_account("missing-account").await,
            Err(XaiOAuthError::AccountNotFound(_))
        ));

        manager
            .add_account_internal(
                "reauth-account".to_string(),
                None,
                "refresh-token".to_string(),
                None,
                None,
            )
            .await
            .unwrap();
        manager
            .mark_reauth_required("reauth-account")
            .await
            .unwrap();
        manager
            .access_tokens
            .write()
            .await
            .insert("reauth-account".to_string(), cached_token);
        assert!(matches!(
            manager.get_valid_token_for_account("reauth-account").await,
            Err(XaiOAuthError::ReauthRequired(_))
        ));
    }

    #[tokio::test]
    async fn refresh_commit_cannot_restore_removed_or_replaced_account() {
        let data_dir = tempfile::tempdir().unwrap();
        let manager = XaiOAuthManager::new(data_dir.path().to_path_buf());
        manager
            .add_account_internal(
                "account-one".to_string(),
                None,
                "old-refresh-token".to_string(),
                None,
                None,
            )
            .await
            .unwrap();
        manager.remove_account("account-one").await.unwrap();

        let removed_result = manager
            .commit_refreshed_tokens(
                "account-one",
                "old-refresh-token",
                OAuthTokenResponse {
                    access_token: "stale-access-token".to_string(),
                    refresh_token: None,
                    id_token: None,
                    expires_in: Some(3_600),
                },
            )
            .await;
        assert!(matches!(
            removed_result,
            Err(XaiOAuthError::AccountNotFound(_))
        ));
        assert!(!manager
            .access_tokens
            .read()
            .await
            .contains_key("account-one"));

        manager
            .add_account_internal(
                "account-one".to_string(),
                None,
                "new-refresh-token".to_string(),
                None,
                None,
            )
            .await
            .unwrap();
        let replaced_result = manager
            .commit_refreshed_tokens(
                "account-one",
                "old-refresh-token",
                OAuthTokenResponse {
                    access_token: "stale-access-token".to_string(),
                    refresh_token: Some("stale-rotated-token".to_string()),
                    id_token: None,
                    expires_in: Some(3_600),
                },
            )
            .await;
        assert!(matches!(
            replaced_result,
            Err(XaiOAuthError::TokenFetchFailed(_))
        ));
        assert!(!manager
            .access_tokens
            .read()
            .await
            .contains_key("account-one"));
        assert_eq!(
            manager
                .accounts
                .read()
                .await
                .get("account-one")
                .map(|account| account.refresh_token.as_str()),
            Some("new-refresh-token")
        );
    }

    #[tokio::test]
    async fn cancelled_pending_login_cannot_restore_account_or_cache() {
        let data_dir = tempfile::tempdir().unwrap();
        let manager = XaiOAuthManager::new(data_dir.path().to_path_buf());
        let result = manager
            .add_account_internal(
                "account-one".to_string(),
                None,
                "refresh-token".to_string(),
                Some("cancelled-device-code"),
                Some(CachedAccessToken {
                    token: "access-token".to_string(),
                    expires_at_ms: chrono::Utc::now().timestamp_millis() + 3_600_000,
                }),
            )
            .await;

        assert!(matches!(result, Err(XaiOAuthError::TokenFetchFailed(_))));
        assert!(manager.list_accounts().await.is_empty());
        assert!(manager.access_tokens.read().await.is_empty());
        assert!(!data_dir.path().join("xai_oauth_auth.json").exists());
    }
}
