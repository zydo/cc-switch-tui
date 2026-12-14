use crate::proxy::providers::codex_oauth_auth::CodexOAuthError;
use crate::services::CodexOAuthService;

const AUTH_PROVIDER_CODEX_OAUTH: &str = "codex_oauth";
const AUTH_PROVIDER_XAI_OAUTH: &str = "xai_oauth";
const AUTH_PROVIDER_AGY_OAUTH: &str = "agy_oauth";

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq, Eq)]
pub struct ManagedAuthAccount {
    pub id: String,
    pub provider: String,
    pub login: String,
    pub avatar_url: Option<String>,
    pub authenticated_at: i64,
    pub is_default: bool,
    #[serde(default)]
    pub reauth_required: bool,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq, Eq)]
pub struct ManagedAuthStatus {
    pub provider: String,
    pub authenticated: bool,
    pub default_account_id: Option<String>,
    pub migration_error: Option<String>,
    pub accounts: Vec<ManagedAuthAccount>,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq, Eq)]
pub struct ManagedAuthDeviceCodeResponse {
    pub provider: String,
    pub device_code: String,
    pub user_code: String,
    pub verification_uri: String,
    pub expires_in: u64,
    pub interval: u64,
}

fn ensure_auth_provider(auth_provider: &str) -> Result<&'static str, String> {
    match auth_provider {
        AUTH_PROVIDER_CODEX_OAUTH => Ok(AUTH_PROVIDER_CODEX_OAUTH),
        AUTH_PROVIDER_XAI_OAUTH => Ok(AUTH_PROVIDER_XAI_OAUTH),
        AUTH_PROVIDER_AGY_OAUTH => Ok(AUTH_PROVIDER_AGY_OAUTH),
        _ => Err(format!("Unsupported auth provider: {auth_provider}")),
    }
}

fn map_xai_account(
    provider: &str,
    account: crate::proxy::providers::xai_oauth_auth::XaiOAuthAccount,
    default_account_id: Option<&str>,
) -> ManagedAuthAccount {
    ManagedAuthAccount {
        is_default: default_account_id == Some(account.id.as_str()),
        id: account.id,
        provider: provider.to_string(),
        login: account.login,
        avatar_url: account.avatar_url,
        authenticated_at: account.authenticated_at,
        reauth_required: account.requires_reauth,
    }
}

fn map_xai_device_code_response(
    provider: &str,
    response: crate::proxy::providers::xai_oauth_auth::XaiDeviceCodeResponse,
) -> ManagedAuthDeviceCodeResponse {
    ManagedAuthDeviceCodeResponse {
        provider: provider.to_string(),
        device_code: response.device_code,
        user_code: response.user_code,
        verification_uri: response.verification_uri,
        expires_in: response.expires_in,
        interval: response.interval,
    }
}

fn map_account(
    provider: &str,
    account: crate::proxy::providers::codex_oauth_auth::ManagedAuthAccount,
    default_account_id: Option<&str>,
) -> ManagedAuthAccount {
    ManagedAuthAccount {
        is_default: default_account_id == Some(account.id.as_str()),
        id: account.id,
        provider: provider.to_string(),
        login: account.login,
        avatar_url: account.avatar_url,
        authenticated_at: account.authenticated_at,
        reauth_required: account.reauth_required,
    }
}

fn map_device_code_response(
    provider: &str,
    response: crate::proxy::providers::codex_oauth_auth::ManagedAuthDeviceCodeResponse,
) -> ManagedAuthDeviceCodeResponse {
    ManagedAuthDeviceCodeResponse {
        provider: provider.to_string(),
        device_code: response.device_code,
        user_code: response.user_code,
        verification_uri: response.verification_uri,
        expires_in: response.expires_in,
        interval: response.interval,
    }
}

fn map_agy_account(
    account: crate::services::agy_account::AgyAccount,
    current: Option<&str>,
) -> ManagedAuthAccount {
    ManagedAuthAccount {
        provider: AUTH_PROVIDER_AGY_OAUTH.into(),
        login: account.label(),
        is_default: current == Some(account.id.as_str()),
        id: account.id,
        avatar_url: None,
        authenticated_at: account.authenticated_at,
        reauth_required: account.requires_reauth,
    }
}

#[derive(Clone)]
pub struct LoginResponse(pub String);
impl std::fmt::Debug for LoginResponse {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("LoginResponse([REDACTED])")
    }
}

pub struct AuthService;

impl AuthService {
    pub async fn submit_agy_login(flow_id: &str, response: &str) -> Result<(), String> {
        crate::services::agy_account::AgyAccountManager::shared()
            .submit_paste(flow_id, response)
            .await
            .map_err(|e| e.to_string())
    }
    pub async fn import_agy_current() -> Result<ManagedAuthAccount, String> {
        let manager = crate::services::agy_account::AgyAccountManager::shared();
        let account = manager.import_current().await.map_err(|e| e.to_string())?;
        let id = account.id.clone();
        Ok(map_agy_account(account, Some(&id)))
    }
    pub async fn cancel_agy_login(flow_id: &str) {
        crate::services::agy_account::AgyAccountManager::shared()
            .cancel_login(flow_id)
            .await;
    }

    pub async fn start_login(auth_provider: &str) -> Result<ManagedAuthDeviceCodeResponse, String> {
        Self::start_login_for_account(auth_provider, None).await
    }

    pub async fn start_login_for_account(
        auth_provider: &str,
        account_id: Option<&str>,
    ) -> Result<ManagedAuthDeviceCodeResponse, String> {
        let auth_provider = ensure_auth_provider(auth_provider)?;
        match auth_provider {
            AUTH_PROVIDER_AGY_OAUTH => {
                let bin=crate::agy_config::real_agy_bin().ok_or(crate::t!("Install Antigravity CLI (agy) to sign in; use import-current for an existing Desktop login", "请安装 Antigravity CLI (agy) 以登录；已有桌面端登录可使用 import-current 收录"))?;
                let flow = crate::services::agy_account::AgyAccountManager::shared()
                    .start_login_acp(&bin)
                    .await
                    .map_err(|e| e.to_string())?;
                Ok(ManagedAuthDeviceCodeResponse {
                    provider: auth_provider.into(),
                    device_code: flow.flow_id,
                    user_code: String::new(),
                    verification_uri: flow.auth_url.unwrap_or_default(),
                    expires_in: flow.expires_in,
                    interval: 2,
                })
            }

            AUTH_PROVIDER_CODEX_OAUTH => CodexOAuthService::start_device_flow(account_id)
                .await
                .map(|response| map_device_code_response(auth_provider, response))
                .map_err(|error| error.to_string()),
            AUTH_PROVIDER_XAI_OAUTH => {
                crate::proxy::providers::xai_oauth_auth::XaiOAuthManager::shared()
                    .start_device_flow()
                    .await
                    .map(|response| map_xai_device_code_response(auth_provider, response))
                    .map_err(|error| error.to_string())
            }
            _ => unreachable!(),
        }
    }

    pub async fn poll_for_account(
        auth_provider: &str,
        device_code: &str,
    ) -> Result<Option<ManagedAuthAccount>, String> {
        let auth_provider = ensure_auth_provider(auth_provider)?;
        match auth_provider {
            AUTH_PROVIDER_AGY_OAUTH => {
                let manager=crate::services::agy_account::AgyAccountManager::shared();
                let account=manager.poll_login(device_code).await.map_err(|e|e.to_string())?;
                let current=manager.current_account_id().await;
                Ok(account.map(|a|map_agy_account(a,current.as_deref())))
            },

            AUTH_PROVIDER_CODEX_OAUTH => match CodexOAuthService::poll_for_token(device_code).await
            {
                Ok(account) => {
                    let default_account_id =
                        CodexOAuthService::get_status().await.default_account_id;
                    Ok(account.map(|account| {
                        map_account(auth_provider, account, default_account_id.as_deref())
                    }))
                }
                Err(CodexOAuthError::AuthorizationPending) => Ok(None),
                Err(CodexOAuthError::DuplicateAccount) => Err(
                    "This account is already added. Reauthenticate the existing account instead."
                        .to_string(),
                ),
                Err(error) => Err(error.to_string()),
            },
            AUTH_PROVIDER_XAI_OAUTH => {
                match crate::proxy::providers::xai_oauth_auth::XaiOAuthManager::shared()
                    .poll_for_token(device_code)
                    .await
                {
                    Ok(account) => {
                        let default_account_id = crate::proxy::providers::xai_oauth_auth::XaiOAuthManager::shared()
                            .default_account_id()
                            .await;
                        Ok(account.map(|account| {
                            map_xai_account(auth_provider, account, default_account_id.as_deref())
                        }))
                    }
                    Err(
                        crate::proxy::providers::xai_oauth_auth::XaiOAuthError::AuthorizationPending,
                    ) => Ok(None),
                    Err(error) => Err(error.to_string()),
                }
            }
            _ => unreachable!(),
        }
    }

    pub async fn list_accounts(auth_provider: &str) -> Result<Vec<ManagedAuthAccount>, String> {
        let auth_provider = ensure_auth_provider(auth_provider)?;
        match auth_provider {
            AUTH_PROVIDER_AGY_OAUTH => {
                let status = crate::services::agy_account::AgyAccountManager::shared()
                    .status()
                    .await
                    .map_err(|e| e.to_string())?;
                Ok(status
                    .accounts
                    .into_iter()
                    .map(|a| map_agy_account(a, status.current_account_id.as_deref()))
                    .collect())
            }

            AUTH_PROVIDER_CODEX_OAUTH => {
                let status = CodexOAuthService::get_status().await;
                let default_account_id = status.default_account_id.clone();
                Ok(status
                    .accounts
                    .into_iter()
                    .map(|account| {
                        map_account(auth_provider, account, default_account_id.as_deref())
                    })
                    .collect())
            }
            AUTH_PROVIDER_XAI_OAUTH => {
                let manager = crate::proxy::providers::xai_oauth_auth::XaiOAuthManager::shared();
                let default_account_id = manager.default_account_id().await;
                Ok(manager
                    .list_accounts()
                    .await
                    .into_iter()
                    .map(|account| {
                        map_xai_account(auth_provider, account, default_account_id.as_deref())
                    })
                    .collect())
            }
            _ => unreachable!(),
        }
    }

    pub async fn get_status(auth_provider: &str) -> Result<ManagedAuthStatus, String> {
        let auth_provider = ensure_auth_provider(auth_provider)?;
        match auth_provider {
            AUTH_PROVIDER_AGY_OAUTH => {
                let status = crate::services::agy_account::AgyAccountManager::shared()
                    .status()
                    .await
                    .map_err(|e| e.to_string())?;
                Ok(ManagedAuthStatus {
                    provider: auth_provider.into(),
                    authenticated: status.current_account_id.is_some(),
                    default_account_id: status.current_account_id.clone(),
                    migration_error: None,
                    accounts: status
                        .accounts
                        .into_iter()
                        .map(|a| map_agy_account(a, status.current_account_id.as_deref()))
                        .collect(),
                })
            }

            AUTH_PROVIDER_CODEX_OAUTH => {
                let status = CodexOAuthService::get_status().await;
                let default_account_id = status.default_account_id.clone();
                Ok(ManagedAuthStatus {
                    provider: auth_provider.to_string(),
                    authenticated: status.authenticated,
                    default_account_id: default_account_id.clone(),
                    migration_error: None,
                    accounts: status
                        .accounts
                        .into_iter()
                        .map(|account| {
                            map_account(auth_provider, account, default_account_id.as_deref())
                        })
                        .collect(),
                })
            }
            AUTH_PROVIDER_XAI_OAUTH => {
                let manager = crate::proxy::providers::xai_oauth_auth::XaiOAuthManager::shared();
                let default_account_id = manager.default_account_id().await;
                let accounts = manager.list_accounts().await;
                Ok(ManagedAuthStatus {
                    provider: auth_provider.to_string(),
                    authenticated: default_account_id.is_some(),
                    default_account_id: default_account_id.clone(),
                    // 存储损坏 ≠ 未登录：显式呈现，避免误导用户重新登录。
                    migration_error: manager.store_load_error().await,
                    accounts: accounts
                        .into_iter()
                        .map(|account| {
                            map_xai_account(auth_provider, account, default_account_id.as_deref())
                        })
                        .collect(),
                })
            }
            _ => unreachable!(),
        }
    }

    fn unbind_removed_accounts(auth_provider: &str, account_ids: &[String]) -> Result<(), String> {
        if account_ids.is_empty() {
            return Ok(());
        }
        crate::Database::init()
            .and_then(|db| db.unbind_managed_accounts(auth_provider, account_ids))
            .map(|_| ())
            .map_err(|error| {
                crate::t!(
                    format!("Accounts were removed, but unbinding providers failed; edit the provider to choose an account again: {error}"),
                    format!("账号已删除，但供应商解绑失败；请编辑供应商重新选择账号: {error}")
                )
            })
    }

    fn unbind_all_managed_providers(auth_provider: &str) -> Result<(), String> {
        crate::Database::init()
            .and_then(|db| db.unbind_managed_providers(auth_provider))
            .map(|_| ())
            .map_err(|error| {
                crate::t!(
                    format!("Logged out, but unbinding providers failed; edit the provider to choose an account again: {error}"),
                    format!("已退出登录，但供应商解绑失败；请编辑供应商重新选择账号: {error}")
                )
            })
    }

    pub async fn remove_account(auth_provider: &str, account_id: &str) -> Result<(), String> {
        let auth_provider = ensure_auth_provider(auth_provider)?;
        match auth_provider {
            AUTH_PROVIDER_AGY_OAUTH => {
                let manager = crate::services::agy_account::AgyAccountManager::shared();
                if let Err(error) = manager.remove(account_id).await {
                    // A provider can outlive its account after a store reset or
                    // an import. Treat an already-missing account as removed so
                    // the stale binding is still cleared.
                    let still_present = manager
                        .list()
                        .await
                        .map(|accounts| accounts.iter().any(|account| account.id == account_id))
                        .unwrap_or(true);
                    if still_present {
                        return Err(error.to_string());
                    }
                }
                Self::unbind_removed_accounts(auth_provider, &[account_id.to_string()])
            }

            AUTH_PROVIDER_CODEX_OAUTH => {
                match CodexOAuthService::remove_account(account_id).await {
                    Ok(()) => Ok(()),
                    Err(
                        crate::proxy::providers::codex_oauth_auth::CodexOAuthError::AccountNotFound(
                            _,
                        ),
                    ) => {
                        crate::services::codex_oauth_models::forget_catalog(account_id);
                        Self::unbind_removed_accounts(auth_provider, &[account_id.to_string()])
                    }
                    Err(error) => Err(error.to_string()),
                }
            }
            AUTH_PROVIDER_XAI_OAUTH => {
                let manager = crate::proxy::providers::xai_oauth_auth::XaiOAuthManager::shared();
                match manager.remove_account(account_id).await {
                    Ok(()) => {}
                    Err(
                        crate::proxy::providers::xai_oauth_auth::XaiOAuthError::AccountNotFound(_),
                    ) => {}
                    Err(error) => return Err(error.to_string()),
                }
                Self::unbind_removed_accounts(auth_provider, &[account_id.to_string()])
            }
            _ => unreachable!(),
        }
    }

    pub async fn set_default_account(auth_provider: &str, account_id: &str) -> Result<(), String> {
        let auth_provider = ensure_auth_provider(auth_provider)?;
        match auth_provider {
            AUTH_PROVIDER_AGY_OAUTH => crate::services::agy_account::AgyAccountManager::shared()
                .switch_to(account_id)
                .await
                .map_err(|e| e.to_string()),

            AUTH_PROVIDER_CODEX_OAUTH => CodexOAuthService::set_default_account(account_id)
                .await
                .map_err(|error| error.to_string()),
            AUTH_PROVIDER_XAI_OAUTH => {
                crate::proxy::providers::xai_oauth_auth::XaiOAuthManager::shared()
                    .set_default_account(account_id)
                    .await
                    .map_err(|error| error.to_string())
            }
            _ => unreachable!(),
        }
    }

    pub async fn get_quota(
        auth_provider: &str,
        account_id: Option<&str>,
    ) -> Result<crate::services::subscription::SubscriptionQuota, String> {
        let auth_provider = ensure_auth_provider(auth_provider)?;
        match auth_provider {
            AUTH_PROVIDER_AGY_OAUTH => {
                let unavailable = || {
                    crate::services::subscription::SubscriptionQuota::unavailable("agy",crate::t!(
                    "No cached quota is available for this account. A live check requires this account to be active in Antigravity and its native credentials to be readable.",
                    "此账号没有缓存的额度数据；实时查询要求该账号当前在 Antigravity 中使用，且原生凭据可读取。"
                ).into())
                };
                let manager = crate::services::agy_account::AgyAccountManager::shared();
                let current = manager.current_account_id().await;
                let target = account_id.map(str::to_owned).or(current.clone());
                if target != current {
                    return Ok(match target {
                        Some(id) => manager.last_quota(&id).await.unwrap_or_else(unavailable),
                        None => unavailable(),
                    });
                }
                let quota = crate::services::subscription_agy::get_agy_subscription_quota().await?;
                if manager.current_account_id().await != current {
                    return Ok(match target {
                        Some(id) => manager.last_quota(&id).await.unwrap_or_else(unavailable),
                        None => unavailable(),
                    });
                }
                if quota.success {
                    if let Some(id) = target {
                        manager.record_quota(&id, &quota).await;
                    }
                }
                Ok(quota)
            }

            AUTH_PROVIDER_CODEX_OAUTH => Ok(CodexOAuthService::get_quota(account_id).await),
            AUTH_PROVIDER_XAI_OAUTH => {
                let manager = crate::proxy::providers::xai_oauth_auth::XaiOAuthManager::shared();
                let token = match account_id {
                    Some(id) => manager.get_valid_token_for_account(id).await,
                    None => manager.get_valid_token().await,
                }
                .map_err(|error| format!("xAI OAuth authentication failed: {error}"))?;
                crate::services::subscription_grok::query_grok_quota(
                    &token,
                    AUTH_PROVIDER_XAI_OAUTH,
                    "Sign in again with `cc-switch-tui auth xai login`.",
                )
                .await
            }
            _ => unreachable!(),
        }
    }

    pub async fn reset_quota(
        auth_provider: &str,
        account_id: Option<&str>,
        credit_id: Option<&str>,
    ) -> Result<crate::services::subscription::CodexResetConsumeResult, String> {
        let auth_provider = ensure_auth_provider(auth_provider)?;
        match auth_provider {
            AUTH_PROVIDER_CODEX_OAUTH => {
                CodexOAuthService::reset_quota(account_id, credit_id).await
            }
            _ => unreachable!(),
        }
    }

    pub async fn logout(auth_provider: &str) -> Result<(), String> {
        let auth_provider = ensure_auth_provider(auth_provider)?;
        match auth_provider {
            AUTH_PROVIDER_AGY_OAUTH => {
                crate::services::agy_account::AgyAccountManager::shared()
                    .remove_all()
                    .await
                    .map_err(|e| e.to_string())?;
                Self::unbind_all_managed_providers(auth_provider)
            }

            AUTH_PROVIDER_CODEX_OAUTH => CodexOAuthService::clear_auth()
                .await
                .map_err(|error| error.to_string()),
            AUTH_PROVIDER_XAI_OAUTH => {
                crate::proxy::providers::xai_oauth_auth::XaiOAuthManager::shared()
                    .clear_auth()
                    .await
                    .map_err(|error| error.to_string())?;
                Self::unbind_all_managed_providers(auth_provider)
            }
            _ => unreachable!(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::lock_test_home_and_settings;

    #[tokio::test]
    #[expect(
        clippy::await_holding_lock,
        reason = "test serializes global auth manager state"
    )]
    async fn auth_status_marks_default_account() {
        let _lock = lock_test_home_and_settings();
        let _manager = CodexOAuthService::test_manager_with_account(
            "acc-123",
            "rt-1",
            Some("a@example.com"),
            Some("at-1"),
            None,
        )
        .await
        .expect("seed first account");
        CodexOAuthService::seed_account_for_tests(
            "acc-456",
            "rt-2",
            Some("b@example.com"),
            Some("at-2"),
            None,
        )
        .await
        .expect("seed second account");
        AuthService::set_default_account("codex_oauth", "acc-456")
            .await
            .expect("set default account");

        let status = AuthService::get_status("codex_oauth")
            .await
            .expect("get auth status");

        assert_eq!(status.provider, "codex_oauth");
        assert!(status.authenticated);
        assert_eq!(status.default_account_id.as_deref(), Some("acc-456"));
        assert_eq!(status.accounts.len(), 2);
        assert_eq!(status.accounts[0].id, "acc-456");
        assert!(status.accounts[0].is_default);
        assert!(!status.accounts[1].is_default);
    }

    fn seed_agy_account_store(account_id: &str) {
        let dir = crate::config::get_app_config_dir().join("auth/agy");
        std::fs::create_dir_all(&dir).expect("create agy auth dir");
        let mut accounts = serde_json::Map::new();
        accounts.insert(
            account_id.to_string(),
            serde_json::json!({
                "sub": account_id,
                "email": "agy@example.test",
                "credential": {},
                "authenticated_at": 0
            }),
        );
        std::fs::write(
            dir.join("agy_accounts.json"),
            serde_json::to_vec(&serde_json::json!({
                "version": 1,
                "accounts": accounts
            }))
            .expect("serialize agy store"),
        )
        .expect("write agy store");
    }

    fn seed_bound_provider(
        db: &crate::Database,
        app: &str,
        provider_id: &str,
        auth_provider: &str,
        account_id: &str,
    ) {
        let mut provider = crate::provider::Provider::with_id(
            provider_id.to_string(),
            provider_id.to_string(),
            serde_json::json!({}),
            None,
        );
        provider.meta = Some(crate::provider::ProviderMeta {
            provider_type: Some(auth_provider.to_string()),
            auth_binding: Some(crate::provider::AuthBinding {
                source: crate::provider::AuthBindingSource::ManagedAccount,
                auth_provider: Some(auth_provider.to_string()),
                account_id: Some(account_id.to_string()),
            }),
            ..Default::default()
        });
        db.save_provider(app, &provider)
            .expect("save bound provider");
    }

    fn assert_provider_unbound(app: &str, provider_id: &str) {
        let stored = crate::Database::init()
            .expect("reopen database")
            .get_provider_by_id(provider_id, app)
            .expect("load provider")
            .expect("provider exists");
        assert!(
            stored.meta.expect("provider meta").auth_binding.is_none(),
            "removing an account must unbind its providers"
        );
    }

    #[tokio::test]
    async fn removing_an_agy_account_unbinds_bound_providers() {
        let temp = tempfile::tempdir().expect("create temp home");
        let _env = crate::test_support::TestEnvGuard::isolated(temp.path());
        seed_agy_account_store("agy-acc");
        let db = crate::Database::init().expect("init database");
        seed_bound_provider(&db, "agy", "agy-card", "agy_oauth", "agy-acc");

        AuthService::remove_account("agy_oauth", "agy-acc")
            .await
            .expect("remove agy account");

        assert_provider_unbound("agy", "agy-card");
    }

    #[tokio::test]
    async fn logging_out_agy_unbinds_bound_providers() {
        let temp = tempfile::tempdir().expect("create temp home");
        let _env = crate::test_support::TestEnvGuard::isolated(temp.path());
        seed_agy_account_store("agy-acc");
        let db = crate::Database::init().expect("init database");
        seed_bound_provider(&db, "agy", "agy-card", "agy_oauth", "agy-acc");

        AuthService::logout("agy_oauth").await.expect("log out agy");

        assert_provider_unbound("agy", "agy-card");
    }

    #[tokio::test]
    async fn removing_an_absent_agy_account_still_unbinds_providers() {
        let temp = tempfile::tempdir().expect("create temp home");
        let _env = crate::test_support::TestEnvGuard::isolated(temp.path());
        let db = crate::Database::init().expect("init database");
        seed_bound_provider(&db, "agy", "agy-card", "agy_oauth", "missing-acc");

        AuthService::remove_account("agy_oauth", "missing-acc")
            .await
            .expect("an account that is already gone counts as removed");

        assert_provider_unbound("agy", "agy-card");
    }

    #[tokio::test]
    async fn logging_out_agy_unbinds_an_absent_provider() {
        let temp = tempfile::tempdir().expect("create temp home");
        let _env = crate::test_support::TestEnvGuard::isolated(temp.path());
        let db = crate::Database::init().expect("init database");
        seed_bound_provider(&db, "agy", "agy-card", "agy_oauth", "missing-acc");

        AuthService::logout("agy_oauth").await.expect("log out agy");

        assert_provider_unbound("agy", "agy-card");
    }

    #[tokio::test]
    async fn logging_out_codex_keeps_the_account_on_its_subscription_card() {
        let temp = tempfile::tempdir().expect("create temp home");
        let _env = crate::test_support::TestEnvGuard::isolated(temp.path());
        let _manager = CodexOAuthService::test_empty_manager()
            .await
            .expect("empty codex manager");
        let db = crate::Database::init().expect("init database");
        seed_bound_provider(&db, "grokbuild", "codex-card", "codex_oauth", "missing-acc");

        AuthService::logout("codex_oauth")
            .await
            .expect("log out codex");

        // The card is that account; it is hidden while signed out.
        let stored = crate::Database::init()
            .expect("reopen database")
            .get_provider_by_id("codex-card", "grokbuild")
            .expect("load provider")
            .expect("provider exists");
        assert!(stored.meta.expect("provider meta").auth_binding.is_some());
    }
}
