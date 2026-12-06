use super::{AuthInfo, AuthStrategy, CodexAdapter, ProviderAdapter, XAI_API_BASE_URL};
use crate::{provider::Provider, proxy::error::ProxyError};
use reqwest::RequestBuilder;

/// Custom profiles use the existing Responses adapter. The native Official
/// entry has no stored API key/profile: routing it uses the managed xAI account.
pub struct GrokBuildAdapter;

pub(super) fn is_official(provider: &Provider) -> bool {
    provider.category.as_deref() == Some("official") && !provider.is_codex_oauth()
}

impl ProviderAdapter for GrokBuildAdapter {
    fn name(&self) -> &'static str {
        "Grok Build"
    }
    fn extract_base_url(&self, provider: &Provider) -> Result<String, ProxyError> {
        if provider.is_codex_oauth() {
            return Ok(super::ProviderType::CodexOAuth.default_endpoint().into());
        }
        if is_official(provider) {
            return Ok(XAI_API_BASE_URL.into());
        }
        CodexAdapter::new().extract_base_url(provider)
    }
    fn extract_auth(&self, provider: &Provider) -> Option<AuthInfo> {
        if provider.is_codex_oauth() {
            return Some(AuthInfo::new(
                "codex_oauth_placeholder".into(),
                AuthStrategy::CodexOAuth,
            ));
        }
        if is_official(provider) {
            return Some(AuthInfo::new(
                "xai_oauth_placeholder".into(),
                AuthStrategy::XaiOAuth,
            ));
        }
        CodexAdapter::new().extract_auth(provider)
    }
    fn build_url(&self, base: &str, endpoint: &str) -> String {
        if base == super::ProviderType::CodexOAuth.default_endpoint() {
            let path = endpoint
                .strip_prefix("/v1/")
                .unwrap_or_else(|| endpoint.trim_start_matches('/'));
            return format!("{base}/{path}");
        }
        CodexAdapter::new().build_url(base, endpoint)
    }
    fn needs_transform(&self, provider: &Provider) -> bool {
        provider.is_codex_oauth()
    }
    fn transform_request(
        &self,
        mut body: serde_json::Value,
        provider: &Provider,
    ) -> Result<serde_json::Value, ProxyError> {
        if provider.is_codex_oauth() {
            super::transform_responses::normalize_codex_oauth_request(
                &mut body,
                provider.codex_fast_mode_enabled(),
            );
        }
        Ok(body)
    }
    fn add_auth_headers(&self, request: RequestBuilder, auth: &AuthInfo) -> RequestBuilder {
        if auth.strategy == AuthStrategy::CodexOAuth {
            return super::ClaudeAdapter::new().add_auth_headers(request, auth);
        }
        CodexAdapter::new().add_auth_headers(request, auth)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn official_grok_routes_to_pinned_xai_with_managed_auth_without_native_credentials() {
        let mut provider = Provider::with_id(
            "grokbuild-official".into(),
            "Grok Official".into(),
            serde_json::json!({"config":""}),
            None,
        );
        provider.category = Some("official".into());
        assert_eq!(
            GrokBuildAdapter.extract_base_url(&provider).unwrap(),
            XAI_API_BASE_URL
        );
        assert_eq!(
            GrokBuildAdapter.extract_auth(&provider).unwrap().strategy,
            AuthStrategy::XaiOAuth
        );
    }
}

#[cfg(test)]
mod subscription_tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn codex_subscription_pins_destination_and_preserves_responses_tools() {
        let provider: Provider = serde_json::from_value(json!({"id":"codex","name":"Codex","settingsConfig":{"config":""},"category":"official","meta":{"providerType":"codex_oauth"}})).unwrap();
        let adapter = GrokBuildAdapter;
        let base = adapter.extract_base_url(&provider).unwrap();
        assert_eq!(
            adapter.build_url(&base, "/v1/responses"),
            "https://chatgpt.com/backend-api/codex/responses"
        );
        assert_eq!(
            adapter.extract_auth(&provider).unwrap().strategy,
            AuthStrategy::CodexOAuth
        );
        let input = json!([{"type":"function_call_output","call_id":"call1","output":"result"}]);
        let body = adapter.transform_request(json!({"model":"gpt-6.2-sol","input":input,"max_output_tokens":32,"temperature":0.5,"stream":false}), &provider).unwrap();
        assert_eq!(body["input"], input);
        assert_eq!(body["store"], false);
        assert_eq!(body["stream"], true);
        assert!(body.get("max_output_tokens").is_none());
        assert!(body.get("temperature").is_none());
    }
}
