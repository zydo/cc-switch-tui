//! How an app reaches a provider.

use serde::Serialize;

use super::{AppBinding, Credential, DialectCaps, Endpoint, Provider, WireFormat};
use crate::app_config::AppType;

/// What the local proxy needs to serve one request: the client's format, the
/// upstream endpoint with its capabilities, and the provider that answers.
/// The provider id scopes opaque reasoning envelopes to it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ResolvedRoute {
    pub app: AppType,
    pub provider_id: String,
    pub client: WireFormat,
    pub endpoint: Endpoint,
    pub caps: DialectCaps,
    pub credential: Credential,
}

impl ResolvedRoute {
    /// Same format on both sides: the body passes through the hub untouched.
    pub fn is_passthrough(&self) -> bool {
        self.client == self.endpoint.format
    }
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub enum Unavailable {
    /// The credential belongs to another app or the app cannot use it.
    CredentialNotAllowed,
    /// The provider declares no endpoint.
    NoEndpoint,
    /// No endpoint speaks a format the app accepts, and the app has no proxy.
    NoCompatibleFormat,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub enum Resolution {
    /// The app talks to the endpoint itself.
    Direct(Endpoint),
    /// The app talks to the local proxy, which forwards along this route.
    Routed(ResolvedRoute),
    Unavailable(Unavailable),
}

/// Formats an app can be configured to send to an upstream directly.
pub fn native_formats(app: &AppType) -> &'static [WireFormat] {
    use WireFormat::*;
    match app {
        AppType::Claude => &[Anthropic],
        AppType::Codex => &[OpenAiResponses],
        AppType::GrokBuild => &[OpenAiResponses, OpenAiChat, Anthropic],
        AppType::Gemini => &[Gemini],
        AppType::Agy => &[Gemini, OpenAiChat],
        AppType::OpenCode | AppType::Pi => &[Anthropic, OpenAiChat, OpenAiResponses, Gemini],
        AppType::OpenClaw => &[Anthropic, OpenAiChat, OpenAiResponses, Gemini],
        AppType::Hermes => &[OpenAiChat, OpenAiResponses, Anthropic],
    }
}

/// The format an app sends to the local proxy, if the proxy serves it.
pub fn proxy_client_format(app: &AppType) -> Option<WireFormat> {
    match app {
        AppType::Claude => Some(WireFormat::Anthropic),
        AppType::Codex | AppType::GrokBuild => Some(WireFormat::OpenAiResponses),
        AppType::Gemini => Some(WireFormat::Gemini),
        AppType::Agy => Some(WireFormat::OpenAiChat),
        _ => None,
    }
}

/// The format `app` sends when it reaches `provider` through the proxy. Apps
/// the proxy does not take over send Responses to a subscription's card
/// address (`/p/<app>/<id>/v1/responses`).
fn routed_client_format(app: &AppType, provider: &Provider) -> Option<WireFormat> {
    proxy_client_format(app).or_else(|| {
        (app.is_additive_mode() && provider.credential.oauth_kind().is_some())
            .then_some(WireFormat::OpenAiResponses)
    })
}

/// Preference among endpoints for a routed client: its own format first, then
/// the closest relative.
fn route_preference(client: WireFormat) -> [WireFormat; 4] {
    use WireFormat::*;
    match client {
        Anthropic => [Anthropic, OpenAiResponses, OpenAiChat, Gemini],
        OpenAiResponses => [OpenAiResponses, OpenAiChat, Anthropic, Gemini],
        OpenAiChat => [OpenAiChat, OpenAiResponses, Anthropic, Gemini],
        Gemini => [Gemini, OpenAiResponses, OpenAiChat, Anthropic],
    }
}

/// Whether the app's own settings can express `endpoint`. Claude Code and
/// Codex append their own request path, so a complete URL needs the proxy;
/// Antigravity's OpenAI gateway only takes a bare or `/v1` base.
fn directly_reachable(app: &AppType, endpoint: &Endpoint) -> bool {
    match app {
        AppType::Claude | AppType::Codex => !endpoint.full_url,
        AppType::Agy if endpoint.format == WireFormat::OpenAiChat => {
            reqwest::Url::parse(endpoint.base_url.trim()).map_or(true, |url| {
                let path = url.path().trim_end_matches('/');
                path.is_empty() || path.ends_with("/v1")
            })
        }
        _ => true,
    }
}

pub fn resolve(app: &AppType, provider: &Provider, _binding: Option<&AppBinding>) -> Resolution {
    if !provider.credential.usable_by(app) {
        return Resolution::Unavailable(Unavailable::CredentialNotAllowed);
    }
    if provider.endpoints.is_empty() {
        return Resolution::Unavailable(Unavailable::NoEndpoint);
    }
    if !provider.credential.needs_proxy_for(app) {
        for format in native_formats(app) {
            if let Some(endpoint) = provider
                .endpoint(*format)
                .filter(|endpoint| directly_reachable(app, endpoint))
            {
                return Resolution::Direct(endpoint.clone());
            }
        }
    }
    let Some(client) = routed_client_format(app, provider) else {
        return Resolution::Unavailable(Unavailable::NoCompatibleFormat);
    };
    for format in route_preference(client) {
        if let Some(endpoint) = provider.endpoint(format) {
            return Resolution::Routed(ResolvedRoute {
                app: app.clone(),
                provider_id: provider.id.clone(),
                client,
                caps: endpoint.caps(),
                endpoint: endpoint.clone(),
                credential: provider.credential.clone(),
            });
        }
    }
    Resolution::Unavailable(Unavailable::NoCompatibleFormat)
}

/// Like [`resolve`], but uses the endpoint in `chosen` format when the
/// provider has one (the user's per-app choice): directly when the app can
/// send that format itself, else through the local proxy.
pub fn resolve_choosing(
    app: &AppType,
    provider: &Provider,
    chosen: Option<WireFormat>,
) -> Resolution {
    let Some(endpoint) = chosen.and_then(|format| provider.endpoint(format)) else {
        return resolve(app, provider, None);
    };
    if !provider.credential.usable_by(app) {
        return Resolution::Unavailable(Unavailable::CredentialNotAllowed);
    }
    if !provider.credential.needs_proxy_for(app)
        && native_formats(app).contains(&endpoint.format)
        && directly_reachable(app, endpoint)
    {
        return Resolution::Direct(endpoint.clone());
    }
    match routed_client_format(app, provider) {
        Some(client) => Resolution::Routed(ResolvedRoute {
            app: app.clone(),
            provider_id: provider.id.clone(),
            client,
            caps: endpoint.caps(),
            endpoint: endpoint.clone(),
            credential: provider.credential.clone(),
        }),
        None => Resolution::Unavailable(Unavailable::NoCompatibleFormat),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::domain::{AuthHeader, Dialect, OAuthKind};

    fn keyed(endpoints: &[(WireFormat, Dialect)]) -> Provider {
        let mut provider = Provider::new(
            "p",
            "P",
            Credential::ApiKey {
                key: "k".into(),
                header: AuthHeader::Default,
            },
        );
        for (format, dialect) in endpoints {
            provider =
                provider.with_endpoint(Endpoint::new(*format, *dialect, "https://example.com"));
        }
        provider
    }

    #[test]
    fn a_chosen_endpoint_is_used_directly_or_through_the_proxy() {
        let provider = keyed(&[
            (WireFormat::Anthropic, Dialect::Standard),
            (WireFormat::OpenAiChat, Dialect::Standard),
            (WireFormat::OpenAiResponses, Dialect::Standard),
        ]);
        // Grok sends all three itself.
        assert!(matches!(
            resolve_choosing(&AppType::GrokBuild, &provider, Some(WireFormat::OpenAiChat)),
            Resolution::Direct(endpoint) if endpoint.format == WireFormat::OpenAiChat
        ));
        // Claude Code reaches Chat only through the proxy.
        assert!(matches!(
            resolve_choosing(&AppType::Claude, &provider, Some(WireFormat::OpenAiChat)),
            Resolution::Routed(route) if route.endpoint.format == WireFormat::OpenAiChat
        ));
        // A choice without an endpoint is automatic.
        assert_eq!(
            resolve_choosing(&AppType::Claude, &provider, Some(WireFormat::Gemini)),
            resolve(&AppType::Claude, &provider, None)
        );
    }

    #[test]
    fn native_format_is_direct() {
        let provider = keyed(&[(WireFormat::Anthropic, Dialect::Standard)]);
        assert!(matches!(
            resolve(&AppType::Claude, &provider, None),
            Resolution::Direct(_)
        ));
        assert!(matches!(
            resolve(&AppType::OpenCode, &provider, None),
            Resolution::Direct(_)
        ));
    }

    #[test]
    fn foreign_format_is_routed_for_proxied_apps_only() {
        let provider = keyed(&[(WireFormat::OpenAiChat, Dialect::DeepSeek)]);
        match resolve(&AppType::Claude, &provider, None) {
            Resolution::Routed(route) => {
                assert_eq!(route.client, WireFormat::Anthropic);
                assert!(route.caps.replay_reasoning_content);
            }
            other => panic!("{other:?}"),
        }
        let gemini_only = keyed(&[(WireFormat::Gemini, Dialect::Standard)]);
        assert_eq!(
            resolve(&AppType::Hermes, &gemini_only, None),
            Resolution::Unavailable(Unavailable::NoCompatibleFormat)
        );
    }

    #[test]
    fn subscriptions_always_route_and_respect_allowed_apps() {
        let provider = Provider::new(
            "c",
            "ChatGPT",
            Credential::OAuth {
                kind: OAuthKind::ChatGpt,
                account_id: None,
            },
        )
        .with_endpoint(Endpoint::new(
            WireFormat::OpenAiResponses,
            Dialect::CodexOAuth,
            "https://chatgpt.com/backend-api/codex",
        ));
        // Codex signs in with ChatGPT itself.
        assert!(matches!(
            resolve(&AppType::Codex, &provider, None),
            Resolution::Direct(_)
        ));
        assert!(matches!(
            resolve(&AppType::Claude, &provider, None),
            Resolution::Routed(_)
        ));
        // Apps the proxy does not take over send Responses to the card.
        let Resolution::Routed(route) = resolve(&AppType::OpenCode, &provider, None) else {
            panic!("OpenCode should reach the subscription through the proxy");
        };
        assert_eq!(route.client, WireFormat::OpenAiResponses);
        assert_eq!(
            resolve(&AppType::Gemini, &provider, None),
            Resolution::Unavailable(Unavailable::CredentialNotAllowed)
        );
    }

    #[test]
    fn route_prefers_the_clients_own_format() {
        let provider = keyed(&[
            (WireFormat::OpenAiChat, Dialect::Standard),
            (WireFormat::Anthropic, Dialect::Standard),
        ]);
        let Resolution::Routed(route) = resolve(&AppType::Codex, &provider, None) else {
            panic!("expected a route");
        };
        assert_eq!(route.endpoint.format, WireFormat::OpenAiChat);
        assert!(!route.is_passthrough());
    }
}
