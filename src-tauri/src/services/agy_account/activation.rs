//! Durable bridge between native credentials and the live writer's commit marker.
//! Automatic recovery only verifies native state. Native APIs have no atomic
//! compare-and-write contract, so unresolved state requires an explicit account
//! selection instead of an automatic credential rollback.
use super::*;

pub(crate) const MARKER: &str = "ccSwitchTuiAgyActivation";
const JOURNAL: &str = "provider-activation.json";

const NEEDS_CHOICE: &str = "agy.activation.needs_user_choice";
const COMMITTED_CHANGE: &str = "agy.activation.committed_native_change";

pub(crate) fn needs_choice(error: &AppError) -> bool {
    matches!(error, AppError::Localized { key, .. } if *key == NEEDS_CHOICE)
}
pub(crate) fn committed_change(error: &AppError) -> bool {
    matches!(error, AppError::Localized { key, .. } if *key == COMMITTED_CHANGE)
}
fn choice_error() -> AppError {
    AppError::localized(NEEDS_CHOICE,
        "Antigravity 激活被中断，原生登录已保留。请运行 `cc-switch-tui auth agy list`，然后用 `auth agy switch <account-id>` 选择账号，或用 `auth agy import-current` 接受当前登录，再重新激活供应商。",
        "Antigravity activation was interrupted; native sign-in was preserved. Run `cc-switch-tui auth agy list`, then choose an account with `auth agy switch <account-id>` or accept the current sign-in with `auth agy import-current`, and activate the provider again.")
}
fn committed_error() -> AppError {
    AppError::localized(COMMITTED_CHANGE,
        "Antigravity 配置已提交，但原生登录发生变化或无法核实。登录已保留；请显式选择账号并重新激活供应商。",
        "Antigravity configuration was committed, but native sign-in changed or could not be verified. The sign-in was preserved; explicitly select an account and activate the provider again.")
}

#[derive(Serialize, Deserialize)]
struct Intent {
    version: u32,
    id: String,
    original: Option<String>,
    fallback: Option<Vec<u8>>,
    target: Value,
}

impl AgyAccountManager {
    fn activation_path(&self) -> PathBuf {
        self.data_dir.join(JOURNAL)
    }

    fn save_activation(&self, intent: &Intent) -> Result<(), AppError> {
        let bytes =
            serde_json::to_vec(intent).map_err(|source| AppError::JsonSerialize { source })?;
        crate::config::atomic_write_private(&self.activation_path(), &bytes)
    }

    fn clear_activation(&self) -> Result<(), AppError> {
        match std::fs::remove_file(self.activation_path()) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(error) => return Err(AppError::io(self.activation_path(), error)),
        }
        #[cfg(unix)]
        std::fs::File::open(&self.data_dir)
            .and_then(|file| file.sync_all())
            .map_err(|error| AppError::io(&self.data_dir, error))?;
        Ok(())
    }

    pub(crate) async fn recover_provider_activation(&self) -> Result<(), AppError> {
        if !self
            .activation_path()
            .try_exists()
            .map_err(|error| AppError::io(self.activation_path(), error))?
        {
            return Ok(());
        }
        let _transition = self.login_transition.lock().await;
        let _lease = self.acquire_native_lease().await?;
        self.recover_activation_locked().await
    }

    pub(crate) async fn recover_under_external_lease(&self) -> Result<(), AppError> {
        let _transition = self.login_transition.lock().await;
        self.recover_activation_locked().await
    }

    pub(crate) async fn recover_with_live_state(
        &self,
        db: &crate::Database,
    ) -> Result<(), AppError> {
        let _transition = self.login_transition.lock().await;
        let _lease = self.acquire_native_lease().await?;
        let _file = crate::agy_config::lock_config()?;
        let store = crate::live::engine::DeviceStore::for_device();
        let guard = crate::live::engine::lock_app("agy");
        crate::mode::operation::recover(&store, &guard, &|target| {
            crate::mode::operation::commit_target(db, &store, "agy", target)
        })?;
        self.recover_activation_locked().await
    }

    pub(super) async fn recover_activation_locked(&self) -> Result<(), AppError> {
        let path = self.activation_path();
        let bytes = match std::fs::read(&path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(error) => return Err(AppError::io(&path, error)),
        };
        let intent: Intent = serde_json::from_slice(&bytes).map_err(|source| AppError::Json {
            path: path.display().to_string(),
            source,
        })?;
        if intent.version != 1 || intent.id.is_empty() || refresh_token_of(&intent.target).is_none()
        {
            return Err(AppError::Config(
                crate::t!(
                    "Invalid Antigravity activation recovery record",
                    "Antigravity 激活恢复记录无效"
                )
                .into(),
            ));
        }
        let state = crate::mode::state::load(&crate::live::engine::DeviceStore::for_device())?;
        let app = state.apps.get("agy");
        if app.is_some_and(|app| app.pending.is_some()) {
            return Err(AppError::Config(
                crate::t!(
                    "Antigravity configuration recovery must finish before account recovery",
                    "必须先完成 Antigravity 配置恢复，再恢复账号"
                )
                .into(),
            ));
        }
        let committed = app
            .and_then(|app| app.written.as_ref())
            .and_then(|written| written.extra.get(MARKER))
            .and_then(Value::as_str)
            == Some(intent.id.as_str());
        let login = self.login.clone();
        let current = run_blocking(move || login.read_for_switch()).await?;
        let login = self.login.clone();
        let current_fallback = run_blocking(move || login.snapshot_fallback()).await?;
        let target_fallback = intent
            .fallback
            .as_ref()
            .map(|_| serde_json::to_vec(&intent.target))
            .transpose()
            .map_err(|source| AppError::JsonSerialize { source })?;
        let fallback_target_owned = current_fallback
            .as_deref()
            .and_then(|bytes| serde_json::from_slice::<Value>(bytes).ok())
            .is_some_and(|value| {
                refresh_token_of(&value).is_some()
                    && refresh_token_of(&value) == refresh_token_of(&intent.target)
            });
        let target_owned = current
            .as_deref()
            .and_then(|raw| keychain::decode(raw).ok())
            .is_some_and(|value| {
                refresh_token_of(&value).is_some()
                    && refresh_token_of(&value) == refresh_token_of(&intent.target)
            });
        let matches_target =
            target_owned && (current_fallback == target_fallback || fallback_target_owned);
        let matches_original = current == intent.original && current_fallback == intent.fallback;
        // Native keychains expose no atomic compare-and-write operation. Recovery
        // therefore never writes either credential surface, even after a check.
        if (committed && !matches_target) || (!committed && !matches_original) {
            return Err(choice_error());
        }
        let (_guard, mut store) = self.lock_store().await?;
        store.switch_incomplete = false;
        self.persist(&store)?;
        self.clear_activation()?;
        *LAST_KNOWN.lock_recover() = None;
        Ok(())
    }

    pub(super) fn archive_activation(&self) -> Result<(), AppError> {
        let path = self.activation_path();
        match std::fs::rename(
            &path,
            self.data_dir.join("provider-activation.previous.json"),
        ) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(error) => return Err(AppError::io(&path, error)),
        }
        #[cfg(unix)]
        std::fs::File::open(&self.data_dir)
            .and_then(|file| file.sync_all())
            .map_err(|error| AppError::io(&self.data_dir, error))?;
        Ok(())
    }

    pub(super) async fn explicit_activation_locked(
        &self,
        account_id: Option<&str>,
    ) -> Result<(), AppError> {
        if let Some(id) = account_id {
            let (_guard, store) = self.lock_store().await?;
            let account = store
                .accounts
                .get(id)
                .ok_or_else(|| account_not_found(id))?;
            if account.requires_reauth {
                return Err(choice_error());
            }
        }
        match self.recover_activation_locked().await {
            Ok(()) => Ok(()),
            Err(error) if needs_choice(&error) => self.archive_activation(),
            Err(error) => Err(error),
        }
    }

    pub(super) async fn explicit_new_login(&self) -> Result<(), AppError> {
        let _transition = self.login_transition.lock().await;
        let owned = self
            .pending
            .lock()
            .await
            .values()
            .next()
            .map(|entry| entry._native_lease.clone());
        let _lease = match owned {
            Some(lease) => lease,
            None => self.acquire_native_lease().await?,
        };
        self.explicit_activation_locked(None).await
    }

    async fn target_sign_in_matches(&self, intent: &Intent) -> Result<bool, AppError> {
        let login = self.login.clone();
        let (native, fallback) =
            run_blocking(move || Ok((login.read_for_switch()?, login.snapshot_fallback()?)))
                .await?;
        let same = |value: &Value| {
            refresh_token_of(value).is_some()
                && refresh_token_of(value) == refresh_token_of(&intent.target)
        };
        let native_matches = native
            .as_deref()
            .and_then(|raw| keychain::decode(raw).ok())
            .is_some_and(|value| same(&value));
        let fallback_matches = match fallback {
            None => intent.fallback.is_none(),
            Some(bytes) => serde_json::from_slice::<Value>(&bytes)
                .ok()
                .is_some_and(|value| same(&value)),
        };
        Ok(native_matches && fallback_matches)
    }

    pub(crate) async fn activate_provider<F>(
        &self,
        account_id: &str,
        publish: F,
    ) -> Result<(), AppError>
    where
        F: FnOnce(&str) -> Result<(), AppError>,
    {
        let _transition = self.login_transition.lock().await;
        let owned_lease = self
            .pending
            .lock()
            .await
            .values()
            .next()
            .map(|entry| entry._native_lease.clone());
        let _lease = match owned_lease {
            Some(lease) => lease,
            None => self.acquire_native_lease().await?,
        };
        self.explicit_activation_locked(Some(account_id)).await?;
        for entry in self.pending.lock().await.values() {
            entry.cancel_and_wait().await;
        }
        let target = {
            let (_guard, store) = self.lock_store().await?;
            store
                .accounts
                .get(account_id)
                .ok_or_else(|| account_not_found(account_id))?
                .credential
                .clone()
        };
        let login = self.login.clone();
        let original = run_blocking(move || login.read_for_switch()).await?;
        let login = self.login.clone();
        let fallback = run_blocking(move || login.snapshot_fallback()).await?;
        let intent = Intent {
            version: 1,
            id: uuid::Uuid::new_v4().to_string(),
            original,
            fallback,
            target,
        };
        self.save_activation(&intent)?;
        crate::mode::operation::failpoint::hit("agy:intent")?;
        let switched = self.switch_to_inner(account_id).await;
        if switched.is_ok() {
            self.pending.lock().await.clear();
        }
        // Crash injection intentionally bypasses cleanup, as a killed process would.
        if switched.is_ok() {
            crate::mode::operation::failpoint::hit("agy:native")?;
        }
        let result = match switched {
            Err(error) => Err(error),
            Ok(()) => {
                let login = self.login.clone();
                let current = run_blocking(move || login.read()).await?;
                let same_account = current
                    .as_deref()
                    .and_then(|raw| keychain::decode(raw).ok())
                    .is_some_and(|value| {
                        refresh_token_of(&value).is_some()
                            && refresh_token_of(&value) == refresh_token_of(&intent.target)
                    });
                if same_account {
                    publish(&intent.id)
                } else {
                    Err(AppError::Message(
                        crate::t!(
                            "Antigravity sign-in changed before configuration publication",
                            "Antigravity 登录在配置发布前已改变"
                        )
                        .into(),
                    ))
                }
            }
        };
        if result.is_ok() {
            crate::mode::operation::failpoint::hit("agy:published")?;
            if !self.target_sign_in_matches(&intent).await.unwrap_or(false) {
                return Err(committed_error());
            }
            if let Err(error) = self.clear_activation() {
                log::warn!("{}",crate::t!(format!("Antigravity activation completed; recovery-record cleanup will be retried: {error}"),format!("Antigravity 激活已完成；稍后重试清理恢复记录：{error}")));
            }
            return Ok(());
        }
        let error = result.unwrap_err();
        // Pending recovery may discard or commit: never guess from its presence.
        if crate::mode::state::pending(&crate::live::engine::DeviceStore::for_device(), "agy")?
            .is_some()
        {
            return Err(error);
        }
        let state = crate::mode::state::load(&crate::live::engine::DeviceStore::for_device())?;
        let committed = state
            .apps
            .get("agy")
            .and_then(|app| app.written.as_ref())
            .and_then(|written| written.extra.get(MARKER))
            .and_then(Value::as_str)
            == Some(intent.id.as_str());
        if committed {
            if !self.target_sign_in_matches(&intent).await.unwrap_or(false) {
                return Err(committed_error());
            }
            // The durable target was committed: do not make the caller roll it back.
            if let Err(cleanup) = self.clear_activation() {
                log::warn!("{}",crate::t!(format!("Antigravity activation completed; recovery-record cleanup will be retried: {cleanup}"),format!("Antigravity 激活已完成；稍后重试清理恢复记录：{cleanup}")));
            }
            return Ok(());
        }
        self.recover_activation_locked()
            .await
            .map_err(|recovery| AppError::Message(format!("{error}; {recovery}")))?;
        Err(error)
    }
}
