use serde::{Deserialize, Serialize};

use crate::app_config::AppType;

/// Subscriptions whose tokens this manager obtains and refreshes itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OAuthKind {
    /// ChatGPT login (Codex subscription).
    ChatGpt,
    Xai,
    GithubCopilot,
}

impl OAuthKind {
    pub const ALL: [OAuthKind; 3] = [OAuthKind::ChatGpt, OAuthKind::Xai, OAuthKind::GithubCopilot];

    pub fn as_str(self) -> &'static str {
        match self {
            OAuthKind::ChatGpt => "chat_gpt",
            OAuthKind::Xai => "xai",
            OAuthKind::GithubCopilot => "github_copilot",
        }
    }

    /// The `meta.providerType` value the old schema used.
    pub fn legacy_provider_type(self) -> &'static str {
        match self {
            OAuthKind::ChatGpt => "codex_oauth",
            OAuthKind::Xai => "xai_oauth",
            OAuthKind::GithubCopilot => "github_copilot",
        }
    }

    pub fn from_legacy_provider_type(value: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|kind| kind.legacy_provider_type() == value)
    }

    /// The app that signs in with this subscription itself.
    pub fn native_app(self) -> Option<AppType> {
        match self {
            OAuthKind::ChatGpt => Some(AppType::Codex),
            OAuthKind::Xai => Some(AppType::GrokBuild),
            OAuthKind::GithubCopilot => None,
        }
    }

    /// Apps that may use this subscription. Tokens are injected by the local
    /// proxy, so only apps it serves can use them.
    pub fn allowed_apps(self) -> &'static [AppType] {
        match self {
            OAuthKind::ChatGpt | OAuthKind::Xai => &[
                AppType::Claude,
                AppType::Codex,
                AppType::GrokBuild,
                AppType::Agy,
            ],
            OAuthKind::GithubCopilot => &[AppType::Claude],
        }
    }
}

/// Where an API key goes when the format allows more than one header.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AuthHeader {
    /// The format's usual header (`x-api-key` for Anthropic, bearer for
    /// OpenAI formats, `x-goog-api-key` for Gemini).
    #[default]
    Default,
    Bearer,
    XApiKey,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Credential {
    /// The app's own sign-in (Claude.ai in Claude Code, `codex login`, Google
    /// sign-in for Gemini CLI or Antigravity). Nothing is stored here and only
    /// that app can use it.
    AppLogin { app: AppType },
    ApiKey {
        key: String,
        #[serde(default)]
        header: AuthHeader,
    },
    OAuth {
        kind: OAuthKind,
        /// Managed account to use; `None` means the default account.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        account_id: Option<String>,
    },
}

impl Credential {
    pub fn usable_by(&self, app: &AppType) -> bool {
        match self {
            Credential::AppLogin { app: owner } => owner == app,
            Credential::ApiKey { .. } => true,
            Credential::OAuth { kind, .. } => kind.allowed_apps().contains(app),
        }
    }

    /// Whether `app` needs the local proxy to inject the credential. A
    /// subscription's own app signs in with it natively.
    pub fn needs_proxy_for(&self, app: &AppType) -> bool {
        match self {
            Credential::OAuth { kind, .. } => kind.native_app() != Some(app.clone()),
            _ => false,
        }
    }

    pub fn oauth_kind(&self) -> Option<OAuthKind> {
        match self {
            Credential::OAuth { kind, .. } => Some(*kind),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn claude_login_stays_with_claude_code() {
        let login = Credential::AppLogin {
            app: AppType::Claude,
        };
        assert!(login.usable_by(&AppType::Claude));
        assert!(!login.usable_by(&AppType::Codex));
        assert!(!login.usable_by(&AppType::OpenCode));
    }

    #[test]
    fn subscriptions_are_limited_to_proxied_apps() {
        let chatgpt = Credential::OAuth {
            kind: OAuthKind::ChatGpt,
            account_id: None,
        };
        assert!(chatgpt.usable_by(&AppType::Claude));
        assert!(!chatgpt.usable_by(&AppType::OpenCode));
        assert_eq!(
            OAuthKind::from_legacy_provider_type("codex_oauth"),
            Some(OAuthKind::ChatGpt)
        );
    }
}
