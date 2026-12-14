//! Where each app keeps a provider's shared fields in its settings.
//!
//! `extract` reads the API key, base URL and wire format from the paths an
//! app's settings use, and `inject` writes a key and URL back to the same
//! paths, so `inject(x, extract(x))` leaves `x` unchanged. `template` builds
//! settings for a provider the app has never stored.

use serde_json::{json, Map, Value};

use crate::{app_config::AppType, domain::WireFormat, provider::Provider as AppProvider};

/// The fields one app's settings hold that belong to the shared provider.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Shared {
    pub key: Option<String>,
    pub base_url: Option<String>,
    pub format: Option<WireFormat>,
    pub model: Option<String>,
}

fn text(value: Option<&Value>) -> Option<String> {
    value
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_string)
}

fn object(value: &mut Value) -> &mut Map<String, Value> {
    if !value.is_object() {
        *value = Value::Object(Map::new());
    }
    value.as_object_mut().expect("object")
}

/// Write `value` at `field` of `target`, or remove the field for `None`, but
/// only where the settings already hold the field or a value is given, so an
/// absent field stays absent.
fn put(target: &mut Value, field: &str, value: Option<&str>) {
    let map = object(target);
    match value {
        Some(value) => {
            map.insert(field.to_string(), Value::String(value.to_string()));
        }
        None => {
            if map
                .get(field)
                .is_some_and(|current| current.as_str().is_some())
            {
                map.insert(field.to_string(), Value::String(String::new()));
            }
        }
    }
}

/// The format an app's settings send in, from the field each app uses.
fn format_of_api(api: &str) -> Option<WireFormat> {
    match api {
        "anthropic-messages" | "anthropic_messages" | "messages" => Some(WireFormat::Anthropic),
        "openai-completions" | "chat_completions" => Some(WireFormat::OpenAiChat),
        "openai-responses" | "codex_responses" | "responses" => Some(WireFormat::OpenAiResponses),
        "google-generative-ai" | "genai" => Some(WireFormat::Gemini),
        other => WireFormat::parse(other),
    }
}

fn opencode_format(npm: &str) -> WireFormat {
    match npm {
        "@ai-sdk/anthropic" => WireFormat::Anthropic,
        "@ai-sdk/openai" => WireFormat::OpenAiResponses,
        "@ai-sdk/google" => WireFormat::Gemini,
        _ => WireFormat::OpenAiChat,
    }
}

fn claude_key_field(provider: &AppProvider) -> &'static str {
    if provider.claude_uses_api_key_field() {
        "ANTHROPIC_API_KEY"
    } else {
        "ANTHROPIC_AUTH_TOKEN"
    }
}

/// Codex: the active `[model_providers.<id>]` section, or the root for flat
/// configs.
fn codex_set_base_url(config: &str, base_url: Option<&str>) -> String {
    let Ok(mut doc) = config.parse::<toml_edit::DocumentMut>() else {
        return config.to_string();
    };
    let active = doc
        .get("model_provider")
        .and_then(|value| value.as_str())
        .map(str::to_string);
    let section = match active {
        Some(id) => doc
            .get_mut("model_providers")
            .and_then(|providers| providers.get_mut(&id))
            .and_then(|section| section.as_table_like_mut()),
        None => Some(doc.as_table_mut() as &mut dyn toml_edit::TableLike),
    };
    let Some(section) = section else {
        return config.to_string();
    };
    match base_url {
        Some(url) => {
            section.insert("base_url", toml_edit::value(url));
        }
        None => {
            section.remove("base_url");
        }
    }
    doc.to_string()
}

fn grok_set(config: &str, key: Option<&str>, base_url: Option<&str>) -> String {
    let Ok(mut doc) = config.parse::<toml_edit::DocumentMut>() else {
        return config.to_string();
    };
    let Some(profile) = doc
        .get("models")
        .and_then(|models| models.get("default"))
        .and_then(|value| value.as_str())
        .map(str::to_string)
    else {
        return config.to_string();
    };
    let Some(section) = doc
        .get_mut("model")
        .and_then(|models| models.get_mut(&profile))
        .and_then(|section| section.as_table_like_mut())
    else {
        return config.to_string();
    };
    if let Some(url) = base_url {
        section.insert("base_url", toml_edit::value(url));
    }
    // A profile that reads its key from `env_key` keeps doing so.
    match key {
        Some(key) if section.get("env_key").is_none() || section.get("api_key").is_some() => {
            section.insert("api_key", toml_edit::value(key));
        }
        None => {
            section.remove("api_key");
        }
        _ => {}
    }
    doc.to_string()
}

/// A model id without Claude Code's context suffix (`deepseek-flash[1M]`).
pub(crate) fn plain_model_id(model: &str) -> &str {
    let model = model.trim();
    match model.rfind('[') {
        Some(start) if model.ends_with(']') && start > 0 => model[..start].trim_end(),
        _ => model,
    }
}

pub fn extract(app: &AppType, provider: &AppProvider) -> Shared {
    let settings = &provider.settings_config;
    match app {
        AppType::Claude => {
            let env = settings.get("env");
            let field = claude_key_field(provider);
            Shared {
                key: text(env.and_then(|env| env.get(field))),
                base_url: text(env.and_then(|env| env.get("ANTHROPIC_BASE_URL"))),
                format: WireFormat::parse(crate::proxy::providers::get_claude_api_format(provider)),
                // `[1M]` asks Claude Code for a 1M window; it is not part of
                // the model's id, which other apps send as is.
                model: text(env.and_then(|env| env.get("ANTHROPIC_MODEL")))
                    .map(|model| plain_model_id(&model).to_string()),
            }
        }
        AppType::Codex => {
            let config = settings.get("config").and_then(Value::as_str).unwrap_or("");
            Shared {
                key: settings
                    .get("auth")
                    .and_then(crate::codex_config::extract_codex_auth_api_key),
                base_url: crate::codex_config::extract_codex_base_url(config),
                format: Some(
                    if crate::proxy::providers::codex_provider_uses_anthropic(provider) {
                        WireFormat::Anthropic
                    } else if crate::proxy::providers::codex_provider_uses_chat_completions(
                        provider,
                    ) {
                        WireFormat::OpenAiChat
                    } else {
                        WireFormat::OpenAiResponses
                    },
                ),
                model: config.parse::<toml::Value>().ok().and_then(|doc| {
                    doc.get("model")
                        .and_then(|m| m.as_str())
                        .map(str::to_string)
                }),
            }
        }
        AppType::Gemini => {
            let env = settings.get("env");
            Shared {
                key: text(env.and_then(|env| env.get("GEMINI_API_KEY"))),
                base_url: text(env.and_then(|env| env.get("GOOGLE_GEMINI_BASE_URL"))),
                format: Some(WireFormat::Gemini),
                model: text(env.and_then(|env| env.get("GEMINI_MODEL"))),
            }
        }
        AppType::Agy => {
            let env = settings.get("env");
            let gateway = settings.get("gateway");
            Shared {
                key: text(env.and_then(|env| env.get("GEMINI_API_KEY"))),
                base_url: text(env.and_then(|env| env.get("GOOGLE_GEMINI_BASE_URL"))),
                format: WireFormat::parse(crate::live::project::agy::row_upstream_protocol(
                    settings,
                )),
                model: text(gateway.and_then(|gateway| gateway.get("defaultModel"))),
            }
        }
        AppType::GrokBuild => {
            let config = settings.get("config").and_then(Value::as_str).unwrap_or("");
            let model = crate::grok_config::extract_model_config(config);
            Shared {
                key: model.as_ref().and_then(|model| model.api_key.clone()),
                base_url: model
                    .as_ref()
                    .map(|model| model.base_url.clone())
                    .filter(|url| !url.is_empty()),
                format: model
                    .as_ref()
                    .and_then(|model| format_of_api(&model.api_backend))
                    .or(Some(WireFormat::OpenAiResponses)),
                model: model.map(|model| model.model),
            }
        }
        AppType::OpenCode => {
            let options = settings.get("options");
            Shared {
                key: text(options.and_then(|options| options.get("apiKey"))),
                base_url: text(options.and_then(|options| options.get("baseURL"))),
                format: Some(opencode_format(
                    settings.get("npm").and_then(Value::as_str).unwrap_or(""),
                )),
                model: settings
                    .get("models")
                    .and_then(Value::as_object)
                    .and_then(|models| models.keys().next().cloned()),
            }
        }
        AppType::OpenClaw | AppType::Pi => Shared {
            key: text(settings.get("apiKey")),
            base_url: text(settings.get("baseUrl")),
            format: settings
                .get("api")
                .and_then(Value::as_str)
                .and_then(format_of_api),
            model: settings
                .get("models")
                .and_then(Value::as_array)
                .and_then(|models| models.first())
                .and_then(|model| text(model.get("id"))),
        },
        AppType::Hermes => Shared {
            key: text(settings.get("api_key").or_else(|| settings.get("apiKey"))),
            base_url: text(settings.get("base_url").or_else(|| settings.get("baseUrl"))),
            format: settings
                .get("api_mode")
                .or_else(|| settings.get("apiMode"))
                .and_then(Value::as_str)
                .and_then(format_of_api)
                .or(Some(WireFormat::OpenAiChat)),
            model: text(settings.get("model")),
        },
    }
}

/// Write the shared key and URL into an app's settings.
pub fn inject(
    app: &AppType,
    provider: &mut AppProvider,
    key: Option<&str>,
    base_url: Option<&str>,
) {
    let key_field = claude_key_field(provider);
    let settings = &mut provider.settings_config;
    match app {
        AppType::Claude => {
            let env = object(settings)
                .entry("env")
                .or_insert_with(|| Value::Object(Map::new()));
            put(env, key_field, key);
            put(env, "ANTHROPIC_BASE_URL", base_url);
        }
        AppType::Codex => {
            if let Some(key) = key {
                let auth = object(settings)
                    .entry("auth")
                    .or_insert_with(|| Value::Object(Map::new()));
                put(auth, "OPENAI_API_KEY", Some(key));
            } else if let Some(auth) = settings.get_mut("auth").filter(|auth| auth.is_object()) {
                put(auth, "OPENAI_API_KEY", None);
            }
            if let Some(config) = settings.get("config").and_then(Value::as_str) {
                let updated = codex_set_base_url(config, base_url);
                settings["config"] = Value::String(updated);
            }
        }
        AppType::Gemini | AppType::Agy => {
            let env = object(settings)
                .entry("env")
                .or_insert_with(|| Value::Object(Map::new()));
            put(env, "GEMINI_API_KEY", key);
            put(env, "GOOGLE_GEMINI_BASE_URL", base_url);
        }
        AppType::GrokBuild => {
            if let Some(config) = settings.get("config").and_then(Value::as_str) {
                let updated = grok_set(config, key, base_url);
                settings["config"] = Value::String(updated);
            }
        }
        AppType::OpenCode => {
            let options = object(settings)
                .entry("options")
                .or_insert_with(|| Value::Object(Map::new()));
            put(options, "apiKey", key);
            put(options, "baseURL", base_url);
        }
        AppType::OpenClaw | AppType::Pi => {
            put(settings, "apiKey", key);
            put(settings, "baseUrl", base_url);
        }
        AppType::Hermes => {
            let (key_field, url_field) = if settings.get("apiKey").is_some() {
                ("apiKey", "baseUrl")
            } else {
                ("api_key", "base_url")
            };
            put(settings, key_field, key);
            put(settings, url_field, base_url);
        }
    }
}

fn openclaw_api(format: WireFormat) -> &'static str {
    match format {
        WireFormat::Anthropic => "anthropic-messages",
        WireFormat::OpenAiChat => "openai-completions",
        WireFormat::OpenAiResponses => "openai-responses",
        WireFormat::Gemini => "google-generative-ai",
    }
}

/// Settings for a provider the app has never stored, reaching it at
/// `format` (the endpoint `resolve` chose, or the format the proxy speaks to
/// it for a routed provider).
pub fn template(
    app: &AppType,
    name: &str,
    format: WireFormat,
    key: Option<&str>,
    base_url: Option<&str>,
    model: Option<&str>,
) -> (Value, Option<String>) {
    let key = key.unwrap_or("");
    let url = base_url.unwrap_or("");
    let model = model.unwrap_or("");
    // The second value is the `meta.apiFormat` the app needs, if any.
    match app {
        AppType::Claude => {
            let mut env = json!({"ANTHROPIC_BASE_URL": url, "ANTHROPIC_AUTH_TOKEN": key});
            if !model.is_empty() {
                env["ANTHROPIC_MODEL"] = json!(model);
            }
            let api_format = match format {
                WireFormat::Anthropic => None,
                WireFormat::Gemini => Some("gemini_native".to_string()),
                other => Some(other.as_str().to_string()),
            };
            (json!({ "env": env }), api_format)
        }
        AppType::Codex => {
            let provider_id = "custom";
            let wire_api = if format == WireFormat::OpenAiChat {
                "chat"
            } else {
                "responses"
            };
            let quote = |value: &str| toml_edit::Value::from(value).to_string();
            let mut lines = vec![format!("model_provider = {}", quote(provider_id))];
            if !model.is_empty() {
                lines.push(format!("model = {}", quote(model)));
            }
            lines.extend([
                String::new(),
                format!("[model_providers.{provider_id}]"),
                format!("name = {}", quote(name)),
                format!("base_url = {}", quote(url)),
                format!("wire_api = {}", quote(wire_api)),
                "requires_openai_auth = true".to_string(),
                String::new(),
            ]);
            let api_format = match format {
                WireFormat::Anthropic => Some("anthropic".to_string()),
                WireFormat::OpenAiChat => Some("openai_chat".to_string()),
                _ => None,
            };
            (
                json!({"auth": {"OPENAI_API_KEY": key}, "config": lines.join("\n")}),
                api_format,
            )
        }
        AppType::Gemini => {
            let mut env = json!({"GEMINI_API_KEY": key, "GOOGLE_GEMINI_BASE_URL": url});
            if !model.is_empty() {
                env["GEMINI_MODEL"] = json!(model);
            }
            (json!({ "env": env }), None)
        }
        AppType::Agy => {
            let protocol = match format {
                WireFormat::Anthropic => "anthropic",
                WireFormat::Gemini => "genai",
                _ => "openai",
            };
            let models = if model.is_empty() {
                json!([])
            } else {
                json!([model])
            };
            (
                json!({
                    "env": {"GEMINI_API_KEY": key, "GOOGLE_GEMINI_BASE_URL": url},
                    "gateway": {"wireProtocol": protocol, "models": models, "defaultModel": model}
                }),
                None,
            )
        }
        AppType::GrokBuild => {
            let backend = match format {
                WireFormat::Anthropic => "messages",
                WireFormat::OpenAiChat => "chat_completions",
                _ => "responses",
            };
            (
                crate::grok_config::build_provider_settings_config(name, url, key, model, backend),
                None,
            )
        }
        AppType::OpenCode => {
            let npm = match format {
                WireFormat::Anthropic => "@ai-sdk/anthropic",
                WireFormat::OpenAiResponses => "@ai-sdk/openai",
                WireFormat::Gemini => "@ai-sdk/google",
                WireFormat::OpenAiChat => "@ai-sdk/openai-compatible",
            };
            let mut models = Map::new();
            if !model.is_empty() {
                models.insert(model.to_string(), json!({ "name": model }));
            }
            (
                json!({
                    "npm": npm,
                    "name": name,
                    "options": {"baseURL": url, "apiKey": key},
                    "models": models
                }),
                None,
            )
        }
        AppType::OpenClaw | AppType::Pi => {
            let models = if model.is_empty() {
                json!([])
            } else {
                json!([{ "id": model, "name": model }])
            };
            (
                json!({
                    "baseUrl": url,
                    "apiKey": key,
                    "api": openclaw_api(format),
                    "models": models
                }),
                None,
            )
        }
        AppType::Hermes => {
            let mode = match format {
                WireFormat::Anthropic => "anthropic_messages",
                WireFormat::OpenAiResponses => "codex_responses",
                _ => "chat_completions",
            };
            let mut settings = json!({
                "name": name,
                "base_url": url,
                "api_key": key,
                "api_mode": mode
            });
            if !model.is_empty() {
                settings["model"] = json!(model);
            }
            (settings, None)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn provider(settings: Value) -> AppProvider {
        AppProvider::with_id("p".into(), "P".into(), settings, None)
    }

    const APPS: [AppType; 9] = [
        AppType::Claude,
        AppType::Codex,
        AppType::Gemini,
        AppType::Agy,
        AppType::GrokBuild,
        AppType::OpenCode,
        AppType::OpenClaw,
        AppType::Pi,
        AppType::Hermes,
    ];

    #[test]
    fn template_holds_what_extract_reads() {
        for app in APPS {
            for format in WireFormat::ALL {
                let (settings, api_format) = template(
                    &app,
                    "Vendor",
                    format,
                    Some("sk-1"),
                    Some("https://api.vendor.test/v1"),
                    Some("model-1"),
                );
                let mut stored = provider(settings);
                if let Some(api_format) = api_format {
                    stored.meta = Some(crate::provider::ProviderMeta {
                        api_format: Some(api_format),
                        ..Default::default()
                    });
                }
                let shared = extract(&app, &stored);
                assert_eq!(shared.key.as_deref(), Some("sk-1"), "{app:?} {format:?}");
                assert_eq!(
                    shared.base_url.as_deref(),
                    Some("https://api.vendor.test/v1"),
                    "{app:?} {format:?}"
                );
                assert_eq!(
                    shared.model.as_deref(),
                    Some("model-1"),
                    "{app:?} {format:?}"
                );
                if !matches!(app, AppType::Gemini) {
                    // Gemini CLI only speaks Gemini; Hermes and Agy fold
                    // formats they cannot speak into one they can.
                    let expected = match (&app, format) {
                        (AppType::Hermes, WireFormat::Gemini) => WireFormat::OpenAiChat,
                        (AppType::Agy, WireFormat::OpenAiResponses) => WireFormat::OpenAiChat,
                        (AppType::GrokBuild, WireFormat::Gemini) => WireFormat::OpenAiResponses,
                        (AppType::Codex, WireFormat::Gemini) => WireFormat::OpenAiResponses,
                        _ => format,
                    };
                    assert_eq!(shared.format, Some(expected), "{app:?} {format:?}");
                }
            }
        }
    }

    #[test]
    fn inject_of_extract_changes_nothing_and_inject_updates_every_app() {
        for app in APPS {
            let (settings, _) = template(
                &app,
                "Vendor",
                WireFormat::OpenAiChat,
                Some("sk-1"),
                Some("https://a.test"),
                Some("m"),
            );
            let original = provider(settings);
            let shared = extract(&app, &original);
            let mut same = original.clone();
            inject(
                &app,
                &mut same,
                shared.key.as_deref(),
                shared.base_url.as_deref(),
            );
            assert_eq!(same.settings_config, original.settings_config, "{app:?}");

            let mut moved = original.clone();
            inject(&app, &mut moved, Some("sk-2"), Some("https://b.test"));
            let shared = extract(&app, &moved);
            assert_eq!(shared.key.as_deref(), Some("sk-2"), "{app:?}");
            assert_eq!(
                shared.base_url.as_deref(),
                Some("https://b.test"),
                "{app:?}"
            );
            assert_eq!(shared.model.as_deref(), Some("m"), "{app:?}");
        }
    }

    #[test]
    fn claude_api_key_field_is_respected() {
        let mut stored = provider(json!({"env": {"ANTHROPIC_API_KEY": "sk-1"}}));
        stored.meta = Some(crate::provider::ProviderMeta {
            api_key_field: Some("ANTHROPIC_API_KEY".into()),
            ..Default::default()
        });
        assert_eq!(
            extract(&AppType::Claude, &stored).key.as_deref(),
            Some("sk-1")
        );
        inject(&AppType::Claude, &mut stored, Some("sk-2"), None);
        assert_eq!(stored.settings_config["env"]["ANTHROPIC_API_KEY"], "sk-2");
        assert!(stored.settings_config["env"]
            .get("ANTHROPIC_AUTH_TOKEN")
            .is_none());
    }

    #[test]
    fn codex_base_url_lands_in_the_active_provider_section() {
        let config = "model_provider = \"a\"\nmodel = \"m\"\n\n[model_providers.a]\nbase_url = \"https://old\"\nwire_api = \"responses\"\n\n[model_providers.b]\nbase_url = \"https://other\"\n";
        let updated = codex_set_base_url(config, Some("https://new"));
        assert_eq!(
            crate::codex_config::extract_codex_base_url(&updated).as_deref(),
            Some("https://new")
        );
        assert!(updated.contains("https://other"));
    }
}
