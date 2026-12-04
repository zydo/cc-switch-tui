use crate::app_config::AppType;
use crate::error::AppError;
use crate::proxy::types::ProxyTakeoverStatus;
use crate::store::AppState;

/// Validate an AGY queue entry before changing user-visible membership.
pub(crate) fn validate_candidate(
    db: &crate::Database,
    app: &AppType,
    id: &str,
) -> Result<(), AppError> {
    if *app != AppType::Agy {
        return Ok(());
    }
    let provider = db.get_provider_by_id(id, "agy")?.ok_or_else(|| {
        AppError::InvalidInput(crate::t!(
            format!("Provider not found: {id}"),
            format!("供应商不存在：{id}")
        ))
    })?;
    if !crate::agy_config::can_route(&provider) {
        return Err(AppError::InvalidInput(
            crate::t!(
                "Antigravity failover requires an API-key gateway without a custom CA",
                "Antigravity 故障转移仅支持不使用自定义 CA 的 API Key 网关"
            )
            .into(),
        ));
    }
    if let Some(current) =
        crate::settings::get_effective_current_provider(db, app)?.filter(|current| current != id)
    {
        if let Some(route) = db
            .get_provider_by_id(&current, "agy")?
            .filter(crate::agy_config::can_route)
        {
            if crate::live::project::agy::row_wire_protocol(&route.settings_config)
                != crate::live::project::agy::row_wire_protocol(&provider.settings_config)
            {
                return Err(AppError::InvalidInput(
                    crate::t!(
                        "Antigravity failover candidates must use the active gateway's API format",
                        "Antigravity 故障转移候选必须与当前网关使用相同的 API 格式"
                    )
                    .into(),
                ));
            }
        }
    }
    Ok(())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct AutoFailoverGate {
    pub(crate) queue_empty: bool,
    pub(crate) proxy_running: bool,
    pub(crate) current_app_takeover_active: bool,
}

impl AutoFailoverGate {
    pub(crate) fn proxy_ready(&self) -> bool {
        self.proxy_running && self.current_app_takeover_active
    }

    pub(crate) fn needs_proxy_bootstrap(&self) -> bool {
        !self.proxy_ready()
    }
}

pub(crate) fn auto_failover_queue_empty_message() -> String {
    crate::t!(
        "Failover queue is empty. Add at least one provider before enabling automatic failover.",
        "故障转移队列为空，无法开启。请先添加至少一个供应商。"
    )
    .to_string()
}

pub(crate) fn auto_failover_proxy_required_message() -> String {
    crate::t!(
        "Automatic failover requires proxy routing for this app. Enable proxy takeover for the app first.",
        "故障转移需要当前应用走代理。请先开启代理并让当前应用接入代理。"
    )
    .to_string()
}

pub(crate) fn auto_failover_queue_empty_error() -> AppError {
    AppError::InvalidInput(auto_failover_queue_empty_message())
}

pub(crate) fn auto_failover_proxy_required_error() -> AppError {
    AppError::InvalidInput(auto_failover_proxy_required_message())
}

pub(crate) fn ensure_auto_failover_queue_ready(gate: &AutoFailoverGate) -> Result<(), AppError> {
    if gate.queue_empty {
        Err(auto_failover_queue_empty_error())
    } else {
        Ok(())
    }
}

pub(crate) fn ensure_auto_failover_ready(gate: &AutoFailoverGate) -> Result<(), AppError> {
    ensure_auto_failover_queue_ready(gate)?;
    if gate.needs_proxy_bootstrap() {
        Err(auto_failover_proxy_required_error())
    } else {
        Ok(())
    }
}

pub(crate) async fn inspect_auto_failover_gate(
    state: &AppState,
    app_type: &AppType,
) -> Result<AutoFailoverGate, AppError> {
    let queue_empty = state.db.get_failover_queue(app_type.as_str())?.is_empty();
    let status = state.proxy_service.get_status().await;
    let takeover = state
        .proxy_service
        .get_takeover_status()
        .await
        .map_err(AppError::Message)?;

    Ok(AutoFailoverGate {
        queue_empty,
        proxy_running: status.running,
        current_app_takeover_active: takeover_enabled_for(&takeover, app_type),
    })
}

fn takeover_enabled_for(takeover: &ProxyTakeoverStatus, app_type: &AppType) -> bool {
    match app_type {
        AppType::Claude => takeover.claude,
        AppType::Codex => takeover.codex,
        AppType::Gemini => takeover.gemini,
        AppType::GrokBuild => takeover.grokbuild,
        AppType::Agy => takeover.agy,
        AppType::OpenCode | AppType::Hermes | AppType::OpenClaw | AppType::Pi => false,
    }
}

#[cfg(test)]
mod agy_candidate_tests {
    use super::*;
    use crate::{Database, Provider};
    use serde_json::json;
    #[test]
    fn agy_queue_admission_requires_routable_and_matching_protocol() {
        let dir = tempfile::tempdir().unwrap();
        let _env = crate::test_support::TestEnvGuard::isolated(dir.path());
        let db = Database::memory().unwrap();
        for (id, protocol, key, ca) in [
            ("active", "openai", "key", None),
            ("compatible", "openai", "key", None),
            ("different", "genai", "key", None),
            ("keyless", "openai", "", None),
            ("ca", "openai", "key", Some("cert.pem")),
        ] {
            let provider = Provider::with_id(
                id.into(),
                id.into(),
                json!({"env":{"GEMINI_API_KEY":key,"GOOGLE_GEMINI_BASE_URL":"https://example.test"},"gateway":{"wireProtocol":protocol,"caCertPath":ca}}),
                None,
            );
            db.save_provider("agy", &provider).unwrap();
        }
        let mut official = Provider::with_id(
            "official".into(),
            "Official".into(),
            json!({"env":{}}),
            None,
        );
        official.category = Some("official".into());
        db.save_provider("agy", &official).unwrap();
        db.set_current_provider("agy", "active").unwrap();
        assert!(validate_candidate(&db, &AppType::Agy, "compatible").is_ok());
        for id in ["different", "keyless", "ca", "official"] {
            assert!(validate_candidate(&db, &AppType::Agy, id).is_err(), "{id}");
            assert!(!db.is_in_failover_queue("agy", id).unwrap());
        }
    }
}
