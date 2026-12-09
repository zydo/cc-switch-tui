use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::app_config::AppType;

/// Model slots an app can fill. Apps use the subset they know.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModelRole {
    Main,
    Haiku,
    Sonnet,
    Opus,
    Reasoning,
}

/// What one app overrides for one provider of the pool.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AppBinding {
    pub app: AppType,
    pub provider_id: String,
    /// Model per slot; an empty map uses the provider's default model.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub models: BTreeMap<ModelRole, String>,
    /// Position in this app's failover queue, if queued.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failover_position: Option<u32>,
    /// App-specific options the generated live config merges in (for example
    /// extra `config.toml` keys for Codex or env entries for Claude Code).
    #[serde(default, skip_serializing_if = "Value::is_null")]
    pub settings: Value,
}

impl AppBinding {
    pub fn new(app: AppType, provider_id: impl Into<String>) -> Self {
        Self {
            app,
            provider_id: provider_id.into(),
            models: BTreeMap::new(),
            failover_position: None,
            settings: Value::Null,
        }
    }

    pub fn model(&self, role: ModelRole) -> Option<&str> {
        self.models
            .get(&role)
            .or_else(|| self.models.get(&ModelRole::Main))
            .map(String::as_str)
    }
}
