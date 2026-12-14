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

    /// Apps that may use this subscription (docs/subscription-compatibility.md:
    /// every app except where direct use of the credentials is restricted).
    /// Tokens are injected by the local proxy; apps it does not take over
    /// (OpenCode, Hermes, OpenClaw, Pi) address the subscription's card at
    /// the proxy.
    pub fn allowed_apps(self) -> &'static [AppType] {
        match self {
            OAuthKind::ChatGpt | OAuthKind::Xai => &[
                AppType::Claude,
                AppType::Codex,
                AppType::GrokBuild,
                AppType::Agy,
                AppType::OpenCode,
                AppType::Hermes,
                AppType::OpenClaw,
                AppType::Pi,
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

impl OAuthKind {
    pub fn label(self) -> &'static str {
        match self {
            OAuthKind::ChatGpt => "ChatGPT",
            OAuthKind::Xai => "xAI (Grok)",
            OAuthKind::GithubCopilot => "GitHub Copilot",
        }
    }
}

/// Names the cards of a sign-in had before they were called "… Sign On".
const FORMER_SIGN_ON_NAMES: &[&str] = &[
    "Claude Official",
    "OpenAI Official",
    "Grok Official",
    "Google Official",
    "Codex",
    "xAI (Grok)",
    "GitHub Copilot",
];

/// The card name of a sign-in: "<the app or service> Sign On". API keys of
/// the same vendors are "<vendor> API".
pub fn sign_on_name(credential: &Credential) -> Option<&'static str> {
    Some(match credential {
        Credential::AppLogin { app } => match app {
            AppType::Claude => "Claude Code Sign On",
            AppType::Codex => "Codex Sign On",
            AppType::GrokBuild => "Grok Sign On",
            AppType::Agy => "Antigravity CLI Sign On",
            AppType::Gemini => "Gemini CLI Sign On",
            _ => return None,
        },
        Credential::OAuth { kind, .. } => match kind {
            OAuthKind::ChatGpt => "Codex Sign On",
            OAuthKind::Xai => "Grok Sign On",
            OAuthKind::GithubCopilot => "GitHub Copilot Sign On",
        },
        Credential::ApiKey { .. } => return None,
    })
}

/// The new name of a sign-in card that still has its former default name.
pub fn renamed_sign_on(credential: &Credential, name: &str) -> Option<&'static str> {
    FORMER_SIGN_ON_NAMES
        .contains(&name.trim())
        .then(|| sign_on_name(credential))
        .flatten()
}

impl Credential {
    /// A one-line description that never shows the secret: an API key is
    /// shown by its last four characters.
    pub fn describe(&self) -> String {
        match self {
            Credential::AppLogin { app } => format!("{} sign-in", app.as_str()),
            Credential::ApiKey { key, .. } if key.chars().count() > 8 => {
                let tail: String = key
                    .chars()
                    .rev()
                    .take(4)
                    .collect::<Vec<_>>()
                    .into_iter()
                    .rev()
                    .collect();
                format!("API key …{tail}")
            }
            Credential::ApiKey { key, .. } if key.is_empty() => "API key (empty)".to_string(),
            Credential::ApiKey { .. } => "API key".to_string(),
            Credential::OAuth { kind, account_id } => match account_id {
                Some(account) => format!("{} ({account})", kind.label()),
                None => kind.label().to_string(),
            },
        }
    }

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
            // Another account than the app's own login goes through the proxy
            // in the subscription's own app too, unless that app can switch
            // its login to it (Codex takes a ChatGPT login into auth.json).
            Credential::OAuth {
                kind,
                account_id: Some(_),
            } => !(kind.native_app() == Some(app.clone()) && *kind == OAuthKind::ChatGpt),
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
    fn subscriptions_serve_every_app_that_may_use_them() {
        let chatgpt = Credential::OAuth {
            kind: OAuthKind::ChatGpt,
            account_id: None,
        };
        assert!(chatgpt.usable_by(&AppType::Claude));
        assert!(chatgpt.usable_by(&AppType::OpenCode));
        // Gemini CLI is not served yet; Copilot stays in Claude Code.
        assert!(!chatgpt.usable_by(&AppType::Gemini));
        let copilot = Credential::OAuth {
            kind: OAuthKind::GithubCopilot,
            account_id: None,
        };
        assert!(!copilot.usable_by(&AppType::OpenCode));
        assert_eq!(
            OAuthKind::from_legacy_provider_type("codex_oauth"),
            Some(OAuthKind::ChatGpt)
        );
    }
}
