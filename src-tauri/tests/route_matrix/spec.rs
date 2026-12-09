//! App-neutral upstream descriptions and the one place that knows how each app
//! stores a provider. When the provider schema changes, only this file should.

use cc_switch_lib::domain::Dialect;
use cc_switch_lib::{AppType, Provider, ProviderMeta};
use serde_json::{json, Value};

/// Upstream wire format plus dialect.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Upstream {
    Anthropic,
    OpenAiChat,
    OpenAiResponses,
    Gemini,
    /// ChatGPT backend Responses dialect, managed Codex OAuth credential.
    CodexOAuth,
    /// xAI Responses dialect, managed xAI OAuth credential.
    XaiOAuth,
    /// GitHub Copilot (Chat / Responses), managed Copilot credential.
    Copilot,
}

pub const CODEX_OAUTH_ORIGIN: &str = "https://chatgpt.com/backend-api/codex";
pub const XAI_ORIGIN: &str = "https://api.x.ai";
pub const COPILOT_ORIGIN: &str = "https://api.githubcopilot.com";

/// One provider as a test wants it, independent of any app's storage shape.
#[derive(Clone, Debug)]
pub struct Spec {
    pub id: String,
    pub upstream: Upstream,
    /// Base URL for API-key upstreams (ignored for subscriptions).
    pub base_url: String,
    pub api_key: String,
    /// Model the upstream should receive.
    pub model: String,
    /// The dialect chosen for the provider; none leaves it to the host,
    /// which for the mock upstream means Standard.
    pub dialect: Option<Dialect>,
}

impl Spec {
    pub fn new(id: &str, upstream: Upstream, base_url: &str) -> Self {
        Self {
            id: id.into(),
            upstream,
            base_url: base_url.into(),
            api_key: format!("sk-{id}-secret"),
            model: "upstream-model".into(),
            dialect: None,
        }
    }

    pub fn dialect(mut self, dialect: Option<Dialect>) -> Self {
        self.dialect = dialect;
        self
    }

    pub fn model(mut self, model: &str) -> Self {
        self.model = model.into();
        self
    }
}

fn meta(api_format: Option<&str>, provider_type: Option<&str>) -> Option<ProviderMeta> {
    Some(ProviderMeta {
        api_format: api_format.map(str::to_string),
        provider_type: provider_type.map(str::to_string),
        ..ProviderMeta::default()
    })
}

fn subscription_type(upstream: Upstream) -> Option<&'static str> {
    match upstream {
        Upstream::CodexOAuth => Some("codex_oauth"),
        Upstream::XaiOAuth => Some("xai_oauth"),
        Upstream::Copilot => Some("github_copilot"),
        _ => None,
    }
}

/// Build the stored provider for `app`.
pub fn provider(app: AppType, spec: &Spec) -> Provider {
    let (settings, meta, category) = match app {
        AppType::Claude => claude(spec),
        AppType::Codex => codex(spec),
        AppType::GrokBuild => grok(spec),
        AppType::Gemini => gemini(spec),
        AppType::Agy => agy(spec),
        other => panic!("route matrix does not cover {other:?}"),
    };
    let mut provider = Provider::with_id(spec.id.clone(), spec.id.clone(), settings, None);
    provider.meta = meta;
    if let Some(dialect) = spec.dialect {
        provider
            .meta
            .get_or_insert_with(ProviderMeta::default)
            .dialect = Some(dialect);
    }
    provider.category = category;
    provider
}

type Stored = (Value, Option<ProviderMeta>, Option<String>);

fn claude(spec: &Spec) -> Stored {
    let model_env = |base: &str, key: &str| {
        json!({
            "ANTHROPIC_BASE_URL": base,
            "ANTHROPIC_AUTH_TOKEN": key,
            "ANTHROPIC_MODEL": spec.model,
            "ANTHROPIC_DEFAULT_HAIKU_MODEL": spec.model,
            "ANTHROPIC_DEFAULT_SONNET_MODEL": spec.model,
            "ANTHROPIC_DEFAULT_OPUS_MODEL": spec.model,
        })
    };
    match spec.upstream {
        Upstream::Anthropic => (
            json!({ "env": model_env(&spec.base_url, &spec.api_key) }),
            meta(Some("anthropic"), None),
            None,
        ),
        Upstream::OpenAiChat => (
            json!({ "env": model_env(&spec.base_url, &spec.api_key) }),
            meta(Some("openai_chat"), None),
            None,
        ),
        Upstream::OpenAiResponses => (
            json!({ "env": model_env(&spec.base_url, &spec.api_key) }),
            meta(Some("openai_responses"), None),
            None,
        ),
        Upstream::Gemini => (
            json!({ "env": model_env(&spec.base_url, &spec.api_key) }),
            meta(Some("gemini_native"), None),
            None,
        ),
        Upstream::CodexOAuth => (
            json!({ "env": model_env(CODEX_OAUTH_ORIGIN, "cc-switch-tui-managed") }),
            meta(None, subscription_type(spec.upstream)),
            None,
        ),
        Upstream::XaiOAuth => (
            json!({ "env": model_env(XAI_ORIGIN, "cc-switch-tui-managed") }),
            meta(None, subscription_type(spec.upstream)),
            None,
        ),
        Upstream::Copilot => (
            json!({ "env": model_env(COPILOT_ORIGIN, "cc-switch-tui-managed") }),
            meta(Some("openai_chat"), subscription_type(spec.upstream)),
            None,
        ),
    }
}

fn codex_toml(base_url: &str, model: &str, wire_api: &str) -> String {
    format!(
        "model_provider = \"matrix\"\nmodel = \"{model}\"\n\n[model_providers.matrix]\nname = \"matrix\"\nbase_url = \"{base_url}\"\nwire_api = \"{wire_api}\"\n"
    )
}

fn codex(spec: &Spec) -> Stored {
    let keyed = |wire_api: &str, format: Option<&str>| -> Stored {
        (
            json!({
                "auth": { "OPENAI_API_KEY": spec.api_key },
                "config": codex_toml(&spec.base_url, &spec.model, wire_api),
            }),
            meta(format, None),
            None,
        )
    };
    match spec.upstream {
        Upstream::OpenAiResponses => keyed("responses", None),
        Upstream::OpenAiChat => keyed("responses", Some("openai_chat")),
        Upstream::Anthropic => keyed("responses", Some("anthropic")),
        Upstream::XaiOAuth => (
            json!({
                "auth": { "OPENAI_API_KEY": "cc-switch-tui-managed" },
                "config": codex_toml(XAI_ORIGIN, &spec.model, "responses"),
            }),
            meta(None, subscription_type(spec.upstream)),
            None,
        ),
        other => panic!("Codex has no {other:?} route"),
    }
}

fn grok_toml(base_url: &str, key: &str, model: &str, backend: &str) -> String {
    format!(
        "[models]\ndefault = \"matrix\"\n[model.\"matrix\"]\nmodel = \"{model}\"\nname = \"Matrix\"\nbase_url = \"{base_url}\"\napi_key = \"{key}\"\napi_backend = \"{backend}\"\ncontext_window = 200000\n"
    )
}

fn grok(spec: &Spec) -> Stored {
    let keyed = |backend: &str| -> Stored {
        (
            json!({ "config": grok_toml(&spec.base_url, &spec.api_key, &spec.model, backend) }),
            None,
            None,
        )
    };
    match spec.upstream {
        Upstream::OpenAiResponses => keyed("responses"),
        Upstream::OpenAiChat => keyed("chat_completions"),
        Upstream::Anthropic => keyed("messages"),
        Upstream::CodexOAuth => (
            json!({ "config": grok_toml(CODEX_OAUTH_ORIGIN, "cc-switch-tui-managed", &spec.model, "responses") }),
            meta(None, subscription_type(spec.upstream)),
            None,
        ),
        Upstream::XaiOAuth => (json!({}), None, Some("official".into())),
        other => panic!("Grok Build has no {other:?} route"),
    }
}

fn gemini(spec: &Spec) -> Stored {
    match spec.upstream {
        Upstream::Gemini => (
            json!({
                "env": {
                    "GEMINI_API_KEY": spec.api_key,
                    "GOOGLE_GEMINI_BASE_URL": spec.base_url,
                    "GEMINI_MODEL": spec.model,
                }
            }),
            None,
            None,
        ),
        other => panic!("Gemini CLI has no {other:?} route"),
    }
}

fn agy(spec: &Spec) -> Stored {
    let gateway = |base: &str, key: &str, wire: &str| {
        json!({
            "env": { "GEMINI_API_KEY": key, "GOOGLE_GEMINI_BASE_URL": base },
            "gateway": { "wireProtocol": wire, "models": [spec.model], "defaultModel": spec.model },
        })
    };
    match spec.upstream {
        Upstream::OpenAiChat => (gateway(&spec.base_url, &spec.api_key, "openai"), None, None),
        Upstream::Anthropic => (
            gateway(&spec.base_url, &spec.api_key, "anthropic"),
            None,
            None,
        ),
        Upstream::Gemini => (gateway(&spec.base_url, &spec.api_key, "genai"), None, None),
        Upstream::CodexOAuth => (
            gateway(CODEX_OAUTH_ORIGIN, "cc-switch-tui-managed", "openai"),
            meta(None, subscription_type(spec.upstream)),
            None,
        ),
        Upstream::XaiOAuth => (
            gateway(XAI_ORIGIN, "cc-switch-tui-managed", "openai"),
            meta(None, subscription_type(spec.upstream)),
            None,
        ),
        other => panic!("Antigravity has no {other:?} route"),
    }
}
