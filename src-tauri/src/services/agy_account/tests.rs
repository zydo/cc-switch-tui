use super::*;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine as _};
use serde_json::json;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

#[derive(Default)]
struct FakeLogin {
    raw: std::sync::Mutex<Option<String>>,
    fail_fallback: AtomicBool,
    fallback: std::sync::Mutex<Option<Vec<u8>>>,
    after_read: std::sync::Mutex<Option<String>>,
    writes: AtomicUsize,
}
impl FakeLogin {
    fn set(&self, name: &str, refresh: &str) {
        let claims = URL_SAFE_NO_PAD.encode(
            serde_json::to_vec(&json!({"sub":name,"email":format!("{name}@example.test")}))
                .unwrap(),
        );
        let credential = json!({"token":{"access_token":format!("access-{refresh}"),"refresh_token":refresh,"expiry":"2099-01-01T00:00:00Z","token_type":"Bearer"},"id_token":format!("e30.{claims}.signature"),"id_token_email":format!("{name}@example.test"),"auth_method":"google"});
        *self.raw.lock().unwrap() = Some(keychain::encode(&credential).unwrap());
    }
    fn credential(&self) -> Value {
        keychain::decode(self.raw.lock().unwrap().as_deref().unwrap()).unwrap()
    }
}
impl AgyLoginStore for FakeLogin {
    fn read(&self) -> Result<Option<String>, AppError> {
        let mut raw = self.raw.lock().unwrap();
        let observed = raw.clone();
        if let Some(external) = self.after_read.lock().unwrap().take() {
            *raw = Some(external);
        }
        Ok(observed)
    }
    fn write(&self, raw: &str) -> Result<(), AppError> {
        self.writes.fetch_add(1, Ordering::SeqCst);
        *self.raw.lock().unwrap() = Some(raw.to_owned());
        Ok(())
    }
    fn delete(&self) -> Result<(), AppError> {
        *self.raw.lock().unwrap() = None;
        Ok(())
    }
    fn snapshot_fallback(&self) -> Result<Option<Vec<u8>>, AppError> {
        Ok(self.fallback.lock().unwrap().clone())
    }
    fn restore_fallback(&self, bytes: Option<Vec<u8>>) -> Result<(), AppError> {
        *self.fallback.lock().unwrap() = bytes;
        Ok(())
    }
    fn sync_fallback(&self, credential: &Value) -> Result<(), AppError> {
        if self.fail_fallback.load(Ordering::SeqCst) {
            Err(AppError::Message("fixture fallback failure".into()))
        } else {
            let mut fallback = self.fallback.lock().unwrap();
            if fallback.is_some() {
                *fallback = Some(serde_json::to_vec(credential).unwrap());
            }
            Ok(())
        }
    }
}
fn make_manager(dir: &tempfile::TempDir, login: Arc<FakeLogin>) -> AgyAccountManager {
    AgyAccountManager::with_login_store(dir.path().into(), login)
}

#[tokio::test]
async fn status_does_not_import_native_sign_in_and_remove_does_not_log_out() {
    let dir = tempfile::tempdir().unwrap();
    let _env = crate::test_support::TestEnvGuard::isolated(dir.path());
    let login = Arc::new(FakeLogin::default());
    login.set("alice", "r1");
    let manager = make_manager(&dir, login.clone());
    let status = manager.status().await.unwrap();
    assert!(status.accounts.is_empty());
    assert!(status.uncollected_login.is_some());
    assert!(!dir.path().join(STORE_FILENAME).exists());
    let account = manager.import_current().await.unwrap();
    assert_eq!(account.id, "alice");
    let raw = login.read().unwrap();
    manager.remove("alice").await.unwrap();
    assert_eq!(login.read().unwrap(), raw);
    assert!(manager.status().await.unwrap().accounts.is_empty());
    assert_eq!(manager.import_current().await.unwrap().id, "alice");
}

#[tokio::test]
async fn switching_keeps_refreshed_outgoing_credentials_and_verifies_the_target() {
    let dir = tempfile::tempdir().unwrap();
    let _env = crate::test_support::TestEnvGuard::isolated(dir.path());
    let login = Arc::new(FakeLogin::default());
    let manager = make_manager(&dir, login.clone());
    login.set("alice", "a1");
    manager.import_current().await.unwrap();
    login.set("bob", "b1");
    manager.import_current().await.unwrap();
    login.set("alice", "a2");
    manager.switch_to("bob").await.unwrap();
    assert_eq!(login.credential()["token"]["refresh_token"], "b1");
    let stored: StoreFile =
        serde_json::from_slice(&std::fs::read(dir.path().join(STORE_FILENAME)).unwrap()).unwrap();
    assert_eq!(
        stored.accounts["alice"].credential["token"]["refresh_token"],
        "a2"
    );
    manager.switch_to("alice").await.unwrap();
    assert_eq!(login.credential()["token"]["refresh_token"], "a2");
    assert_eq!(
        manager
            .status()
            .await
            .unwrap()
            .current_account_id
            .as_deref(),
        Some("alice")
    );
}

#[tokio::test]
async fn separate_manager_instances_reload_the_locked_store_without_losing_accounts() {
    let dir = tempfile::tempdir().unwrap();
    let _env = crate::test_support::TestEnvGuard::isolated(dir.path());
    let login = Arc::new(FakeLogin::default());
    let first = make_manager(&dir, login.clone());
    let second = make_manager(&dir, login.clone());
    login.set("alice", "a1");
    first.import_current().await.unwrap();
    login.set("bob", "b1");
    second.import_current().await.unwrap();
    assert_eq!(first.list().await.unwrap().len(), 2);
    first.remove("alice").await.unwrap();
    let accounts = second.list().await.unwrap();
    assert_eq!(accounts.len(), 1);
    assert_eq!(accounts[0].id, "bob");
}

#[tokio::test]
async fn unreadable_or_future_account_stores_fail_closed() {
    let dir = tempfile::tempdir().unwrap();
    let _env = crate::test_support::TestEnvGuard::isolated(dir.path());
    let login = Arc::new(FakeLogin::default());
    login.set("alice", "a1");
    let manager = make_manager(&dir, login.clone());
    for raw in ["not-json", r#"{"version":999,"accounts":{}}"#] {
        std::fs::write(dir.path().join(STORE_FILENAME), raw).unwrap();
        let native = login.read().unwrap();
        assert!(manager.status().await.is_err());
        assert!(manager.import_current().await.is_err());
        assert!(manager.remove_all().await.is_err());
        assert_eq!(
            std::fs::read_to_string(dir.path().join(STORE_FILENAME)).unwrap(),
            raw
        );
        assert_eq!(login.read().unwrap(), native);
    }
}

#[tokio::test]
async fn fallback_failure_remains_incomplete_and_retry_finishes_without_reverting_tokens() {
    let dir = tempfile::tempdir().unwrap();
    let _env = crate::test_support::TestEnvGuard::isolated(dir.path());
    let login = Arc::new(FakeLogin::default());
    let manager = make_manager(&dir, login.clone());
    login.set("bob", "b1");
    manager.import_current().await.unwrap();
    login.set("alice", "a1");
    manager.import_current().await.unwrap();
    login.fail_fallback.store(true, Ordering::SeqCst);
    assert!(manager.switch_to("bob").await.is_err());
    let stored: StoreFile =
        serde_json::from_slice(&std::fs::read(dir.path().join(STORE_FILENAME)).unwrap()).unwrap();
    assert!(stored.switch_incomplete);
    login.set("bob", "b2");
    login.fail_fallback.store(false, Ordering::SeqCst);
    let reopened = make_manager(&dir, login.clone());
    reopened.switch_to("bob").await.unwrap();
    assert_eq!(login.credential()["token"]["refresh_token"], "b2");
    let stored: StoreFile =
        serde_json::from_slice(&std::fs::read(dir.path().join(STORE_FILENAME)).unwrap()).unwrap();
    assert!(!stored.switch_incomplete);
}

#[tokio::test]
async fn native_transition_lease_excludes_other_managers() {
    let dir = tempfile::tempdir().unwrap();
    let _env = crate::test_support::TestEnvGuard::isolated(dir.path());
    let login = Arc::new(FakeLogin::default());
    let first = make_manager(&dir, login.clone());
    let second = make_manager(&dir, login.clone());
    let lease = first.acquire_native_lease().await.unwrap();
    assert!(second.acquire_native_lease().await.is_err());
    drop(lease);
    assert!(second.acquire_native_lease().await.is_ok());
}

#[cfg(unix)]
#[tokio::test]
async fn account_files_are_private_and_unknown_native_entries_are_preserved() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let _env = crate::test_support::TestEnvGuard::isolated(dir.path());
    let login = Arc::new(FakeLogin::default());
    let manager = make_manager(&dir, login.clone());
    login.set("bob", "b1");
    manager.import_current().await.unwrap();
    *login.raw.lock().unwrap() = Some("unknown future native credential".into());
    manager.switch_to("bob").await.unwrap();
    assert!(std::fs::read_to_string(dir.path().join(STASH_FILENAME))
        .unwrap()
        .contains("unknown future native credential"));
    for file in [STORE_FILENAME, STASH_FILENAME] {
        assert_eq!(
            std::fs::metadata(dir.path().join(file))
                .unwrap()
                .permissions()
                .mode()
                & 0o777,
            0o600
        );
    }
}

#[test]
fn acp_callback_must_match_the_google_authorization_state() {
    let auth="https://accounts.google.com/o/oauth2/auth?response_type=code&redirect_uri=https%3A%2F%2Fantigravity.google%2Foauth-callback&state=fixture-state";
    let parsed = acp_login::parse_authorization_url(auth).unwrap();
    assert!(acp_login::parse_authorization_url(
        &auth.replace("accounts.google.com", "attacker.example")
    )
    .is_none());
    assert!(acp_login::validate_login_response(
        &parsed,
        "https://antigravity.google/oauth-callback?code=fixture&state=wrong"
    )
    .is_none());
    assert!(acp_login::validate_login_response(
        &parsed,
        "https://antigravity.google/oauth-callback?code=fixture&state=fixture-state"
    )
    .is_some());
}

#[tokio::test]
async fn provider_publication_failure_requires_an_explicit_account_choice() {
    let dir = tempfile::tempdir().unwrap();
    let _env = crate::test_support::TestEnvGuard::isolated(dir.path());
    let login = Arc::new(FakeLogin::default());
    let manager = make_manager(&dir, login.clone());
    login.set("alice", "a1");
    manager.import_current().await.unwrap();
    login.set("bob", "b1");
    manager.import_current().await.unwrap();
    login.set("alice", "a2");
    let before = login.read().unwrap();
    let result = manager
        .activate_provider("bob", |_| {
            assert_eq!(login.credential()["token"]["refresh_token"], "b1");
            Err(AppError::Message(
                "injected live publication failure".into(),
            ))
        })
        .await;
    assert!(result
        .unwrap_err()
        .to_string()
        .contains("injected live publication failure"));
    assert_eq!(login.credential()["token"]["refresh_token"], "b1");
    assert!(manager.recover_provider_activation().await.is_err());
    manager.switch_to("alice").await.unwrap();
    assert_eq!(login.read().unwrap(), before);
}

#[tokio::test]
async fn provider_publication_holds_native_lease_until_the_callback_finishes() {
    let dir = tempfile::tempdir().unwrap();
    let _env = crate::test_support::TestEnvGuard::isolated(dir.path());
    let login = Arc::new(FakeLogin::default());
    let manager = make_manager(&dir, login.clone());
    login.set("alice", "a1");
    manager.import_current().await.unwrap();
    login.set("bob", "b1");
    manager.import_current().await.unwrap();
    let second = make_manager(&dir, login.clone());
    manager
        .activate_provider("alice", |_| {
            let result = std::thread::spawn(move || {
                tokio::runtime::Runtime::new()
                    .unwrap()
                    .block_on(second.switch_to("bob"))
            })
            .join()
            .unwrap();
            assert!(result.is_err());
            assert_eq!(login.credential()["token"]["refresh_token"], "a1");
            Ok(())
        })
        .await
        .unwrap();
    manager.switch_to("bob").await.unwrap();
}

#[tokio::test]
async fn failed_publication_preserves_a_new_native_sign_in() {
    let dir = tempfile::tempdir().unwrap();
    let _env = crate::test_support::TestEnvGuard::isolated(dir.path());
    let login = Arc::new(FakeLogin::default());
    let manager = make_manager(&dir, login.clone());
    login.set("alice", "a1");
    manager.import_current().await.unwrap();
    login.set("bob", "b1");
    manager.import_current().await.unwrap();
    login.set("alice", "a1");
    assert!(manager
        .activate_provider("bob", |_| {
            login.set("charlie", "c1");
            Err(AppError::Message("injected failure".into()))
        })
        .await
        .is_err());
    assert_eq!(login.credential()["token"]["refresh_token"], "c1");
}

#[tokio::test]
async fn agy_activation_restart_reconciles_every_publication_boundary() {
    use crate::{agy_config, Database, Provider};
    for point in [
        "agy:intent",
        "agy:native",
        "pending",
        "published:0",
        "target",
        "agy:published",
    ] {
        let dir = tempfile::tempdir().unwrap();
        let _env = crate::test_support::TestEnvGuard::isolated(dir.path());
        let login = Arc::new(FakeLogin::default());
        let manager = make_manager(&dir, login.clone());
        login.set("alice", "a1");
        manager.import_current().await.unwrap();
        login.set("bob", "b1");
        manager.import_current().await.unwrap();
        login.set("alice", "a1");
        let db = Database::memory().unwrap();
        let mut target = Provider::with_id("bob".into(), "Bob".into(), json!({"env":{}}), None);
        target.category = Some("official".into());
        db.save_provider("agy", &target).unwrap();
        let mut original = target.clone();
        original.id = "alice".into();
        db.save_provider("agy", &original).unwrap();
        db.set_current_provider("agy", "alice").unwrap();
        std::fs::create_dir_all(agy_config::customizations_dir()).unwrap();
        std::fs::write(agy_config::gateway_config_path(),r#"{"gateway":{"enabled":true,"apiKey":"old","url":"https://old.test"},"userSettings":{"theme":"dark"}}"#).unwrap();
        crate::mode::operation::failpoint::crash_at(Some(point));
        let result = manager
            .activate_provider("bob", |id| {
                agy_config::write_activation_for_test(&target, &db, id)
            })
            .await;
        crate::mode::operation::failpoint::crash_at(None);
        assert!(result.is_err(), "{point}");
        assert!(
            dir.path().join("provider-activation.json").exists(),
            "{point}"
        );
        drop(manager);
        let reopened = make_manager(&dir, login.clone());
        let recovery = reopened.recover_with_live_state(&db).await;
        let forward = matches!(point, "published:0" | "target" | "agy:published");
        let requires_choice = matches!(point, "agy:native" | "pending");
        if requires_choice {
            assert!(activation::needs_choice(&recovery.unwrap_err()));
            assert_eq!(login.credential()["token"]["refresh_token"], "b1");
            reopened.switch_to("alice").await.unwrap();
        } else {
            recovery.unwrap();
        }
        assert_eq!(
            db.get_current_provider("agy").unwrap().as_deref(),
            Some(if forward { "bob" } else { "alice" }),
            "{point}"
        );
        assert_eq!(
            login.credential()["token"]["refresh_token"],
            if forward { "b1" } else { "a1" },
            "{point}"
        );
        assert!(!dir.path().join("provider-activation.json").exists());
        reopened.recover_provider_activation().await.unwrap();
    }
}

#[tokio::test]
async fn agy_restart_preserves_a_new_native_login_after_a_crash() {
    let dir = tempfile::tempdir().unwrap();
    let _env = crate::test_support::TestEnvGuard::isolated(dir.path());
    let login = Arc::new(FakeLogin::default());
    let manager = make_manager(&dir, login.clone());
    login.set("alice", "a1");
    manager.import_current().await.unwrap();
    login.set("bob", "b1");
    manager.import_current().await.unwrap();
    login.set("alice", "a1");
    crate::mode::operation::failpoint::crash_at(Some("agy:native"));
    assert!(manager.activate_provider("bob", |_| Ok(())).await.is_err());
    crate::mode::operation::failpoint::crash_at(None);
    drop(manager);
    login.set("charlie", "c1");
    let reopened = make_manager(&dir, login.clone());
    assert!(reopened.recover_provider_activation().await.is_err());
    assert_eq!(login.credential()["token"]["refresh_token"], "c1");
    assert!(reopened.recover_provider_activation().await.is_err());
    assert_eq!(reopened.import_current().await.unwrap().id, "charlie");
    reopened.recover_provider_activation().await.unwrap();
    assert_eq!(login.credential()["token"]["refresh_token"], "c1");
}

#[tokio::test]
async fn agy_restart_preserves_an_externally_changed_fallback_login() {
    let dir = tempfile::tempdir().unwrap();
    let _env = crate::test_support::TestEnvGuard::isolated(dir.path());
    let login = Arc::new(FakeLogin::default());
    let manager = make_manager(&dir, login.clone());
    login.set("alice", "a1");
    manager.import_current().await.unwrap();
    *login.fallback.lock().unwrap() = Some(serde_json::to_vec(&login.credential()).unwrap());
    login.set("bob", "b1");
    manager.import_current().await.unwrap();
    login.set("alice", "a1");
    crate::mode::operation::failpoint::crash_at(Some("agy:native"));
    assert!(manager.activate_provider("bob", |_| Ok(())).await.is_err());
    crate::mode::operation::failpoint::crash_at(None);
    let external = b"external native login".to_vec();
    *login.fallback.lock().unwrap() = Some(external.clone());
    drop(manager);
    let reopened = make_manager(&dir, login.clone());
    assert!(reopened.recover_provider_activation().await.is_err());
    assert_eq!(login.credential()["token"]["refresh_token"], "b1");
    assert_eq!(login.snapshot_fallback().unwrap(), Some(external));
}

#[tokio::test]
async fn ordinary_bound_provider_edits_do_not_switch_native_accounts() {
    use crate::provider::{AuthBinding, AuthBindingSource, ProviderMeta};
    use crate::{AppState, AppType, Provider, ProviderService};
    let dir = tempfile::tempdir().unwrap();
    let _env = crate::test_support::TestEnvGuard::isolated(dir.path());
    let login = Arc::new(FakeLogin::default());
    login.set("bob", "b1");
    let _manager = AgyAccountManager::install_shared_for_test(login.clone());
    std::fs::create_dir_all(crate::agy_config::customizations_dir()).unwrap();
    std::fs::write(crate::agy_config::gateway_config_path(), "{}").unwrap();
    let state = AppState::try_new().unwrap();
    let mut card = Provider::with_id("card".into(), "Alice card".into(), json!({"env":{}}), None);
    card.category = Some("official".into());
    card.meta = Some(ProviderMeta {
        auth_binding: Some(AuthBinding {
            source: AuthBindingSource::ManagedAccount,
            auth_provider: Some("agy_oauth".into()),
            account_id: Some("alice".into()),
        }),
        ..Default::default()
    });
    state.db.save_provider("agy", &card).unwrap();
    state.db.set_current_provider("agy", "card").unwrap();
    state.reload_config_snapshot_from_db().unwrap();
    card.name = "Renamed card".into();
    ProviderService::update(&state, AppType::Agy, card).unwrap();
    assert_eq!(login.credential()["token"]["refresh_token"], "b1");
    assert_eq!(
        state
            .db
            .get_provider_by_id("card", "agy")
            .unwrap()
            .unwrap()
            .name,
        "Renamed card"
    );
}

#[tokio::test]
async fn ordinary_live_writer_recovers_under_its_existing_native_lease() {
    use crate::{agy_config, Database, Provider};
    let dir = tempfile::tempdir().unwrap();
    let _env = crate::test_support::TestEnvGuard::isolated(dir.path());
    let login = Arc::new(FakeLogin::default());
    let manager = AgyAccountManager::install_shared_for_test(login.clone());
    login.set("alice", "a1");
    manager.import_current().await.unwrap();
    login.set("bob", "b1");
    manager.import_current().await.unwrap();
    login.set("alice", "a1");
    crate::mode::operation::failpoint::crash_at(Some("agy:intent"));
    assert!(manager.activate_provider("bob", |_| Ok(())).await.is_err());
    crate::mode::operation::failpoint::crash_at(None);
    let db = Database::memory().unwrap();
    let mut card = Provider::with_id("alice".into(), "Alice".into(), json!({"env":{}}), None);
    card.category = Some("official".into());
    db.save_provider("agy", &card).unwrap();
    agy_config::write_provider(&card, Some((&db, Some("alice")))).unwrap();
    assert_eq!(login.credential()["token"]["refresh_token"], "a1");
    assert!(!crate::config::get_app_config_dir()
        .join("auth/agy/provider-activation.json")
        .exists());
}

#[tokio::test]
async fn successful_publication_reports_native_login_changes_without_reverting_commit() {
    use crate::{agy_config, Database, Provider};
    let dir = tempfile::tempdir().unwrap();
    let _env = crate::test_support::TestEnvGuard::isolated(dir.path());
    let login = Arc::new(FakeLogin::default());
    let manager = make_manager(&dir, login.clone());
    login.set("alice", "a1");
    manager.import_current().await.unwrap();
    login.set("bob", "b1");
    manager.import_current().await.unwrap();
    login.set("alice", "a1");
    let db = Database::memory().unwrap();
    let mut card = Provider::with_id("bob".into(), "Bob".into(), json!({"env":{}}), None);
    card.category = Some("official".into());
    db.save_provider("agy", &card).unwrap();
    let error = manager
        .activate_provider("bob", |id| {
            agy_config::write_activation_for_test(&card, &db, id)?;
            login.set("charlie", "c1");
            Ok(())
        })
        .await
        .unwrap_err();
    assert!(activation::committed_change(&error));
    assert_eq!(
        db.get_current_provider("agy").unwrap().as_deref(),
        Some("bob")
    );
    assert_eq!(login.credential()["token"]["refresh_token"], "c1");
    assert!(dir.path().join("provider-activation.json").exists());
}

#[tokio::test]
async fn recovery_never_writes_native_credentials_after_an_ownership_read() {
    let dir = tempfile::tempdir().unwrap();
    let _env = crate::test_support::TestEnvGuard::isolated(dir.path());
    let login = Arc::new(FakeLogin::default());
    let manager = make_manager(&dir, login.clone());
    login.set("alice", "a1");
    manager.import_current().await.unwrap();
    login.set("bob", "b1");
    manager.import_current().await.unwrap();
    login.set("alice", "a1");
    crate::mode::operation::failpoint::crash_at(Some("agy:native"));
    assert!(manager.activate_provider("bob", |_| Ok(())).await.is_err());
    crate::mode::operation::failpoint::crash_at(None);
    login.set("charlie", "c1");
    let external = login.read().unwrap().unwrap();
    login.set("bob", "b1");
    *login.after_read.lock().unwrap() = Some(external);
    let before = login.writes.load(Ordering::SeqCst);
    assert!(manager.recover_provider_activation().await.is_err());
    assert_eq!(login.writes.load(Ordering::SeqCst), before);
    assert_eq!(login.credential()["token"]["refresh_token"], "c1");
}

#[tokio::test]
async fn explicit_provider_switch_activates_its_bound_native_account() {
    use crate::provider::{AuthBinding, AuthBindingSource, ProviderMeta};
    use crate::{AppState, AppType, Provider, ProviderService};
    let dir = tempfile::tempdir().unwrap();
    let _env = crate::test_support::TestEnvGuard::isolated(dir.path());
    let login = Arc::new(FakeLogin::default());
    let manager = AgyAccountManager::install_shared_for_test(login.clone());
    login.set("alice", "a1");
    manager.import_current().await.unwrap();
    login.set("bob", "b1");
    manager.import_current().await.unwrap();
    login.set("alice", "a1");
    std::fs::create_dir_all(crate::agy_config::customizations_dir()).unwrap();
    std::fs::write(crate::agy_config::gateway_config_path(), "{}").unwrap();
    let state = AppState::try_new().unwrap();
    let mut card = Provider::with_id(
        "bob-card".into(),
        "Bob card".into(),
        json!({"env":{}}),
        None,
    );
    card.category = Some("official".into());
    card.meta = Some(ProviderMeta {
        auth_binding: Some(AuthBinding {
            source: AuthBindingSource::ManagedAccount,
            auth_provider: Some("agy_oauth".into()),
            account_id: Some("bob".into()),
        }),
        ..Default::default()
    });
    state.db.save_provider("agy", &card).unwrap();
    state.reload_config_snapshot_from_db().unwrap();
    ProviderService::switch(&state, AppType::Agy, "bob-card").unwrap();
    assert_eq!(login.credential()["token"]["refresh_token"], "b1");
    assert_eq!(
        state.db.get_current_provider("agy").unwrap().as_deref(),
        Some("bob-card")
    );
}

#[tokio::test]
async fn explicit_selection_of_current_account_repairs_fallback_after_interruption() {
    let dir = tempfile::tempdir().unwrap();
    let _env = crate::test_support::TestEnvGuard::isolated(dir.path());
    let login = Arc::new(FakeLogin::default());
    let manager = make_manager(&dir, login.clone());
    login.set("alice", "a1");
    manager.import_current().await.unwrap();
    *login.fallback.lock().unwrap() = Some(serde_json::to_vec(&login.credential()).unwrap());
    login.set("bob", "b1");
    manager.import_current().await.unwrap();
    login.set("alice", "a1");
    crate::mode::operation::failpoint::crash_at(Some("agy:native"));
    assert!(manager.activate_provider("bob", |_| Ok(())).await.is_err());
    crate::mode::operation::failpoint::crash_at(None);
    *login.fallback.lock().unwrap() = Some(b"external sign-in".to_vec());
    assert!(manager.recover_provider_activation().await.is_err());
    let native_before = login.read().unwrap();
    manager.switch_to("bob").await.unwrap();
    assert_eq!(login.read().unwrap(), native_before);
    let fallback: Value =
        serde_json::from_slice(&login.snapshot_fallback().unwrap().unwrap()).unwrap();
    assert_eq!(fallback["token"]["refresh_token"], "b1");
    assert!(!dir.path().join("provider-activation.json").exists());
}
