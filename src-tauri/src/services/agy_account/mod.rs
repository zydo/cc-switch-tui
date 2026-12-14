//! Antigravity CLI 的官方账号：在 CC Switch 里加号、切号。
//!
//! agy 只有一份全局登录，存在系统钥匙串里（见 `keychain`）。CC Switch 自己存每个账号的整份
//! 登录数据（`agy_accounts.json`，0600，不随云同步），切换就是把目标账号那份写进钥匙串，
//! agy 下次启动就是这个号。账号按 id_token 的 `sub` 区分（邮箱可能相同前缀，名字可改）；
//! agy 1.5 起钥匙串里没有 id_token，按 refresh token / 邮箱对回已收录的号（见 `read_live`）。
//!
//! 几条规矩：
//! - 加号、切号前先把钥匙串里现在那份收回来：是已收录的号就更新它（agy 续期后写回的新
//!   access token）；没收录的号（没见过的、用户删过的、认不出格式的）整条暂存到
//!   `agy-login-stash.json`，不收进账号表——用户没点「收录」就不进授权中心，切走也不会丢。
//! - 查看状态、查额度只刷新已收录的号：钥匙串里没收录过的登录不自动收进账号表（不会
//!   自己冒出来，与其他应用默认不读取一致），由用户在授权中心点「收录当前账号」显式
//!   收进来（`import_current`）。
//! - 从 CC Switch 删账号只删自己的副本，永远不动钥匙串（不替 agy 登出）。
//! - 不自动换号：额度用完、请求出错都不切，切换只由用户触发。
//! - 不发任何网络请求，不用 agy 的身份：不用 agy 的 OAuth 客户端登录或续期，也不拿 agy 的令牌
//!   去问 Google。加号通过 `agy acp --login` 的原生 Google 流程登录，完成后收录原生账号；
//!   认账号只解本地的 id_token / 邮箱；令牌由 agy 自己续期（Google 不轮换 refresh token，
//!   副本里过期的 access token 切过去后 agy 会自己换新）。
//! - 额度只问 agy 自己的 `/usage`，所以只查得到 agy 当前登着的号；查到的按账号记下
//!   （`last_quota`），切走的号显示切走前最后一次查到的。

pub mod acp_login;
pub(crate) mod activation;
pub mod identity;
pub mod keychain;
mod stash;

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::sync::Mutex;

use crate::error::AppError;
use crate::services::subscription::SubscriptionQuota;
use keychain::AgyLoginStore;

const STORE_FILENAME: &str = "agy_accounts.json";
const STASH_FILENAME: &str = "agy-login-stash.json";
/// 在 agy 里登录最多等这么久，过了就当放弃。
const LOGIN_TIMEOUT: Duration = Duration::from_secs(10 * 60);

#[derive(Debug, Clone, Serialize, Deserialize)]
struct AccountData {
    sub: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    email: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    picture: Option<String>,
    /// agy 钥匙串里那份 JSON 原样保存（以后 agy 新增的字段也跟着走）
    credential: Value,
    authenticated_at: i64,
    #[serde(default)]
    requires_reauth: bool,
    /// agy 登着这个号时最后一次查到的额度（`/usage`），切走后照样显示
    #[serde(default, skip_serializing_if = "Option::is_none")]
    last_quota: Option<SubscriptionQuota>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct StoreFile {
    #[serde(default)]
    version: u32,
    #[serde(default)]
    accounts: BTreeMap<String, AccountData>,
    /// 用户在 CC Switch 里删掉、但 agy 还登着的号：查看状态时不再自动收回来。
    /// 切走它时照样收录（切换绝不弄丢登录），收录后就从这里去掉。
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    dismissed: Vec<String>,
    /// 已删账号的 `sub -> email`（不含令牌）：agy 1.5 钥匙串里不再带 `id_token`，
    /// 只有 `id_token_email`；留着邮箱才能在不发网的情况下认出钥匙串里还是这个被删掉的号，
    /// 切走时也能按原 `sub` 收回。
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    dismissed_emails: BTreeMap<String, String>,
    /// 写钥匙串前落盘；只有核验、回退文件同步和桌面缓存清理都完成后才清除。
    /// 失败后即使钥匙串已是目标账号，重试（含重启后）也不能直接当成成功。
    #[serde(default)]
    switch_incomplete: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct AgyAccount {
    pub id: String,
    pub email: Option<String>,
    pub name: Option<String>,
    pub picture: Option<String>,
    pub authenticated_at: i64,
    pub requires_reauth: bool,
}

impl AgyAccount {
    /// 界面上显示的名字：邮箱 > 名字 > `Google (<sub 前 6 位>)`。
    pub fn label(&self) -> String {
        self.email
            .clone()
            .or_else(|| self.name.clone())
            .unwrap_or_else(|| {
                let short: String = self.id.chars().take(6).collect();
                format!("Google ({short})")
            })
    }
}

impl From<&AccountData> for AgyAccount {
    fn from(data: &AccountData) -> Self {
        Self {
            id: data.sub.clone(),
            email: data.email.clone(),
            name: data.name.clone(),
            picture: data.picture.clone(),
            authenticated_at: data.authenticated_at,
            requires_reauth: data.requires_reauth,
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct AgyAccountStatus {
    pub accounts: Vec<AgyAccount>,
    /// agy 当前登录的是哪个已收录的号；没登录、读不到钥匙串、或钥匙串里的登录没收录时为 `None`
    pub current_account_id: Option<String>,
    /// 这个平台能不能切号（macOS、Windows 和 Linux）。
    pub supported: bool,
    /// 钥匙串里现在的登录没收录进账号表时给出它的显示名。状态读取不自动收录（不认识的
    /// 号不会自己冒出来），界面凭它提示用户点「收录当前账号」。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub uncollected_login: Option<String>,
}

#[derive(Debug)]
pub struct LoginStart {
    pub flow_id: String,
    pub expires_in: u64,
    /// `agy acp --login` 返回的 Google OAuth 链接。
    pub auth_url: Option<String>,
}

/// 一次「添加账号」：后台跑 `agy acp --login`，等用户粘贴回调后子进程写回钥匙串并退出。
struct PendingLogin {
    _native_lease: Arc<std::fs::File>,
    deadline: Instant,
    acp: acp_login::RunningAcpLogin,
}

impl PendingLogin {
    async fn cancel_and_wait(&self) {
        self.acp.cancel_and_wait().await;
    }
}

/// 钥匙串里当前那份登录，解出来认得是谁时带上身份。
enum LiveLogin {
    None,
    Known {
        credential: Value,
        claims: identity::IdentityClaims,
    },
    /// 读得到但解不开或认不出账号
    Unrecognized(String),
}

pub struct AgyAccountManager {
    data_dir: PathBuf,
    login: Arc<dyn AgyLoginStore>,
    desktop_user_data_dir: Option<PathBuf>,
    /// 账号表；同时充当所有改动（含写钥匙串）的互斥锁
    store: Mutex<StoreFile>,
    pending: Mutex<HashMap<String, PendingLogin>>,
    /// 串行化登录启动、收尾与切号，覆盖 ACP 等待链接但尚未登记 pending 的阶段。
    login_transition: Mutex<()>,
}

impl AgyAccountManager {
    fn registry() -> &'static std::sync::Mutex<HashMap<PathBuf, Arc<Self>>> {
        static MANAGERS: std::sync::OnceLock<
            std::sync::Mutex<HashMap<PathBuf, Arc<AgyAccountManager>>>,
        > = std::sync::OnceLock::new();
        MANAGERS.get_or_init(Default::default)
    }

    pub fn shared() -> Arc<Self> {
        let path = crate::config::get_app_config_dir().join("auth/agy");
        Self::registry()
            .lock_recover()
            .entry(path.clone())
            .or_insert_with(|| Arc::new(Self::new(path)))
            .clone()
    }

    #[cfg(test)]
    pub(crate) fn install_shared_for_test(login: Arc<dyn AgyLoginStore>) -> Arc<Self> {
        let path = crate::config::get_app_config_dir().join("auth/agy");
        let manager = Arc::new(Self::with_login_store(path.clone(), login));
        Self::registry()
            .lock_recover()
            .insert(path, manager.clone());
        manager
    }

    /// Whether agy is signed in right now; `None` when that cannot be read.
    pub fn has_login(&self) -> Option<bool> {
        // Over SSH agy keeps its sign-in in a file instead of the keyring,
        // and removes the file on logout.
        if crate::agy_config::cli_token_path().is_file() {
            return Some(true);
        }
        if std::env::var_os("SSH_CONNECTION").is_some() || std::env::var_os("SSH_TTY").is_some() {
            return Some(false);
        }
        self.login.read().ok().map(|login| login.is_some())
    }

    pub fn new(data_dir: PathBuf) -> Self {
        let standalone_token = crate::config::get_home_dir()
            .join(".gemini")
            .join(keychain::STANDALONE_TOKEN_FILENAME);
        Self::with_parts(
            data_dir,
            Arc::new(keychain::AgyLogin::new(standalone_token)),
            keychain::default_desktop_user_data_dir(),
        )
    }

    #[cfg(test)]
    pub(crate) fn with_login_store(data_dir: PathBuf, login: Arc<dyn AgyLoginStore>) -> Self {
        Self::with_parts(data_dir, login, None)
    }

    fn with_parts(
        data_dir: PathBuf,
        login: Arc<dyn AgyLoginStore>,
        desktop_user_data_dir: Option<PathBuf>,
    ) -> Self {
        let path = data_dir.join(STORE_FILENAME);
        let store = load_account_store(&path, "AgyAccount");
        Self {
            data_dir,
            login,
            desktop_user_data_dir,
            store: Mutex::new(store),
            pending: Mutex::new(HashMap::new()),
            login_transition: Mutex::new(()),
        }
    }

    // ---------- 在 agy 里登录 ----------

    /// 结束所有进行中的登录子进程。ACP 登录从不清空钥匙串，不需要写回原登录。
    async fn cancel_pending(&self) {
        let entries: Vec<_> = self
            .pending
            .lock()
            .await
            .drain()
            .map(|(_, entry)| entry)
            .collect();
        for entry in entries {
            entry.cancel_and_wait().await;
        }
    }

    fn stash_live_before_acp_login(
        &self,
        store: &mut StoreFile,
        raw: Option<String>,
        live: LiveLogin,
    ) -> Result<(), AppError> {
        if let Some(raw_value) = raw {
            // 钥匙串里的登录不要因为开始 ACP 登录而自动收录进账号表：未收录或已删的号先暂存，
            // 避免用户没点「收录」就自己冒出来，后续被新登录覆盖也不会丢。
            let (_, changed) = self.refresh_or_stash(store, live, &raw_value)?;
            if changed {
                self.persist(store)?;
            }
        }
        Ok(())
    }

    /// 开始「添加账号」（ACP 应用内模式）：启动 `agy acp --login` 返回 Google 授权链接，
    /// 不清空钥匙串（仅先把当前未删除/不认识的登录收好，避免后续写入钥匙串丢登录）。
    pub async fn start_login_acp(&self, bin: &Path) -> Result<LoginStart, AppError> {
        self.explicit_new_login().await?;
        let _transition = self.login_transition.lock().await;
        if !keychain::supported() {
            return Err(keychain::unsupported_error());
        }
        let owned_lease = self
            .pending
            .lock()
            .await
            .values()
            .next()
            .map(|entry| entry._native_lease.clone());
        let native_lease = match owned_lease {
            Some(lease) => lease,
            None => self.acquire_native_lease().await?,
        };
        self.cancel_pending().await;
        {
            let (_file_guard, mut store) = self.lock_store().await?;
            let (raw, live) = self.read_live_with_raw(&store, true).await?;
            self.stash_live_before_acp_login(&mut store, raw, live)?;
        }
        let acp = acp_login::RunningAcpLogin::start(bin, &self.data_dir, LOGIN_TIMEOUT).await?;
        let auth_url = acp.auth_url.authorization_url.clone();
        let flow_id = uuid::Uuid::new_v4().to_string();
        self.pending.lock().await.insert(
            flow_id.clone(),
            PendingLogin {
                _native_lease: native_lease,
                deadline: Instant::now() + LOGIN_TIMEOUT,
                acp,
            },
        );
        Ok(LoginStart {
            flow_id,
            expires_in: LOGIN_TIMEOUT.as_secs(),
            auth_url: Some(auth_url),
        })
    }

    /// ACP 登录（`agy acp --login`）：把用户粘贴的授权码或回调 URL 写入子进程 stdin。
    pub async fn submit_paste(&self, flow_id: &str, input: &str) -> Result<(), AppError> {
        let paste_target = {
            let _transition = self.login_transition.lock().await;
            let mut pending = self.pending.lock().await;
            let Some(entry) = pending.get(flow_id) else {
                return Err(login_ended());
            };
            if Instant::now() >= entry.deadline {
                let expired = pending.remove(flow_id);
                drop(pending);
                if let Some(entry) = expired {
                    entry.cancel_and_wait().await;
                }
                return Err(login_ended());
            }
            entry.acp.paste_target()
        };
        paste_target.submit(input).await
    }

    /// 将认得出的实时登录收录、同步回退凭据与 Desktop scope 并完成收尾。
    async fn finalize_live_login(
        &self,
        store: &mut StoreFile,
        live: LiveLogin,
    ) -> Result<Option<AgyAccount>, AppError> {
        let (id, _) = absorb(store, live, true, true);
        let Some(id) = id else {
            return Ok(None);
        };
        self.forget_stashed(&id);
        let data = store
            .accounts
            .get(&id)
            .cloned()
            .ok_or_else(|| account_not_found(&id))?;
        // 登录确认也会更新 Desktop 的凭据与缓存；失败后允许切换当前号补齐。
        store.switch_incomplete = true;
        self.persist(store)?;
        let login = Arc::clone(&self.login);
        let credential = data.credential.clone();
        run_blocking(move || login.sync_fallback(&credential)).await?;
        self.finish_switch(store)?;
        Ok(Some(AgyAccount::from(&data)))
    }

    /// 等待 `agy acp --login` 完成退出后再校验钥匙串、收录并同步 Desktop scope；
    /// 子进程还在等待时返回 `Ok(None)`。
    pub async fn poll_login(&self, flow_id: &str) -> Result<Option<AgyAccount>, AppError> {
        let _transition = self.login_transition.lock().await;
        let _native_lease = self
            .pending
            .lock()
            .await
            .get(flow_id)
            .map(|entry| entry._native_lease.clone());
        enum PollAction {
            AcpPending,
            AcpClosed,
            AcpDone(acp_login::AcpLoginExit),
            Expired,
        }

        let action = {
            let mut pending = self.pending.lock().await;
            let Some(entry) = pending.get_mut(flow_id) else {
                return Err(login_ended());
            };
            if Instant::now() >= entry.deadline {
                if let Some(entry) = pending.remove(flow_id) {
                    entry.cancel_and_wait().await;
                }
                PollAction::Expired
            } else {
                match entry.acp.done.try_recv() {
                    Err(tokio::sync::oneshot::error::TryRecvError::Empty) => PollAction::AcpPending,
                    Err(tokio::sync::oneshot::error::TryRecvError::Closed) => {
                        pending.remove(flow_id);
                        PollAction::AcpClosed
                    }
                    Ok(exit) => {
                        pending.remove(flow_id);
                        PollAction::AcpDone(exit)
                    }
                }
            }
        };

        match action {
            PollAction::AcpPending => Ok(None),
            PollAction::Expired => Err(login_ended()),
            PollAction::AcpClosed => Err(AppError::localized(
                "agy.account.acp_interrupted",
                "Antigravity 登录被中断，请重试",
                "Antigravity sign-in was interrupted. Please try again.",
            )),
            PollAction::AcpDone(exit) => {
                if !exit.success {
                    return Err(AppError::Message(exit.message));
                }
                let (_file_guard, mut store) = self.lock_store().await?;
                match self.read_live(&store, true).await? {
                    live @ LiveLogin::Known { .. } => self
                        .finalize_live_login(&mut store, live)
                        .await?
                        .map(Some)
                        .ok_or_else(acp_keyring_missing),
                    _ => Err(acp_keyring_missing()),
                }
            }
        }
    }

    pub async fn cancel_login(&self, flow_id: &str) -> bool {
        let _transition = self.login_transition.lock().await;
        let removed = self.pending.lock().await.remove(flow_id);
        let Some(entry) = removed else {
            return false;
        };
        entry.cancel_and_wait().await;
        true
    }

    /// 退出时停止未完成的原生登录子进程。ACP 流程不主动清空现有登录。
    pub async fn abandon_pending_logins(&self) {
        let _transition = self.login_transition.lock().await;
        self.cancel_pending().await;
    }

    // ---------- 状态与切换 ----------

    /// 列出账号，并顺手把钥匙串里的最新登录收回来（agy 续期后的 access token、还没收录的号）。
    /// 查看账号。只刷新已收录的号：钥匙串里没收录过的登录不自动收进账号表（与其他应用
    /// 默认不读取一致），只报出它的名字，由用户点「收录当前账号」显式收进来。
    pub async fn status(&self) -> Result<AgyAccountStatus, AppError> {
        let (_file_guard, mut store) = self.lock_store().await?;
        let mut current = None;
        let mut uncollected = None;
        if keychain::supported() {
            match self.read_live(&store, false).await {
                Ok(live) => {
                    uncollected = uncollected_label(&store, &live);
                    let (id, changed) = absorb(&mut store, live, false, false);
                    current = id;
                    if changed {
                        self.persist(&store)?;
                    }
                }
                Err(error) => log::warn!("[AgyAccount] 读取 agy 当前登录失败: {error}"),
            }
        }
        Ok(AgyAccountStatus {
            accounts: sorted_accounts(&store),
            current_account_id: current,
            supported: keychain::supported(),
            uncollected_login: uncollected,
        })
    }

    /// 收录钥匙串里当前的登录（已收录的号就更新副本）。状态读取不自动收录没见过的号，
    /// 在 agy 或桌面端登录后由用户在这里显式收录；被删过的号也收回来（显式收录即用户要求）。
    pub async fn import_current(&self) -> Result<AgyAccount, AppError> {
        let _transition = self.login_transition.lock().await;
        let _lease = self.acquire_native_lease().await?;
        let accept_interrupted = match self.recover_activation_locked().await {
            Ok(()) => false,
            Err(error) if activation::needs_choice(&error) => true,
            Err(error) => return Err(error),
        };
        if !keychain::supported() {
            return Err(keychain::unsupported_error());
        }
        let (_file_guard, mut store) = self.lock_store().await?;
        let live = self.read_live(&store, false).await?;
        match &live {
            LiveLogin::None => return Err(not_logged_in()),
            LiveLogin::Unrecognized(raw) => {
                self.stash_unrecognized(raw)?;
                return Err(unrecognized_format());
            }
            LiveLogin::Known { .. } => {}
        }
        let (id, changed) = absorb(&mut store, live, true, true);
        if changed {
            self.persist(&store)?;
        }
        let id = id.ok_or_else(not_logged_in)?;
        self.forget_stashed(&id);
        let data = store
            .accounts
            .get(&id)
            .cloned()
            .ok_or_else(|| account_not_found(&id))?;
        if accept_interrupted {
            self.archive_activation()?;
        }
        Ok(AgyAccount::from(&data))
    }

    /// 把 agy 的全局登录换成这个账号。已经是它且没有未完成的切换时什么都不写。
    ///
    /// 切成功后丢掉进行中的「添加账号」：钥匙串已经换成切过去的号，轮询会把它误当成新登录。
    /// 开始加号时的原登录已收回（已收录的更新了副本，没收录的写进了 stash），钥匙串也不再是
    /// 空的，丢掉不会弄丢登录。ACP 必须在写入前停止；切换失败时保留 pending 的恢复记录，
    /// 取消或超时仍能写回原登录。
    pub async fn switch_to(&self, account_id: &str) -> Result<(), AppError> {
        let _transition = self.login_transition.lock().await;
        let owned_lease = self
            .pending
            .lock()
            .await
            .values()
            .next()
            .map(|entry| entry._native_lease.clone());
        let _native_lease = match owned_lease {
            Some(lease) => lease,
            None => self.acquire_native_lease().await?,
        };
        self.explicit_activation_locked(Some(account_id)).await?;
        self.switch_to_inner(account_id).await?;
        self.pending.lock().await.clear();
        Ok(())
    }

    async fn switch_to_inner(&self, account_id: &str) -> Result<(), AppError> {
        if !keychain::supported() {
            return Err(keychain::unsupported_error());
        }
        let (_file_guard, mut store) = self.lock_store().await?;
        let target = store
            .accounts
            .get(account_id)
            .cloned()
            .ok_or_else(|| account_not_found(account_id))?;
        if target.requires_reauth {
            return Err(AppError::localized(
                "agy.account.requires_reauth",
                "这个账号的登录已失效，请重新添加",
                "This account's sign-in has expired. Add it again.",
            ));
        }

        // 先校验目标，再等旧 ACP 完全退出，避免它在写入/核验/同步期间覆盖目标凭据。
        // 失败时仍保留终端登录的 restore；不能提前 drain 丢掉恢复原登录的机会。
        for entry in self.pending.lock().await.values() {
            entry.cancel_and_wait().await;
        }

        // 切走前先收回钥匙串里那份：已收录的号更新副本，没收录的（含用户删过的）只暂存，
        // 不收进账号表，也不会弄丢
        let (current, changed) = match self.read_live_with_raw(&store, true).await? {
            (Some(raw), live) => self.refresh_or_stash(&mut store, live, &raw)?,
            (None, _) => (None, false),
        };
        if changed {
            self.persist(&store)?;
        }
        let already_current = current.as_deref() == Some(account_id);
        if already_current {
            // read_live/absorb 已拿到当前凭据，重试时不能拿切换前的副本覆盖它。
            let credential = store.accounts[account_id].credential.clone();
            let login = Arc::clone(&self.login);
            run_blocking(move || login.sync_fallback(&credential)).await?;
            return self.finish_switch(&mut store);
        }

        store.switch_incomplete = true;
        self.persist(&store)?;
        let credential = target.credential;
        let expected = refresh_token_of(&credential).map(str::to_string);
        let login = Arc::clone(&self.login);
        let credential_for_write = credential.clone();
        run_blocking(move || login.write_credential(&credential_for_write)).await?;

        // 核验失败时只重读，避免再次覆盖 agy 可能已经更新过的登录。
        for _ in 0..2 {
            if let Ok(LiveLogin::Known { credential, .. }) = self.read_live(&store, false).await {
                let written = refresh_token_of(&credential);
                if written.is_some() && written == expected.as_deref() {
                    let login = Arc::clone(&self.login);
                    run_blocking(move || login.sync_fallback(&credential)).await?;
                    self.finish_switch(&mut store)?;
                    log::info!("[AgyAccount] 已切换 Antigravity 登录");
                    return Ok(());
                }
            }
        }
        Err(AppError::localized(
            "agy.account.write_verify_failed",
            "已写入钥匙串，但无法确认 agy 当前登录的账号。请先在授权中心检查当前登录，再重试。",
            "The keychain write completed, but agy's current account could not be verified. Check the current sign-in in Auth Center before retrying.",
        ))
    }

    /// 只删 CC Switch 里的副本。删的是 agy 正登着的号时记下来，免得查看状态时又被收回来。
    pub async fn remove(&self, account_id: &str) -> Result<(), AppError> {
        let (_file_guard, mut store) = self.lock_store().await?;
        let Some(removed) = store.accounts.remove(account_id) else {
            return Err(account_not_found(account_id));
        };
        if !store.dismissed.iter().any(|id| id == account_id) {
            store.dismissed.push(account_id.to_string());
        }
        if let Some(email) = removed.email.filter(|email| !email.is_empty()) {
            store.dismissed_emails.insert(account_id.to_string(), email);
        }
        self.persist(&store)
    }

    pub async fn remove_all(&self) -> Result<Vec<String>, AppError> {
        let (_file_guard, mut store) = self.lock_store().await?;
        let removed: Vec<String> = store.accounts.keys().cloned().collect();
        for (id, account) in std::mem::take(&mut store.accounts) {
            if !store.dismissed.contains(&id) {
                store.dismissed.push(id.clone());
            }
            if let Some(email) = account.email.filter(|email| !email.is_empty()) {
                store.dismissed_emails.insert(id, email);
            }
        }
        self.persist(&store)?;
        Ok(removed)
    }

    pub async fn list(&self) -> Result<Vec<AgyAccount>, AppError> {
        let (_file_guard, store) = self.lock_store().await?;
        Ok(sorted_accounts(&store))
    }

    // ---------- 额度 ----------

    /// agy 现在登着哪个已收录的号。只刷新已收录的号，不自动收录没见过的登录（不认识的
    /// 号不会自己冒出来）。没登录、读不到、格式不认识、没收录、或用户在 CC Switch 里
    /// 删过这个号时为 `None`。
    pub async fn current_account_id(&self) -> Option<String> {
        if !keychain::supported() {
            return None;
        }
        let (_file_guard, mut store) = self.lock_store().await.ok()?;
        let live = match self.read_live(&store, false).await {
            Ok(live) => live,
            Err(error) => {
                log::warn!("[AgyAccount] 读取 agy 当前登录失败: {error}");
                return None;
            }
        };
        let (id, changed) = absorb(&mut store, live, false, false);
        if changed {
            if let Err(error) = self.persist(&store) {
                log::warn!("[AgyAccount] 保存账号文件失败: {error}");
            }
        }
        id
    }

    /// 记下 agy 登着这个号时查到的额度。
    pub async fn record_quota(&self, account_id: &str, quota: &SubscriptionQuota) {
        let Ok((_file_guard, mut store)) = self.lock_store().await else {
            return;
        };
        let Some(account) = store.accounts.get_mut(account_id) else {
            return;
        };
        account.last_quota = Some(quota.clone());
        if let Err(error) = self.persist(&store) {
            log::warn!("[AgyAccount] 保存账号文件失败: {error}");
        }
    }

    /// 这个号最后一次查到的额度（可能是很久以前的，看 `queried_at`）。
    pub async fn last_quota(&self, account_id: &str) -> Option<SubscriptionQuota> {
        self.lock_store()
            .await
            .ok()?
            .1
            .accounts
            .get(account_id)?
            .last_quota
            .clone()
    }

    async fn acquire_native_lease(&self) -> Result<Arc<std::fs::File>, AppError> {
        run_blocking(crate::agy_config::lock_native_transition).await
    }

    async fn lock_store(
        &self,
    ) -> Result<(std::fs::File, tokio::sync::MutexGuard<'_, StoreFile>), AppError> {
        let mut store = self.store.lock().await;
        let path = self.data_dir.join(STORE_FILENAME);
        let lock_path = self.data_dir.join("agy-accounts.lock");
        let guard = run_blocking(move || {
            if let Some(parent) = lock_path.parent() {
                std::fs::create_dir_all(parent).map_err(|e| AppError::io(parent, e))?;
            }
            let mut options = std::fs::OpenOptions::new();
            options.create(true).truncate(false).read(true).write(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::OpenOptionsExt;
                options.mode(0o600);
            }
            let file = options
                .open(&lock_path)
                .map_err(|e| AppError::io(&lock_path, e))?;
            file.lock().map_err(|e| AppError::io(&lock_path, e))?;
            Ok(file)
        })
        .await?;
        *store = match std::fs::read(&path) {
            Ok(bytes) => serde_json::from_slice(&bytes).map_err(|_| {
                AppError::Config(
                    crate::t!(
                        "Antigravity account storage is invalid; the file was left unchanged",
                        "Antigravity 账号存储无效；文件未被改动"
                    )
                    .into(),
                )
            })?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => StoreFile::default(),
            Err(e) => return Err(AppError::io(&path, e)),
        };
        if store.version > 1 {
            return Err(AppError::Config(
                crate::t!(
                    "Antigravity account storage uses a newer version",
                    "Antigravity 账号存储使用了较新版本"
                )
                .into(),
            ));
        }
        Ok((guard, store))
    }

    // ---------- 内部 ----------

    /// 读钥匙串里 agy 当前的登录并认出是谁（只看本地数据，见 [`identify`]）。
    async fn read_live(
        &self,
        store: &StoreFile,
        allow_unlock: bool,
    ) -> Result<LiveLogin, AppError> {
        self.read_live_with_raw(store, allow_unlock)
            .await
            .map(|(_, live)| live)
    }

    async fn read_live_with_raw(
        &self,
        store: &StoreFile,
        allow_unlock: bool,
    ) -> Result<(Option<String>, LiveLogin), AppError> {
        let login = Arc::clone(&self.login);
        let raw = run_blocking(move || {
            if allow_unlock {
                login.read_for_switch()
            } else {
                login.read()
            }
        })
        .await?;
        let Some(raw) = raw else {
            return Ok((None, LiveLogin::None));
        };
        let decoded = keychain::decode(&raw).ok();
        // agy 1.5 `/logout` 后条目里只剩元信息（writer_id、auth_method），按未登录处理：
        // 不暂存进 stash，「添加账号」也不把它当原登录暂存、写回。
        if decoded.as_ref().is_some_and(is_logged_out_metadata) {
            return Ok((None, LiveLogin::None));
        }
        let Some(credential) = decoded.filter(|credential| refresh_token_of(credential).is_some())
        else {
            return Ok((Some(raw.clone()), LiveLogin::Unrecognized(raw)));
        };
        let live = match identify(store, &credential) {
            Some(claims) => LiveLogin::Known { credential, claims },
            None => LiveLogin::Unrecognized(raw.clone()),
        };
        Ok((Some(raw), live))
    }

    fn stash_unrecognized(&self, raw: &str) -> Result<(), AppError> {
        stash::put(
            &self.data_dir.join(STASH_FILENAME),
            stash::UNRECOGNIZED_KEY,
            raw,
        )
    }

    /// 钥匙串里的登录要被覆盖（切号、终端「添加账号」）前收回它：已收录的号更新副本；没收录的
    /// （没见过的、用户删过的、认不出格式的）原文写进暂存，不收进账号表。返回同 [`absorb`]。
    /// 暂存写不进去（文件坏了）时报错，调用方不能接着覆盖钥匙串。
    fn refresh_or_stash(
        &self,
        store: &mut StoreFile,
        live: LiveLogin,
        raw: &str,
    ) -> Result<(Option<String>, bool), AppError> {
        match &live {
            LiveLogin::Known { claims, .. } => {
                let key = claims.sub.as_deref().unwrap_or(stash::UNRECOGNIZED_KEY);
                if !store.accounts.contains_key(key) {
                    stash::put(&self.data_dir.join(STASH_FILENAME), key, raw)?;
                }
            }
            LiveLogin::Unrecognized(raw) => self.stash_unrecognized(raw)?,
            LiveLogin::None => {}
        }
        // 只刷新已收录的号；删过的号顺手补记邮箱（见 absorb）
        Ok(absorb(store, live, false, false))
    }

    /// 这个号正式收录了：暂存里它的那份登录用不上了。暂存读不出时只记日志，不挡收录。
    fn forget_stashed(&self, account_id: &str) {
        if let Err(error) = stash::forget(&self.data_dir.join(STASH_FILENAME), account_id) {
            log::warn!("[AgyAccount] 清理已收录账号的登录暂存失败: {error}");
        }
    }

    fn persist(&self, store: &StoreFile) -> Result<(), AppError> {
        let snapshot = StoreFile {
            version: 1,
            accounts: store.accounts.clone(),
            dismissed: store.dismissed.clone(),
            dismissed_emails: store.dismissed_emails.clone(),
            switch_incomplete: store.switch_incomplete,
        };
        let content = serde_json::to_vec_pretty(&snapshot)
            .map_err(|source| AppError::JsonSerialize { source })?;
        crate::config::atomic_write_private(&self.data_dir.join(STORE_FILENAME), &content)?;
        Ok(())
    }

    fn finish_switch(&self, store: &mut StoreFile) -> Result<(), AppError> {
        self.clear_desktop_credential_scope()?;
        store.switch_incomplete = false;
        if let Err(error) = self.persist(store) {
            store.switch_incomplete = true;
            return Err(error);
        }
        Ok(())
    }

    fn clear_desktop_credential_scope(&self) -> Result<(), AppError> {
        if let Some(dir) = &self.desktop_user_data_dir {
            keychain::clear_desktop_user_scope_in(dir)?;
        }
        Ok(())
    }
}

/// 把钥匙串里的登录并进账号表，返回它对应的账号 id 和表有没有变。
/// `import_unknown`：没收录的号也收进来，只在用户亲手要收这份登录时传 `true`（加号后轮询到的
/// 新登录、桌面端加号、手动收录）；查看状态、切号只传 `false`，只刷新已收录的号，没收录的
/// 不会自己冒出来（切号时由 [`AgyAccountManager::refresh_or_stash`] 暂存）。
/// `import_dismissed`：被用户删过的号也收回来（同样只在用户亲手收录时）。
fn absorb(
    store: &mut StoreFile,
    live: LiveLogin,
    import_unknown: bool,
    import_dismissed: bool,
) -> (Option<String>, bool) {
    let LiveLogin::Known { credential, claims } = live else {
        return (None, false);
    };
    let sub = claims.sub.clone().unwrap_or_default();
    if let Some(existing) = store.accounts.get_mut(&sub) {
        let mut changed = false;
        if existing.credential != credential {
            existing.credential = credential;
            existing.requires_reauth = false;
            changed = true;
        }
        // 续期后的 id_token 不带名字和头像，有新值才更新
        changed |= fill(&mut existing.email, claims.email);
        changed |= fill(&mut existing.name, claims.name);
        changed |= fill(&mut existing.picture, claims.picture);
        return (Some(sub), changed);
    }
    let dismissed = store.dismissed.contains(&sub);
    if dismissed && !import_dismissed {
        // 旧版删过的号只有 `dismissed` 里的 sub、没有邮箱：经 id_token 认出后顺手把邮箱
        // 补进 `dismissed_emails`，agy 换成只存邮箱的格式后也能靠 `match_stored` 认出来。
        let changed = claims
            .email
            .or_else(|| live_email(&credential))
            .filter(|email| !email.is_empty())
            .is_some_and(|email| {
                if store.dismissed_emails.get(&sub) == Some(&email) {
                    false
                } else {
                    store.dismissed_emails.insert(sub, email);
                    true
                }
            });
        return (None, changed);
    }
    if !import_unknown {
        // 没收录的号：查看状态不自动收录，只报名字让用户点「收录」
        return (None, false);
    }
    store.dismissed.retain(|id| *id != sub);
    store.dismissed_emails.remove(&sub);
    upsert(store, credential, &claims);
    (Some(sub), true)
}

/// 钥匙串里没收录过的登录的显示名（查看状态时带给界面，提示用户点「收录」）。
/// 已收录的号、没登录或认不出的返回 `None`。名字同 [`AgyAccount::label`]：邮箱 > 名字 >
/// `Google (<sub 前 6 位>)`。
fn uncollected_label(store: &StoreFile, live: &LiveLogin) -> Option<String> {
    let LiveLogin::Known { claims, .. } = live else {
        return None;
    };
    let sub = claims.sub.clone().unwrap_or_default();
    if store.accounts.contains_key(&sub) {
        return None;
    }
    let label = claims
        .email
        .clone()
        .or_else(|| claims.name.clone())
        .filter(|label| !label.is_empty())
        .unwrap_or_else(|| {
            let short: String = sub.chars().take(6).collect();
            format!("Google ({short})")
        });
    Some(label)
}

fn fill(slot: &mut Option<String>, value: Option<String>) -> bool {
    match value.filter(|v| !v.is_empty()) {
        Some(value) if slot.as_deref() != Some(value.as_str()) => {
            *slot = Some(value);
            true
        }
        _ => false,
    }
}

fn upsert(
    store: &mut StoreFile,
    credential: Value,
    claims: &identity::IdentityClaims,
) -> AgyAccount {
    let sub = claims.sub.clone().unwrap_or_default();
    store.dismissed.retain(|id| *id != sub);
    store.dismissed_emails.remove(&sub);
    let now = chrono::Utc::now().timestamp();
    let entry = store
        .accounts
        .entry(sub.clone())
        .or_insert_with(|| AccountData {
            sub: sub.clone(),
            email: None,
            name: None,
            picture: None,
            credential: Value::Null,
            authenticated_at: now,
            requires_reauth: false,
            last_quota: None,
        });
    entry.credential = credential;
    entry.requires_reauth = false;
    entry.authenticated_at = now;
    fill(&mut entry.email, claims.email.clone());
    fill(&mut entry.name, claims.name.clone());
    fill(&mut entry.picture, claims.picture.clone());
    AgyAccount::from(&*entry)
}

fn sorted_accounts(store: &StoreFile) -> Vec<AgyAccount> {
    let mut accounts: Vec<AgyAccount> = store.accounts.values().map(AgyAccount::from).collect();
    accounts.sort_by_key(|account| account.authenticated_at);
    accounts
}

pub(super) fn refresh_token_of(credential: &Value) -> Option<&str> {
    credential
        .pointer("/token/refresh_token")
        .and_then(Value::as_str)
        .filter(|token| !token.is_empty())
}

/// agy 1.5 `/logout` 后钥匙串可能留下不带令牌的元信息 JSON（如 writer_id / auth_method）。
/// 带 refresh token 或 access token 的都不算；`token` 是别的形状的仍按认不出的格式暂存。
fn is_logged_out_metadata(credential: &Value) -> bool {
    if !credential.is_object() {
        return false;
    }
    if refresh_token_of(credential).is_some()
        || credential
            .pointer("/token/access_token")
            .and_then(Value::as_str)
            .is_some_and(|token| !token.is_empty())
    {
        return false;
    }
    match credential.get("token") {
        None | Some(Value::Null) => true,
        Some(Value::Object(map)) => map.is_empty(),
        _ => false,
    }
}

/// agy 1.5 起写进钥匙串的邮箱（替代了 id_token）；没有 `id_token_email` 时兜底从 `id_token` 解出 `email`。
fn live_email(credential: &Value) -> Option<String> {
    credential
        .get("id_token_email")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|email| !email.is_empty())
        .map(str::to_string)
        .or_else(|| {
            credential["id_token"]
                .as_str()
                .and_then(identity::identity)
                .and_then(|claims| claims.email)
                .map(|email| email.trim().to_string())
                .filter(|email| !email.is_empty())
        })
}

/// 这份登录对应哪个已收录（或已删但仍在钥匙串里）的号：同一个 refresh token 优先，
/// 其次邮箱相同（在 agy 里重新登录过同一个号，或刚在 CC Switch 里删掉的号）。
fn match_stored(store: &StoreFile, credential: &Value) -> Option<identity::IdentityClaims> {
    let refresh_token = refresh_token_of(credential)?;
    let email = live_email(credential);
    if let Some(account) = store
        .accounts
        .values()
        .find(|account| refresh_token_of(&account.credential) == Some(refresh_token))
        .or_else(|| {
            let email = email.as_deref()?;
            store.accounts.values().find(|account| {
                account
                    .email
                    .as_deref()
                    .is_some_and(|stored| stored.eq_ignore_ascii_case(email))
            })
        })
    {
        return Some(identity::IdentityClaims {
            sub: Some(account.sub.clone()),
            email: email.or_else(|| account.email.clone()),
            name: None,
            picture: None,
        });
    }
    let email = email?;
    let (sub, stored_email) = store
        .dismissed_emails
        .iter()
        .find(|(_, stored)| stored.eq_ignore_ascii_case(&email))?;
    Some(identity::IdentityClaims {
        sub: Some(sub.clone()),
        email: Some(stored_email.clone()),
        name: None,
        picture: None,
    })
}

/// 钥匙串里这份登录是谁：新凭据自带 `id_token.sub` 且仓库已有（或已删）对应 `sub` 键时优先精确匹配，
/// 消除 `sub` 与 `email:` 混用产生的重复账号；否则再按已收录（或已删）的 refresh token / 邮箱对回，
/// 再没有就用 `id_token` 或 `id_token_email` 当 id。都没有的认不出。
fn identify(store: &StoreFile, credential: &Value) -> Option<identity::IdentityClaims> {
    let token_claims = credential["id_token"].as_str().and_then(identity::identity);
    if let Some(claims) = token_claims.as_ref() {
        if let Some(sub) = claims.sub.as_deref() {
            if store.accounts.contains_key(sub) || store.dismissed.iter().any(|id| id == sub) {
                return Some(claims.clone());
            }
        }
    }
    match (match_stored(store, credential), token_claims) {
        (Some(stored), Some(mut claims)) => {
            claims.sub = stored.sub;
            claims.email = claims.email.or(stored.email);
            Some(claims)
        }
        (Some(stored), None) => Some(stored),
        (None, Some(claims)) => Some(claims),
        (None, None) => live_email(credential).map(|email| identity::IdentityClaims {
            sub: Some(identity::email_account_id(&email)),
            email: Some(email),
            name: None,
            picture: None,
        }),
    }
}

fn not_logged_in() -> AppError {
    AppError::localized(
        "agy.account.not_logged_in",
        "Antigravity 当前没有登录",
        "Antigravity is not signed in.",
    )
}

fn unrecognized_format() -> AppError {
    AppError::localized(
        "agy.account.unrecognized",
        "Antigravity 的登录格式认不出，已原样暂存，没有改动它",
        "Antigravity's sign-in is in a format CC-Switch TUI does not recognize. It was backed up as-is and left untouched.",
    )
}

fn login_ended() -> AppError {
    AppError::localized(
        "agy.account.login_expired",
        "这次登录已结束，请重新添加账号",
        "This sign-in has ended. Add the account again.",
    )
}

fn acp_keyring_missing() -> AppError {
    AppError::localized(
        "agy.account.acp_keyring_missing",
        "Antigravity 登录已完成，但未在系统钥匙串中检测到有效账号，请重试",
        "Antigravity sign-in completed, but no valid account was found in the system keychain. Please try again.",
    )
}

async fn run_blocking<T: Send + 'static>(
    job: impl FnOnce() -> Result<T, AppError> + Send + 'static,
) -> Result<T, AppError> {
    tokio::task::spawn_blocking(job).await.map_err(|error| {
        AppError::Message(crate::t!(
            format!("Keychain operation interrupted: {error}"),
            format!("钥匙串操作中断: {error}")
        ))
    })?
}

fn account_not_found(account_id: &str) -> AppError {
    AppError::Message(crate::t!(
        format!("Antigravity account not found: {account_id}"),
        format!("找不到这个 Antigravity 账号: {account_id}")
    ))
}

// Adapted from farion1231/cc-switch at ac987877204a8e52a35b67fa0a53925132a144a0.
trait MutexExt<T> {
    fn lock_recover(&self) -> std::sync::MutexGuard<'_, T>;
}
impl<T> MutexExt<T> for std::sync::Mutex<T> {
    fn lock_recover(&self) -> std::sync::MutexGuard<'_, T> {
        self.lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}
fn load_account_store(path: &Path, _tag: &str) -> StoreFile {
    // Loading is read-only; every operation reloads under the file lock and
    // reports malformed/inaccessible stores instead of replacing account data.
    std::fs::read(path)
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default()
}

#[cfg(test)]
mod tests;
