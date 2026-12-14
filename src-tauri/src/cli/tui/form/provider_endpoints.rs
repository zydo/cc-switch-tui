//! The provider's shared endpoints in an app's form: every wire format the
//! provider serves is shown and edited here, whichever one this app uses.

use crate::app_config::AppType;
use crate::domain::{self, AuthHeader, Credential, Dialect, Endpoint, Resolution, WireFormat};
use crate::provider::Provider;

use super::{ClaudeApiFormat, GeminiAuthType, ProviderAddFormState};

/// The rows of the endpoint section, in display order.
pub(crate) const ENDPOINT_FORMATS: [WireFormat; 4] = [
    WireFormat::OpenAiChat,
    WireFormat::OpenAiResponses,
    WireFormat::Anthropic,
    WireFormat::Gemini,
];

/// Formats an app's copy can be set to (directly or through the proxy).
pub(crate) fn copy_formats(app: &AppType) -> &'static [WireFormat] {
    use WireFormat::*;
    match app {
        AppType::Claude => &[Anthropic, OpenAiChat, OpenAiResponses, Gemini],
        AppType::Codex | AppType::GrokBuild => &[OpenAiResponses, OpenAiChat, Anthropic],
        AppType::Agy => &[Gemini, OpenAiChat, Anthropic],
        _ => &[],
    }
}

pub(crate) fn endpoint_index(format: WireFormat) -> usize {
    ENDPOINT_FORMATS
        .iter()
        .position(|known| *known == format)
        .unwrap_or(0)
}

/// How this app reaches the provider, for the read-only summary row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct EndpointUse {
    pub format: WireFormat,
    pub direct: bool,
}

fn claude_format(format: WireFormat) -> ClaudeApiFormat {
    match format {
        WireFormat::Anthropic => ClaudeApiFormat::Anthropic,
        WireFormat::OpenAiChat => ClaudeApiFormat::OpenAiChat,
        WireFormat::OpenAiResponses => ClaudeApiFormat::OpenAiResponses,
        WireFormat::Gemini => ClaudeApiFormat::GeminiNative,
    }
}

impl ProviderAddFormState {
    /// Whether this form edits the shared endpoint list: API-key providers
    /// of the apps whose copy can point at any of several formats.
    pub fn uses_shared_endpoints(&self) -> bool {
        match self.app_type {
            AppType::Claude => {
                !self.is_claude_codex_oauth_provider()
                    && !self.is_xai_oauth_provider()
                    && !self.is_claude_github_copilot_provider()
                    && !self.is_claude_official_provider()
            }
            AppType::Codex => !self.is_xai_oauth_provider() && !self.is_codex_official_provider(),
            AppType::GrokBuild => {
                !self.is_claude_codex_oauth_provider() && !self.is_grok_official_provider()
            }
            AppType::Agy => {
                !self.is_claude_codex_oauth_provider()
                    && !self.is_xai_oauth_provider()
                    && self.gemini_auth_type == GeminiAuthType::ApiKey
            }
            _ => false,
        }
    }

    pub(crate) fn endpoint_url(&self, format: WireFormat) -> &str {
        self.endpoint_urls[endpoint_index(format)].value.trim()
    }

    /// The format the copy currently points at, from the app's own fields.
    pub(crate) fn copy_format(&self) -> Option<WireFormat> {
        Some(match self.app_type {
            AppType::Claude | AppType::Codex => match self.claude_api_format {
                ClaudeApiFormat::Anthropic => WireFormat::Anthropic,
                ClaudeApiFormat::OpenAiChat => WireFormat::OpenAiChat,
                ClaudeApiFormat::OpenAiResponses => WireFormat::OpenAiResponses,
                ClaudeApiFormat::GeminiNative => WireFormat::Gemini,
            },
            AppType::GrokBuild => match self.grok_api_backend.value.trim() {
                "chat_completions" => WireFormat::OpenAiChat,
                "messages" => WireFormat::Anthropic,
                _ => WireFormat::OpenAiResponses,
            },
            AppType::Agy => match self.agy_wire_protocol.as_str() {
                "openai" => WireFormat::OpenAiChat,
                "anthropic" => WireFormat::Anthropic,
                _ => WireFormat::Gemini,
            },
            _ => return None,
        })
    }

    fn app_base_url(&self) -> Option<String> {
        let url = match self.app_type {
            AppType::Claude => &self.claude_base_url,
            AppType::Codex => &self.codex_base_url,
            AppType::GrokBuild => &self.grok_base_url,
            AppType::Agy => &self.gemini_base_url,
            _ => return None,
        };
        Some(url.value.trim().to_string()).filter(|url| !url.is_empty())
    }

    /// The endpoints as edited, keeping each one's dialect and settings
    /// while its URL is unchanged.
    pub(crate) fn form_endpoints(&self) -> Vec<Endpoint> {
        let mut order: Vec<WireFormat> = self.endpoint_base.iter().map(|e| e.format).collect();
        for format in ENDPOINT_FORMATS {
            if !order.contains(&format) {
                order.push(format);
            }
        }
        order
            .into_iter()
            .filter_map(|format| {
                let url = self.endpoint_url(format);
                if url.is_empty() {
                    return None;
                }
                let base = self.endpoint_base.iter().find(|e| e.format == format);
                Some(match base {
                    Some(endpoint) if endpoint.base_url.trim() == url => endpoint.clone(),
                    Some(endpoint) => {
                        let mut endpoint = endpoint.clone();
                        endpoint.base_url = url.to_string();
                        endpoint.alternates.clear();
                        endpoint.auto_select = false;
                        endpoint.full_url = false;
                        if !endpoint.dialect_chosen {
                            endpoint.dialect = Dialect::infer(format, url);
                        }
                        endpoint
                    }
                    None => {
                        let mut endpoint = Endpoint::new(format, Dialect::infer(format, url), url);
                        // A sibling endpoint's chosen dialect (a vendor
                        // preset's) is the vendor's, whatever the format.
                        if let Some(chosen) = self.endpoint_base.iter().find(|e| e.dialect_chosen) {
                            endpoint.dialect = chosen.dialect;
                            endpoint.dialect_chosen = true;
                        }
                        endpoint
                    }
                })
            })
            .collect()
    }

    /// Which endpoint this app uses with the current rows and choice.
    pub(crate) fn endpoint_use(&self) -> Option<EndpointUse> {
        let allowed = copy_formats(&self.app_type);
        let current = self.copy_format();
        let mut provider = domain::Provider::new(
            "form",
            "form",
            Credential::ApiKey {
                key: "form".into(),
                header: AuthHeader::Default,
            },
        );
        provider.endpoints = self
            .form_endpoints()
            .into_iter()
            .filter(|endpoint| allowed.contains(&endpoint.format))
            .map(|mut endpoint| {
                endpoint.full_url = self.is_full_url && Some(endpoint.format) == current;
                endpoint
            })
            .collect();
        match domain::resolve_choosing(&self.app_type, &provider, self.endpoint_override) {
            Resolution::Direct(endpoint) => Some(EndpointUse {
                format: endpoint.format,
                direct: true,
            }),
            Resolution::Routed(route) => Some(EndpointUse {
                format: route.endpoint.format,
                direct: false,
            }),
            Resolution::Unavailable(_) => None,
        }
    }

    /// Point the app's own URL and format fields at the endpoint it uses.
    pub(crate) fn sync_app_fields_from_endpoints(&mut self) {
        if !self.uses_shared_endpoints() {
            return;
        }
        // A choice whose endpoint was cleared falls back to Auto.
        if self
            .endpoint_override
            .is_some_and(|format| self.endpoint_url(format).is_empty())
        {
            self.endpoint_override = None;
        }
        // Rows never filled in, while the app's own URL is (set directly,
        // as tests and older code paths do): that URL is the endpoint.
        if !self.endpoint_rows_touched
            && self.endpoint_base.is_empty()
            && ENDPOINT_FORMATS
                .iter()
                .all(|format| self.endpoint_url(*format).is_empty())
        {
            if let (Some(format), Some(url)) = (self.copy_format(), self.app_base_url()) {
                self.endpoint_urls[endpoint_index(format)].set(url);
            }
        }
        let Some(used) = self.endpoint_use() else {
            return;
        };
        // A complete request URL belongs to the endpoint it was set on.
        if self.copy_format() != Some(used.format) {
            self.is_full_url = false;
        }
        let url = self.endpoint_url(used.format).to_string();
        match self.app_type {
            AppType::Claude => {
                self.claude_base_url.set(url);
                self.claude_api_format = claude_format(used.format);
            }
            AppType::Codex => {
                self.codex_base_url.set(url);
                self.claude_api_format = claude_format(used.format);
            }
            AppType::GrokBuild => {
                self.grok_base_url.set(url);
                self.grok_api_backend.set(match used.format {
                    WireFormat::OpenAiChat => "chat_completions",
                    WireFormat::Anthropic => "messages",
                    _ => "responses",
                });
            }
            AppType::Agy => {
                self.gemini_base_url.set(url);
                self.agy_wire_protocol = match used.format {
                    WireFormat::OpenAiChat => "openai",
                    WireFormat::Anthropic => "anthropic",
                    _ => "genai",
                }
                .into();
            }
            _ => {}
        }
    }

    /// Fill the endpoint rows from `provider`: the pool's endpoints when the
    /// copy carries them, else the copy's own plus its vendor preset's. A
    /// copy pointing elsewhere than the automatic choice keeps that choice.
    pub(crate) fn load_shared_endpoints(&mut self, provider: &Provider) {
        let meta = provider.meta.as_ref();
        self.endpoint_override = meta.and_then(|meta| meta.endpoint_override);
        let mut endpoints = meta
            .and_then(|meta| meta.pool_endpoints.clone())
            .unwrap_or_default();
        self.endpoints_from_pool = !endpoints.is_empty();
        if self.endpoints_from_pool {
            // The copy's own URL wins over the list (an edit in the JSON
            // editor changes the copy, not the list).
            let mut own = provider.clone();
            if let Some(meta) = own.meta.as_mut() {
                meta.pool_endpoints = None;
            }
            for endpoint in crate::pool::split(&self.app_type, &own, None).0.endpoints {
                match endpoints
                    .iter_mut()
                    .find(|known| known.format == endpoint.format)
                {
                    Some(known) if known.base_url.trim() != endpoint.base_url.trim() => {
                        known.base_url = endpoint.base_url;
                    }
                    Some(_) => {}
                    None => endpoints.push(endpoint),
                }
            }
        } else {
            endpoints = crate::pool::split(&self.app_type, provider, None)
                .0
                .endpoints;
            if let Some(preset) =
                crate::services::provider::effective_preset(&self.app_type, provider)
            {
                for endpoint in crate::provider_preset_builtin::preset_endpoints(preset) {
                    if !endpoints
                        .iter()
                        .any(|known| known.format == endpoint.format)
                    {
                        endpoints.push(endpoint);
                    }
                }
            }
        }
        for (index, format) in ENDPOINT_FORMATS.iter().enumerate() {
            let url = endpoints
                .iter()
                .find(|endpoint| endpoint.format == *format)
                .map(|endpoint| endpoint.base_url.clone())
                .unwrap_or_default();
            self.endpoint_urls[index].set(url);
        }
        self.endpoint_base = endpoints;
        if self.endpoint_override.is_none() && self.uses_shared_endpoints() {
            let current = self.copy_format();
            let auto = self.endpoint_use().map(|used| used.format);
            if let Some(current) = current
                .filter(|format| Some(*format) != auto && !self.endpoint_url(*format).is_empty())
            {
                self.endpoint_override = Some(current);
            }
        }
    }

    /// Reload the rows after a template replaced the form's fields.
    pub(crate) fn reload_shared_endpoints(&mut self) {
        for row in self.endpoint_urls.iter_mut() {
            row.set("");
        }
        self.endpoint_base.clear();
        self.endpoints_from_pool = false;
        self.endpoint_rows_touched = false;
        self.endpoint_override = None;
        if let Ok(provider) = serde_json::from_value::<Provider>(self.to_provider_json_value()) {
            self.load_shared_endpoints(&provider);
        }
        self.sync_app_fields_from_endpoints();
    }

    /// Advanced choice: Auto, then each format that has an endpoint the app
    /// can use.
    pub(crate) fn cycle_endpoint_override(&mut self) {
        let allowed = copy_formats(&self.app_type);
        let choices: Vec<WireFormat> = ENDPOINT_FORMATS
            .into_iter()
            .filter(|format| allowed.contains(format) && !self.endpoint_url(*format).is_empty())
            .collect();
        self.endpoint_override = match self.endpoint_override {
            None => choices.first().copied(),
            Some(current) => choices
                .iter()
                .position(|format| *format == current)
                .and_then(|index| choices.get(index + 1).copied()),
        };
        self.sync_app_fields_from_endpoints();
    }

    /// At least one of the OpenAI Chat, OpenAI Responses or Anthropic
    /// endpoints must be filled in (Antigravity also takes Gemini alone),
    /// and one of them must be usable by this app.
    pub(crate) fn shared_endpoints_missing(&self) -> bool {
        if !self.uses_shared_endpoints() {
            return false;
        }
        let none_filled = [
            WireFormat::OpenAiChat,
            WireFormat::OpenAiResponses,
            WireFormat::Anthropic,
        ]
        .iter()
        .all(|format| self.endpoint_url(*format).is_empty())
            && !(self.app_type == AppType::Agy
                && !self.endpoint_url(WireFormat::Gemini).is_empty());
        none_filled || self.endpoint_use().is_none()
    }
}
