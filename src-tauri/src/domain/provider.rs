use serde::{Deserialize, Serialize};

use super::{Credential, Dialect, DialectCaps, QuotaSource, WireFormat};
use crate::provider::{LocalProxyRequestOverrides, ProviderProxyConfig, ProviderTestConfig};

/// One way to reach a provider: a wire format, its vendor dialect and a URL.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Endpoint {
    pub format: WireFormat,
    #[serde(default)]
    pub dialect: Dialect,
    /// The dialect was chosen (by a preset or the user), not inferred from
    /// the host, so it stays when the URL changes.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub dialect_chosen: bool,
    pub base_url: String,
    /// `base_url` is the complete request URL; no path is appended.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub full_url: bool,
    /// Overrides the dialect's preset capabilities (custom providers).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub caps: Option<DialectCaps>,
    /// Alternative base URLs for latency-based selection.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub alternates: Vec<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub auto_select: bool,
}

impl Endpoint {
    pub fn new(format: WireFormat, dialect: Dialect, base_url: impl Into<String>) -> Self {
        Self {
            format,
            dialect,
            dialect_chosen: false,
            base_url: base_url.into(),
            full_url: false,
            caps: None,
            alternates: Vec::new(),
            auto_select: false,
        }
    }

    pub fn caps(&self) -> DialectCaps {
        self.caps
            .clone()
            .unwrap_or_else(|| self.dialect.caps(self.format))
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProviderBilling {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cost_multiplier: Option<String>,
    /// `response` or `request`: which model name prices a request.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pricing_model_source: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit_daily_usd: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit_monthly_usd: Option<String>,
}

/// One account at one vendor, shared by every app.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Provider {
    pub id: String,
    pub name: String,
    pub credential: Credential,
    pub endpoints: Vec<Endpoint>,
    /// Models offered; the first is the default.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub models: Vec<String>,
    #[serde(default)]
    pub quota: QuotaSource,
    #[serde(default)]
    pub billing: ProviderBilling,
    /// Upstream output ceiling used when a client sends none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_output_tokens: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub http_proxy: Option<ProviderProxyConfig>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub request_overrides: Option<LocalProxyRequestOverrides>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub test_config: Option<ProviderTestConfig>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub website_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon_color: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub created_at: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sort_index: Option<usize>,
}

impl Provider {
    pub fn new(id: impl Into<String>, name: impl Into<String>, credential: Credential) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            credential,
            endpoints: Vec::new(),
            models: Vec::new(),
            quota: QuotaSource::None,
            billing: ProviderBilling::default(),
            max_output_tokens: None,
            http_proxy: None,
            request_overrides: None,
            test_config: None,
            website_url: None,
            notes: None,
            icon: None,
            icon_color: None,
            created_at: None,
            sort_index: None,
        }
    }

    pub fn with_endpoint(mut self, endpoint: Endpoint) -> Self {
        self.endpoints.push(endpoint);
        self
    }

    pub fn endpoint(&self, format: WireFormat) -> Option<&Endpoint> {
        self.endpoints
            .iter()
            .find(|endpoint| endpoint.format == format)
    }

    pub fn default_model(&self) -> Option<&str> {
        self.models.first().map(String::as_str)
    }
}

/// `url` as a comparison key: trimmed, without a trailing slash, lowercase.
/// Two endpoints at the same key are the same address.
pub fn url_key(url: &str) -> String {
    url.trim().trim_end_matches('/').to_ascii_lowercase()
}
