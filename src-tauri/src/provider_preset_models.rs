use serde_json::{json, Map, Value};

pub(crate) const CLAUDE_OPUS_MODEL: &str = "claude-opus-5-5";
pub(crate) const CLAUDE_OPUS_NAME: &str = "Claude Opus 5.5";
pub(crate) const CLAUDE_SONNET_MODEL: &str = "claude-sonnet-5-5";
pub(crate) const CLAUDE_SONNET_NAME: &str = "Claude Sonnet 5.5";
pub(crate) const CLAUDE_HAIKU_MODEL: &str = "claude-haiku-5-5";
pub(crate) const CLAUDE_HAIKU_NAME: &str = "Claude Haiku 5.5";

pub(crate) const CODEX_DEFAULT_MODEL: &str = "gpt-6.2-sol";
pub(crate) const CODEX_DEFAULT_MODEL_NAME: &str = "GPT-6.2 Sol";
pub(crate) const CODEX_OAUTH_FAST_MODEL: &str = "gpt-6-luna";
// Claude Code applies one auto-compact window to every role model, and the
// Haiku slot is gpt-6-luna (272K). Keep the shared window at that maximum.
pub(crate) const CODEX_OAUTH_CONTEXT_TOKENS: &str = "272000";

pub(crate) const GEMINI_DEFAULT_MODEL: &str = "gemini-3.8-flash";

/// Placeholder credential stored in cross-app subscription cards. The proxy
/// takeover replaces it with its own token, so a card must never be treated as
/// a usable client configuration or restore point.
pub(crate) const CROSS_SUBSCRIPTION_API_KEY: &str = "cc-switch-tui-managed";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ThirdPartyModelFamily {
    Claude,
    RunApiClaude,
    Gpt,
    GptAstra,
}

impl ThirdPartyModelFamily {
    pub(crate) const fn primary_model(self) -> &'static str {
        match self {
            Self::Claude => CLAUDE_OPUS_MODEL,
            Self::RunApiClaude => CLAUDE_SONNET_MODEL,
            Self::Gpt => CODEX_DEFAULT_MODEL,
            Self::GptAstra => "gpt-6.2-astra",
        }
    }

    pub(crate) const fn primary_model_name(self) -> &'static str {
        match self {
            Self::Claude => CLAUDE_OPUS_NAME,
            Self::RunApiClaude => CLAUDE_SONNET_NAME,
            Self::Gpt => CODEX_DEFAULT_MODEL_NAME,
            Self::GptAstra => "GPT-6.2 Astra",
        }
    }

    pub(crate) const fn primary_context_window(self) -> &'static str {
        match self {
            Self::Claude | Self::RunApiClaude => "1000000",
            Self::Gpt | Self::GptAstra => "1000000",
        }
    }
}

pub(crate) fn third_party_model_family(preset_id: &str) -> Option<ThirdPartyModelFamily> {
    match preset_id {
        "packycode" | "aicodemirror" | "cubence" | "openmodel" => {
            Some(ThirdPartyModelFamily::Claude)
        }
        "runapi" => Some(ThirdPartyModelFamily::RunApiClaude),
        "qiniu" => Some(ThirdPartyModelFamily::GptAstra),
        "fenno" => Some(ThirdPartyModelFamily::Gpt),
        _ => None,
    }
}

pub(crate) fn third_party_codex_model(preset_id: &str) -> &'static str {
    match third_party_model_family(preset_id) {
        Some(ThirdPartyModelFamily::GptAstra) => ThirdPartyModelFamily::GptAstra.primary_model(),
        _ => CODEX_DEFAULT_MODEL,
    }
}

pub(crate) fn codex_oauth_claude_env() -> Value {
    json!({
        "ANTHROPIC_BASE_URL": "https://chatgpt.com/backend-api/codex",
        "ANTHROPIC_MODEL": CODEX_DEFAULT_MODEL,
        "ANTHROPIC_DEFAULT_HAIKU_MODEL": CODEX_OAUTH_FAST_MODEL,
        "ANTHROPIC_DEFAULT_SONNET_MODEL": CODEX_DEFAULT_MODEL,
        "ANTHROPIC_DEFAULT_OPUS_MODEL": CODEX_DEFAULT_MODEL,
        "ANTHROPIC_DEFAULT_FABLE_MODEL": "gpt-6.2-astra",
        "CLAUDE_CODE_MAX_CONTEXT_TOKENS": CODEX_OAUTH_CONTEXT_TOKENS,
        "CLAUDE_CODE_AUTO_COMPACT_WINDOW": CODEX_OAUTH_CONTEXT_TOKENS,
    })
}

pub(crate) fn third_party_opencode_settings(
    provider_name: &str,
    base_url: &str,
    family: ThirdPartyModelFamily,
) -> Value {
    let mut models = Map::new();
    match family {
        ThirdPartyModelFamily::Claude => {
            insert_named_model(&mut models, CLAUDE_SONNET_MODEL, CLAUDE_SONNET_NAME);
            insert_named_model(&mut models, CLAUDE_OPUS_MODEL, CLAUDE_OPUS_NAME);
        }
        ThirdPartyModelFamily::RunApiClaude => {
            insert_named_model(&mut models, CLAUDE_SONNET_MODEL, CLAUDE_SONNET_NAME);
            insert_named_model(&mut models, CLAUDE_OPUS_MODEL, CLAUDE_OPUS_NAME);
            insert_named_model(&mut models, CLAUDE_HAIKU_MODEL, CLAUDE_HAIKU_NAME);
        }
        ThirdPartyModelFamily::Gpt | ThirdPartyModelFamily::GptAstra => {
            insert_named_model(
                &mut models,
                family.primary_model(),
                family.primary_model_name(),
            );
        }
    }

    if matches!(
        family,
        ThirdPartyModelFamily::Gpt | ThirdPartyModelFamily::GptAstra
    ) {
        models[family.primary_model()]["limit"] = json!({"context":1_000_000,"output":128_000});
    }

    json!({
        "npm": match family {
            ThirdPartyModelFamily::Claude | ThirdPartyModelFamily::RunApiClaude => {
                "@ai-sdk/anthropic"
            }
            ThirdPartyModelFamily::Gpt | ThirdPartyModelFamily::GptAstra => "@ai-sdk/openai-compatible",
        },
        "name": provider_name,
        "options": {
            "baseURL": base_url,
            "setCacheKey": true,
        },
        "models": models,
    })
}

pub(crate) fn third_party_hermes_models(family: ThirdPartyModelFamily) -> Vec<Value> {
    match family {
        ThirdPartyModelFamily::Claude => vec![
            named_model(CLAUDE_OPUS_MODEL, CLAUDE_OPUS_NAME),
            named_model(CLAUDE_SONNET_MODEL, CLAUDE_SONNET_NAME),
            named_model(CLAUDE_HAIKU_MODEL, CLAUDE_HAIKU_NAME),
        ],
        // Hermes derives model.default from the first entry. Upstream keeps a
        // separate suggested default for RunAPI, so put Sonnet first here to
        // preserve the same effective switch behavior.
        ThirdPartyModelFamily::RunApiClaude => vec![
            named_model(CLAUDE_SONNET_MODEL, CLAUDE_SONNET_NAME),
            named_model(CLAUDE_OPUS_MODEL, CLAUDE_OPUS_NAME),
            named_model(CLAUDE_HAIKU_MODEL, CLAUDE_HAIKU_NAME),
        ],
        ThirdPartyModelFamily::Gpt | ThirdPartyModelFamily::GptAstra => {
            let mut model = named_model(family.primary_model(), family.primary_model_name());
            model["context_length"] = json!(1_000_000);
            vec![model]
        }
    }
}

pub(crate) fn third_party_openclaw_models(family: ThirdPartyModelFamily) -> Vec<Value> {
    match family {
        ThirdPartyModelFamily::Claude => vec![
            json!({
                "id": CLAUDE_OPUS_MODEL,
                "name": CLAUDE_OPUS_NAME,
                "reasoning": true,
                "input": ["text", "image"],
                "contextWindow": 1000000,
                "maxTokens": 128000,
                "cost": { "input": 4, "output": 20, "cacheRead": 0.2, "cacheWrite": 5 },
            }),
            json!({
                "id": CLAUDE_SONNET_MODEL,
                "name": CLAUDE_SONNET_NAME,
                "reasoning": true,
                "input": ["text", "image"],
                "contextWindow": 1000000,
                "maxTokens": 128000,
                "cost": { "input": 2, "output": 10, "cacheRead": 0.1, "cacheWrite": 2.5 },
            }),
        ],
        // OpenClaw also derives the no-argument default from the first entry.
        // Upstream's RunAPI preset explicitly suggests Sonnet as primary.
        ThirdPartyModelFamily::RunApiClaude => vec![
            json!({
                "id": CLAUDE_SONNET_MODEL,
                "name": CLAUDE_SONNET_NAME,
                "reasoning": true,
                "input": ["text", "image"],
                "contextWindow": 1000000,
                "maxTokens": 128000,
                "cost": { "input": 2, "output": 10, "cacheRead": 0.1, "cacheWrite": 2.5 },
            }),
            json!({
                "id": CLAUDE_OPUS_MODEL,
                "name": CLAUDE_OPUS_NAME,
                "reasoning": true,
                "input": ["text", "image"],
                "contextWindow": 1000000,
                "maxTokens": 128000,
                "cost": { "input": 4, "output": 20, "cacheRead": 0.2, "cacheWrite": 5 },
            }),
            json!({
                "id": CLAUDE_HAIKU_MODEL,
                "name": CLAUDE_HAIKU_NAME,
                "reasoning": true,
                "input": ["text", "image"],
                "contextWindow": 1000000,
                "maxTokens": 128000,
                "cost": { "input": 0.1, "output": 0.5, "cacheRead": 0.01, "cacheWrite": 0.125 },
            }),
        ],
        ThirdPartyModelFamily::Gpt | ThirdPartyModelFamily::GptAstra => vec![json!({
            "id": family.primary_model(),
            "name": family.primary_model_name(),
            "contextWindow": 1000000,
        })],
    }
}

fn insert_named_model(models: &mut Map<String, Value>, id: &str, name: &str) {
    models.insert(id.to_string(), json!({ "name": name }));
}

fn named_model(id: &str, name: &str) -> Value {
    json!({
        "id": id,
        "name": name,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn upstream_default_model_ids_are_pinned() {
        assert_eq!(CLAUDE_OPUS_MODEL, "claude-opus-5-5");
        assert_eq!(CLAUDE_SONNET_MODEL, "claude-sonnet-5-5");
        assert_eq!(CLAUDE_HAIKU_MODEL, "claude-haiku-5-5");
        assert_eq!(CODEX_DEFAULT_MODEL, "gpt-6.2-sol");
        assert_eq!(CODEX_OAUTH_FAST_MODEL, "gpt-6-luna");
        assert_eq!(GEMINI_DEFAULT_MODEL, "gemini-3.8-flash");
    }

    #[test]
    fn claude_codex_template_uses_the_smallest_role_window() {
        // Claude Code has one auto-compact window for all role models, so the
        // Haiku slot's 272K maximum must not be advertised as 1M.
        let env = codex_oauth_claude_env();
        assert_eq!(env["ANTHROPIC_DEFAULT_HAIKU_MODEL"], "gpt-6-luna");
        assert_eq!(env["CLAUDE_CODE_MAX_CONTEXT_TOKENS"], "272000");
        assert_eq!(env["CLAUDE_CODE_AUTO_COMPACT_WINDOW"], "272000");
    }

    #[test]
    fn runapi_additive_apps_keep_sonnet_as_effective_default() {
        assert_eq!(
            third_party_hermes_models(ThirdPartyModelFamily::RunApiClaude)[0]["id"],
            CLAUDE_SONNET_MODEL
        );
        assert_eq!(
            third_party_openclaw_models(ThirdPartyModelFamily::RunApiClaude)[0]["id"],
            CLAUDE_SONNET_MODEL
        );
    }

    #[test]
    fn third_party_model_families_cover_every_additive_preset() {
        assert_eq!(
            third_party_model_family("packycode"),
            Some(ThirdPartyModelFamily::Claude)
        );
        assert_eq!(
            third_party_model_family("aicodemirror"),
            Some(ThirdPartyModelFamily::Claude)
        );
        assert_eq!(
            third_party_model_family("cubence"),
            Some(ThirdPartyModelFamily::Claude)
        );
        assert_eq!(
            third_party_model_family("openmodel"),
            Some(ThirdPartyModelFamily::Claude)
        );
        assert_eq!(
            third_party_model_family("runapi"),
            Some(ThirdPartyModelFamily::RunApiClaude)
        );
        assert_eq!(
            third_party_model_family("qiniu"),
            Some(ThirdPartyModelFamily::GptAstra)
        );
        assert_eq!(
            third_party_model_family("fenno"),
            Some(ThirdPartyModelFamily::Gpt)
        );
    }

    #[test]
    fn codex_catalog_expands_into_peer_profiles_without_effort_labels() {
        let home = tempfile::tempdir().unwrap();
        let _env = crate::test_support::TestEnvGuard::isolated(home.path());
        let codex = home.path().join(".codex");
        std::fs::create_dir_all(&codex).unwrap();
        std::fs::write(
            codex.join("models_cache.json"),
            r#"{"models":[
                {"slug":"gpt-5.6-luna","display_name":"GPT-5.6 Luna","context_window":272000,"visibility":"list"},
                {"slug":"gpt-5.6-sol","display_name":" GPT-5.6 Sol ","context_window":272000,"visibility":"list"},
                {"id":"bare-id","visibility":"list"},
                {"slug":"codex-auto-review","display_name":"Review","visibility":"hide"},
                {"slug":"hidden-model","visibility":"hide"},
                {"slug":"api-disabled","display_name":"API Disabled","visibility":"list","supported_in_api":false}
            ]}"#,
        )
        .unwrap();

        let catalog = codex_account_catalog();
        assert_eq!(
            catalog
                .iter()
                .map(|model| model.id.as_str())
                .collect::<Vec<_>>(),
            ["gpt-5.6-luna", "gpt-5.6-sol", "bare-id"]
        );
        assert_eq!(catalog[2].display_name, "bare-id");
        assert_eq!(catalog[2].context_window, 272_000);
        assert_eq!(codex_catalog_default_id(&catalog), Some("gpt-5.6-sol"));

        let stored = r#"
[models]
default = "gpt-5.6-sol"

[model."gpt-5.6-sol"]
model = "gpt-5.6-sol"
base_url = "http://127.0.0.1:15824/grokbuild/v1"
name = "Codex"
api_key = "cc-switch-tui-managed"
api_backend = "responses"
context_window = 900000
"#;
        let expanded = expand_grok_codex_config(stored).expect("expand grok catalog");
        let doc: toml::Value = expanded.parse().expect("expanded toml");
        assert_eq!(doc["models"]["default"].as_str(), Some("gpt-5.6-sol"));
        let allowed = doc["models"]["allowed_models"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|value| value.as_str())
            .collect::<Vec<_>>();
        assert_eq!(allowed, ["gpt-5.6-luna", "gpt-5.6-sol", "bare-id"]);
        assert_eq!(
            doc["model"]["gpt-5.6-sol"]["name"].as_str(),
            Some("GPT-5.6 Sol")
        );
        assert_eq!(
            doc["model"]["gpt-5.6-sol"]["context_window"].as_integer(),
            Some(900_000)
        );
        assert_eq!(
            doc["model"]["gpt-5.6-luna"]["context_window"].as_integer(),
            Some(272_000)
        );
        assert_eq!(
            doc["model"]["gpt-5.6-luna"]["base_url"].as_str(),
            Some("http://127.0.0.1:15824/grokbuild/v1")
        );
        assert!(doc["model"].get("codex-auto-review").is_none());
        assert!(doc["model"].get("hidden-model").is_none());
        assert!(doc["model"].get("api-disabled").is_none());

        let settings = json!({
            "env": {
                "GEMINI_API_KEY": "cc-switch-tui-managed",
                "GOOGLE_GEMINI_BASE_URL": "https://chatgpt.com/backend-api/codex"
            },
            "gateway": {
                "wireProtocol": "openai",
                "models": ["gpt-6.2-sol"],
                "defaultModel": "gpt-6.2-sol",
                "modelOptions": {
                    "gpt-6.2-sol": {
                        "displayName": "Codex",
                        "effortVariants": ["low", "medium", "high"]
                    }
                }
            }
        });
        let agy = expand_agy_codex_settings(&settings).expect("expand agy catalog");
        assert_eq!(agy["env"]["GEMINI_API_KEY"], "cc-switch-tui-managed");
        assert_eq!(agy["gateway"]["defaultModel"], "gpt-5.6-sol");
        assert_eq!(
            agy["gateway"]["models"],
            json!(["gpt-5.6-luna", "gpt-5.6-sol", "bare-id"])
        );
        assert_eq!(
            agy["gateway"]["modelOptions"]["gpt-5.6-sol"]["displayName"],
            "GPT-5.6 Sol"
        );
        assert!(agy["gateway"]["modelOptions"]["gpt-5.6-sol"]
            .get("effortVariants")
            .is_none());
        assert!(agy["gateway"]["modelOptions"].get("Codex").is_none());
        let with_window = json!({
            "gateway": {
                "defaultModel": "gpt-6.2-sol",
                "modelOptions": {"gpt-6.2-sol": {"maxTokens": 900000}}
            }
        });
        let sized = expand_agy_codex_settings(&with_window).expect("agy window");
        assert_eq!(
            sized["gateway"]["modelOptions"]["gpt-5.6-sol"]["maxTokens"],
            900000
        );
        assert_eq!(
            sized["gateway"]["modelOptions"]["gpt-5.6-luna"]["maxTokens"],
            272000
        );

        let template = r#"
[models]
default = "gpt-6.2-sol"

[model."gpt-6.2-sol"]
model = "gpt-6.2-astra"
base_url = "https://chatgpt.com/backend-api/codex"
name = "Codex"
api_key = "cc-switch-tui-managed"
api_backend = "responses"
context_window = 900000
"#;
        let moved = expand_grok_codex_config(template).expect("template context moves");
        let moved: toml::Value = moved.parse().unwrap();
        assert_eq!(moved["models"]["default"].as_str(), Some("gpt-5.6-sol"));
        assert_eq!(
            moved["model"]["gpt-5.6-sol"]["context_window"].as_integer(),
            Some(900_000)
        );
        assert_eq!(
            moved["model"]["gpt-5.6-sol"]["model"].as_str(),
            Some("gpt-5.6-sol")
        );
        assert_eq!(
            moved["model"]["gpt-5.6-luna"]["context_window"].as_integer(),
            Some(272_000)
        );

        // An edited card that names another catalog peer makes that peer the
        // published default, and every peer keeps its own wire id.
        let edited = r#"
[models]
default = "gpt-5.6-sol"

[model."gpt-5.6-sol"]
model = "gpt-5.6-luna"
base_url = "https://chatgpt.com/backend-api/codex"
name = "Codex"
api_key = "cc-switch-tui-managed"
api_backend = "responses"
context_window = 900000
"#;
        let expanded = expand_grok_codex_config(edited).expect("edited card expands");
        let expanded: toml::Value = expanded.parse().unwrap();
        assert_eq!(expanded["models"]["default"].as_str(), Some("gpt-5.6-luna"));
        assert_eq!(
            expanded["model"]["gpt-5.6-luna"]["model"].as_str(),
            Some("gpt-5.6-luna")
        );
        assert_eq!(
            expanded["model"]["gpt-5.6-sol"]["model"].as_str(),
            Some("gpt-5.6-sol")
        );
        assert_eq!(
            expanded["model"]["gpt-5.6-luna"]["context_window"].as_integer(),
            Some(900_000)
        );
    }

    #[test]
    fn account_catalog_cache_is_used_without_a_codex_cli_cache() {
        let home = tempfile::tempdir().unwrap();
        let _env = crate::test_support::TestEnvGuard::isolated(home.path());
        assert!(codex_account_catalog_for(Some("acc-a")).is_empty());
        crate::services::codex_oauth_models::store_catalog(
            "acc-a",
            &[CodexCatalogModel {
                id: "gpt-6.2-sol".into(),
                display_name: "GPT-6.2 Sol".into(),
                context_window: 1_000_000,
            }],
        );

        let catalog = codex_account_catalog_for(Some("acc-a"));
        assert_eq!(catalog.len(), 1);
        assert_eq!(catalog[0].display_name, "GPT-6.2 Sol");
        // Another account's workspace must not reuse these peers.
        assert!(codex_account_catalog_for(Some("acc-b")).is_empty());

        let template = crate::provider_preset_models::cross_subscription_settings(
            &crate::app_config::AppType::GrokBuild,
            true,
        );
        let expanded =
            expand_grok_codex_config_for(template["config"].as_str().unwrap(), Some("acc-a"))
                .expect("expanded from the account cache");
        assert!(expanded.contains("[model.\"gpt-6.2-sol\"]"));
        assert!(expanded.contains("allowed_models"));
    }

    #[test]
    fn grok_peers_offer_context_windows_within_each_model_maximum() {
        let home = tempfile::tempdir().unwrap();
        let _env = crate::test_support::TestEnvGuard::isolated(home.path());
        crate::services::CodexOAuthService::reset_for_tests();
        let codex = home.path().join(".codex");
        std::fs::create_dir_all(&codex).unwrap();
        std::fs::write(
            codex.join("models_cache.json"),
            r#"{"models":[
                {"slug":"gpt-6.2-sol","display_name":"GPT-6.2 Sol","context_window":1000000,"visibility":"list"},
                {"slug":"gpt-6.1-terra","display_name":"GPT-6.1 Terra","context_window":500000,"visibility":"list"},
                {"slug":"gpt-5.6-luna","display_name":"GPT-5.6 Luna","context_window":272000,"visibility":"list"}
            ]}"#,
        )
        .unwrap();
        let stored = r#"
[models]
default = "gpt-6.2-sol"

[model."gpt-6.2-sol"]
model = "gpt-6.2-sol"
base_url = "http://127.0.0.1:15824/grokbuild/v1"
name = "Codex"
api_key = "cc-switch-tui-managed"
api_backend = "responses"
context_window = 900000
"#;
        let expanded = expand_grok_codex_config(stored).expect("expand grok catalog");
        let doc: toml::Value = expanded.parse().unwrap();
        let windows = |id: &str| {
            doc["model"][id]
                .get("context_windows")
                .and_then(toml::Value::as_array)
                .map(|list| {
                    list.iter()
                        .filter_map(toml::Value::as_integer)
                        .collect::<Vec<_>>()
                })
        };
        // The edited default keeps its own window; its menu still follows the
        // model's maximum, so no offered value exceeds what the account accepts.
        assert_eq!(
            doc["model"]["gpt-6.2-sol"]["context_window"].as_integer(),
            Some(900_000)
        );
        assert_eq!(
            windows("gpt-6.2-sol"),
            Some(vec![256_000, 500_000, 1_000_000])
        );
        assert_eq!(
            doc["model"]["gpt-6.1-terra"]["context_window"].as_integer(),
            Some(500_000)
        );
        assert_eq!(windows("gpt-6.1-terra"), Some(vec![256_000, 500_000]));
        assert_eq!(
            doc["model"]["gpt-5.6-luna"]["context_window"].as_integer(),
            Some(272_000)
        );
        assert_eq!(windows("gpt-5.6-luna"), None);

        assert_eq!(context_window_choices(272_000), None);
        // Between the bands the model keeps its single window.
        assert_eq!(context_window_choices(400_000), None);
        assert_eq!(
            context_window_choices(500_000),
            Some(vec![256_000, 500_000])
        );
        assert_eq!(
            context_window_choices(1_000_000),
            Some(vec![256_000, 500_000, 1_000_000])
        );
    }

    #[test]
    fn untouched_template_window_follows_the_account_maximum() {
        let home = tempfile::tempdir().unwrap();
        let _env = crate::test_support::TestEnvGuard::isolated(home.path());
        crate::services::CodexOAuthService::reset_for_tests();
        let codex = home.path().join(".codex");
        std::fs::create_dir_all(&codex).unwrap();
        std::fs::write(
            codex.join("models_cache.json"),
            r#"{"models":[
                {"slug":"gpt-6.2-sol","display_name":"GPT-6.2 Sol","context_window":500000,"visibility":"list"}
            ]}"#,
        )
        .unwrap();
        let template = cross_subscription_settings(&crate::app_config::AppType::GrokBuild, true);
        let text = template["config"].as_str().unwrap();
        assert!(text.contains("context_window = 1000000"), "{text}");
        let expanded = expand_grok_codex_config(text).expect("expand the template");
        let doc: toml::Value = expanded.parse().unwrap();
        assert_eq!(
            doc["model"]["gpt-6.2-sol"]["context_window"].as_integer(),
            Some(500_000)
        );
        assert_eq!(
            doc["model"]["gpt-6.2-sol"]["context_windows"]
                .as_array()
                .map(|list| {
                    list.iter()
                        .filter_map(toml::Value::as_integer)
                        .collect::<Vec<_>>()
                }),
            Some(vec![256_000, 500_000])
        );

        // Antigravity reaches the same maximum through its single maxTokens.
        let template = cross_subscription_settings(&crate::app_config::AppType::Agy, true);
        let agy = expand_agy_codex_settings(&template).expect("expand agy template");
        assert_eq!(
            agy["gateway"]["modelOptions"]["gpt-6.2-sol"]["maxTokens"],
            500_000
        );
    }

    #[test]
    fn missing_catalog_publishes_only_the_card_peer_and_hides_native_models() {
        let home = tempfile::tempdir().unwrap();
        let _env = crate::test_support::TestEnvGuard::isolated(home.path());
        crate::services::CodexOAuthService::reset_for_tests();
        let stored = r#"
[models]
default = "gpt-6.2-sol"

[model."gpt-6.2-sol"]
model = "gpt-6.2-sol"
base_url = "https://chatgpt.com/backend-api/codex"
name = "Codex"
api_key = "real-key-must-not-leak"
api_backend = "responses"
context_window = 500000
"#;
        let expanded = expand_grok_codex_config(stored).expect("card-only expansion");
        let doc: toml::Value = expanded.parse().unwrap();
        assert_eq!(doc["models"]["default"].as_str(), Some("gpt-6.2-sol"));
        assert_eq!(
            doc["models"]["allowed_models"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(toml::Value::as_str)
                .collect::<Vec<_>>(),
            ["gpt-6.2-sol"]
        );
        assert_eq!(doc["model"].as_table().unwrap().len(), 1);
        let table = &doc["model"]["gpt-6.2-sol"];
        assert_eq!(table["api_key"].as_str(), Some("cc-switch-tui-managed"));
        assert_eq!(table["context_window"].as_integer(), Some(500_000));
        // The card's own window bounds the menu when the catalog is missing.
        assert_eq!(
            table["context_windows"].as_array().map(|list| {
                list.iter()
                    .filter_map(toml::Value::as_integer)
                    .collect::<Vec<_>>()
            }),
            Some(vec![256_000, 500_000])
        );
    }

    #[test]
    fn catalog_default_prefers_the_newest_sol_generation() {
        let model = |id: &str| CodexCatalogModel {
            id: id.to_string(),
            display_name: id.to_string(),
            context_window: 272_000,
        };
        let catalog = vec![
            model("gpt-5.6-sol"),
            model("gpt-6-sol"),
            model("gpt-6.1-sol"),
            model("gpt-6.2-astra"),
        ];
        assert_eq!(codex_catalog_default_id(&catalog), Some("gpt-6.1-sol"));
        let catalog = vec![model("gpt-6.2-astra"), model("gpt-6.1-luna")];
        assert_eq!(codex_catalog_default_id(&catalog), Some("gpt-6.2-astra"));
    }

    #[test]
    fn subscription_templates_offer_context_windows() {
        let codex = cross_subscription_settings(&crate::app_config::AppType::GrokBuild, true);
        let text = codex["config"].as_str().unwrap();
        assert!(text.contains("context_window = 1000000"), "{text}");
        assert!(
            text.contains("context_windows = [256000, 500000, 1000000]"),
            "{text}"
        );

        let xai = cross_subscription_settings(&crate::app_config::AppType::GrokBuild, false);
        let text = xai["config"].as_str().unwrap();
        assert!(text.contains("context_window = 500000"), "{text}");
        assert!(
            text.contains("context_windows = [256000, 500000]"),
            "{text}"
        );

        // Agy keeps one maxTokens value; it has no client-side window picker.
        let agy = cross_subscription_settings(&crate::app_config::AppType::Agy, true);
        assert_eq!(
            agy["gateway"]["modelOptions"]["gpt-6.2-sol"]["maxTokens"],
            1_000_000
        );
    }

    fn write_managed_store(home: &std::path::Path, default: &str, accounts: &[(&str, i64)]) {
        let dir = home.join(".cc-switch-tui");
        std::fs::create_dir_all(&dir).unwrap();
        let accounts_json = accounts
            .iter()
            .map(|(id, timestamp)| {
                format!(
                    r#""{id}":{{"account_id":"{id}","refresh_token":"refresh","authenticated_at":{timestamp}}}"#
                )
            })
            .collect::<Vec<_>>()
            .join(",");
        std::fs::write(
            dir.join("codex_oauth_auth.json"),
            format!(
                r#"{{"version":2,"accounts":{{{accounts_json}}},"default_account_id":"{default}"}}"#
            ),
        )
        .unwrap();
    }

    #[test]
    fn unbound_catalog_follows_the_managed_default_account() {
        let home = tempfile::tempdir().unwrap();
        let _env = crate::test_support::TestEnvGuard::isolated(home.path());
        crate::services::CodexOAuthService::reset_for_tests();
        let codex = home.path().join(".codex");
        std::fs::create_dir_all(&codex).unwrap();
        std::fs::write(
            codex.join("models_cache.json"),
            r#"{"models":[{"slug":"gpt-5.6-sol","display_name":"GPT-5.6 Sol","context_window":272000,"visibility":"list"}]}"#,
        )
        .unwrap();
        write_managed_store(home.path(), "acc-b", &[("acc-a", 1), ("acc-b", 2)]);
        for (account, id) in [("acc-a", "gpt-6.1-terra"), ("acc-b", "gpt-6.2-astra")] {
            crate::services::codex_oauth_models::store_catalog(
                account,
                &[CodexCatalogModel {
                    id: id.into(),
                    display_name: id.into(),
                    context_window: 1_000_000,
                }],
            );
        }

        crate::services::CodexOAuthService::reset_for_tests();
        let catalog = codex_account_catalog_for(None);
        assert_eq!(catalog.len(), 1);
        assert_eq!(catalog[0].id, "gpt-6.2-astra");

        // A reload (new process or daemon worker) picks up a changed default;
        // catalog and authentication resolve it from the same manager.
        write_managed_store(home.path(), "acc-a", &[("acc-a", 1), ("acc-b", 2)]);
        crate::services::CodexOAuthService::reset_for_tests();
        assert_eq!(codex_account_catalog_for(None)[0].id, "gpt-6.1-terra");
        // A bound account never inherits a sibling's peers.
        assert!(codex_account_catalog_for(Some("acc-c")).is_empty());
    }

    #[test]
    fn unbound_catalog_uses_the_cli_cache_without_a_managed_account() {
        let home = tempfile::tempdir().unwrap();
        let _env = crate::test_support::TestEnvGuard::isolated(home.path());
        crate::services::CodexOAuthService::reset_for_tests();
        let codex = home.path().join(".codex");
        std::fs::create_dir_all(&codex).unwrap();
        std::fs::write(
            codex.join("models_cache.json"),
            r#"{"models":[{"slug":"gpt-5.6-sol","display_name":"GPT-5.6 Sol","context_window":272000,"visibility":"list"}]}"#,
        )
        .unwrap();

        assert_eq!(codex_account_catalog_for(None)[0].id, "gpt-5.6-sol");
        // With a managed account but no fetched catalog, the machine-wide CLI
        // cache must not stand in for it.
        write_managed_store(home.path(), "acc-a", &[("acc-a", 1)]);
        crate::services::CodexOAuthService::reset_for_tests();
        assert!(codex_account_catalog_for(None).is_empty());
    }
}

/// One visible model from the signed-in Codex CLI catalog (`models_cache.json`).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct CodexCatalogModel {
    pub id: String,
    pub display_name: String,
    pub context_window: i64,
}

/// Models the local Codex CLI last published for this account.
/// Hidden entries such as auto-review are omitted. An empty result means the
/// cache is absent; callers keep the single template model.
#[cfg(test)]
pub(crate) fn codex_account_catalog() -> Vec<CodexCatalogModel> {
    codex_account_catalog_for(None)
}

/// Prefer the catalog fetched for the bound managed account; the machine-wide
/// Codex CLI cache belongs to whoever last ran `codex login` and may be stale
/// or from another workspace. The CLI cache is used only when no managed
/// account exists; a managed account without a cached catalog yields none.
pub(crate) fn codex_account_catalog_for(account_id: Option<&str>) -> Vec<CodexCatalogModel> {
    if let Some(account_id) = account_id {
        // Another account's peers must never stand in for this binding; an
        // empty result keeps the single template model.
        return crate::services::codex_oauth_models::cached_catalog(account_id);
    }
    // An unbound route authenticates as the managed default. Resolve it from
    // the same manager the proxy uses, so another account's peers are never
    // published while a different account handles the request.
    match crate::services::CodexOAuthService::manager().default_account_id_cached() {
        Ok(Some(default)) => {
            return crate::services::codex_oauth_models::cached_catalog(&default);
        }
        Ok(None) => {}
        // The state is being rewritten; keep the template model rather than
        // guessing at another account.
        Err(()) => return Vec::new(),
    }
    // No managed account yet: the native Codex CLI cache is the only source.
    codex_cli_catalog()
}

fn codex_cli_catalog() -> Vec<CodexCatalogModel> {
    let path = crate::codex_config::get_codex_config_dir().join("models_cache.json");
    let Ok(text) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    let Ok(value) = serde_json::from_str::<Value>(&text) else {
        return Vec::new();
    };
    let Some(models) = value.get("models").and_then(Value::as_array) else {
        return Vec::new();
    };
    let mut catalog: Vec<CodexCatalogModel> = Vec::new();
    for entry in models {
        let Some(object) = entry.as_object() else {
            continue;
        };
        if object.get("visibility").and_then(Value::as_str) == Some("hide")
            || object.get("supported_in_api").and_then(Value::as_bool) == Some(false)
        {
            continue;
        }
        let Some(id) = object
            .get("slug")
            .or_else(|| object.get("id"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|id| !id.is_empty() && *id != "codex-auto-review")
        else {
            continue;
        };
        let display_name = object
            .get("display_name")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|name| !name.is_empty())
            .unwrap_or(id)
            .to_string();
        let context_window = object
            .get("context_window")
            .and_then(Value::as_i64)
            .filter(|value| *value > 0)
            .unwrap_or(272_000);
        // Duplicate slugs would emit duplicate table headers, which is invalid TOML.
        if catalog.iter().any(|model| model.id == id) {
            continue;
        }
        catalog.push(CodexCatalogModel {
            id: id.to_string(),
            display_name,
            context_window,
        });
    }
    catalog
}

/// Model id to send when the client names something outside the account catalog.
/// A stored template id that the cache does not list is not a valid wire id.
pub(crate) fn codex_request_fallback_model(
    account_id: Option<&str>,
    _profile: &str,
    model: &str,
) -> String {
    let catalog = codex_account_catalog_for(account_id);
    if catalog.is_empty() || catalog.iter().any(|entry| entry.id == model) {
        return model.to_string();
    }
    codex_catalog_default_id(&catalog)
        .unwrap_or(model)
        .to_string()
}

pub(crate) fn codex_catalog_default_id(models: &[CodexCatalogModel]) -> Option<&str> {
    models
        .iter()
        .filter(|model| model.id.ends_with("-sol"))
        // Newest Sol generation first; ids sort alphabetically, which would
        // otherwise default to the oldest generation.
        .max_by_key(|model| catalog_generation(&model.id))
        .or_else(|| {
            models
                .iter()
                .max_by_key(|model| catalog_generation(&model.id))
        })
        .map(|model| model.id.as_str())
}

/// Version rank of `gpt-<major>[.<minor>[.<patch>]]-<family>` for ordering.
fn catalog_generation(id: &str) -> Option<(u32, u32, u32)> {
    let version = id.strip_prefix("gpt-")?.split('-').next()?;
    let mut parts = version.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next().map_or(Some(0), |part| part.parse().ok())?;
    let patch = parts.next().map_or(Some(0), |part| part.parse().ok())?;
    Some((major, minor, patch))
}

/// Client-side auto-compact choices for a model whose maximum window is
/// `context`. Only the approved bands get a menu: at least 1M offers
/// 256K/500K/1M, at least 500K offers 256K/500K, and everything below 500K
/// keeps its single window. Grok exposes these through `/context-window`;
/// `context_window` remains the default.
pub(crate) fn context_window_choices(context: i64) -> Option<Vec<i64>> {
    if context >= 1_000_000 {
        Some(vec![256_000, 500_000, 1_000_000])
    } else if context >= 500_000 {
        Some(vec![256_000, 500_000])
    } else {
        None
    }
}

/// The Codex templates ship this window before the account catalog is known.
/// A stored window equal to it counts as the untouched template value, so a
/// smaller account maximum wins; any other stored value is a user edit.
const TEMPLATE_CONTEXT_WINDOW: i64 = 1_000_000;

/// A card window the user edited takes priority. An untouched template value
/// gives way to the model maximum reported by the account, so the default
/// never claims more context than the upstream model accepts.
fn published_context_window(stored: i64, model_max: i64) -> i64 {
    if stored == TEMPLATE_CONTEXT_WINDOW {
        model_max
    } else {
        stored
    }
}

/// Replace a single Codex profile with the account catalog when one is cached.
/// Credentials and an edited context window on the stored default profile are kept.
/// Without a catalog the card's own peer is published and native models stay hidden.
#[cfg(test)]
pub(crate) fn expand_grok_codex_config(text: &str) -> Option<String> {
    expand_grok_codex_config_for(text, None)
}

pub(crate) fn expand_grok_codex_config_for(text: &str, account_id: Option<&str>) -> Option<String> {
    let stored = crate::grok_config::extract_model_config(text)?;
    let catalog = codex_account_catalog_for(account_id);
    let peers: Vec<(String, String, String, i64)>;
    let default_id: String;
    if catalog.is_empty() {
        // Without the account catalog the card's own peer is the only known
        // model. Publish just that peer and limit the picker to it, so Grok's
        // built-in models stay hidden while the route is selected.
        default_id = stored.profile.clone();
        peers = vec![(
            stored.profile.clone(),
            stored.model.clone(),
            stored.name.clone(),
            stored.context_window,
        )];
    } else {
        // An edited card names its chosen peer in `model`; that selection is
        // the published default. Otherwise fall back to the profile name, then
        // the newest catalog default.
        default_id = if catalog.iter().any(|model| model.id == stored.model) {
            stored.model.clone()
        } else if catalog.iter().any(|model| model.id == stored.profile) {
            stored.profile.clone()
        } else {
            codex_catalog_default_id(&catalog)?.to_string()
        };
        peers = catalog
            .iter()
            .map(|model| {
                (
                    model.id.clone(),
                    model.id.clone(),
                    model.display_name.clone(),
                    model.context_window,
                )
            })
            .collect();
    }
    let quote = |value: &str| toml_edit::Value::from(value).to_string();
    let allowed = peers
        .iter()
        .map(|(id, _, _, _)| quote(id))
        .collect::<Vec<_>>()
        .join(", ");
    let mut text = format!(
        "[models]\ndefault = {}\nallowed_models = [{}]\n",
        quote(&default_id),
        allowed
    );
    // Generated peers always carry the managed placeholder. A card's real key
    // must never reach a peer table that would then bypass the local proxy.
    let api_key = "cc-switch-tui-managed";
    for (table, wire_model, name, model_max) in &peers {
        // The template id is often absent from the account cache. Its edited
        // context window still belongs on the peer we publish as the default.
        // The wire model stays the account's id: a template id such as
        // gpt-6.2-sol is rejected by the account.
        let context = if *table == default_id {
            published_context_window(stored.context_window, *model_max)
        } else {
            *model_max
        };
        text.push_str(&format!(
            "\n[model.{}]\nmodel = {}\nbase_url = {}\nname = {}\napi_key = {}\napi_backend = {}\ncontext_window = {context}\n",
            quote(table),
            quote(wire_model),
            quote(&stored.base_url),
            quote(name),
            quote(api_key),
            quote(&stored.api_backend),
        ));
        // The menu follows the peer's own maximum, independent of the edited
        // default above, so every offered window stays inside the upstream limit.
        // Without the account catalog the card's window is the only known bound.
        if let Some(windows) = context_window_choices(*model_max) {
            let list = windows
                .iter()
                .map(i64::to_string)
                .collect::<Vec<_>>()
                .join(", ");
            text.push_str(&format!("context_windows = [{list}]\n"));
        }
    }
    Some(text)
}

#[cfg(test)]
pub(crate) fn expand_agy_codex_settings(settings: &Value) -> Option<Value> {
    expand_agy_codex_settings_for(settings, None)
}

pub(crate) fn expand_agy_codex_settings_for(
    settings: &Value,
    account_id: Option<&str>,
) -> Option<Value> {
    let catalog = codex_account_catalog_for(account_id);
    if catalog.is_empty() {
        return None;
    }
    let stored_id = settings
        .pointer("/gateway/defaultModel")
        .and_then(Value::as_str)
        .unwrap_or("");
    let stored_in_catalog = catalog.iter().any(|model| model.id == stored_id);
    let default_id = if stored_in_catalog {
        stored_id.to_string()
    } else {
        codex_catalog_default_id(&catalog)?.to_string()
    };
    let stored_window = settings
        .pointer(&format!("/gateway/modelOptions/{stored_id}/maxTokens"))
        .and_then(|value| value.as_i64().or_else(|| value.as_u64().map(|n| n as i64)));
    let mut expanded = settings.clone();
    let gateway = expanded
        .as_object_mut()?
        .entry("gateway")
        .or_insert_with(|| json!({}));
    let gateway = gateway.as_object_mut()?;
    gateway.insert(
        "models".into(),
        json!(catalog
            .iter()
            .map(|model| model.id.clone())
            .collect::<Vec<_>>()),
    );
    gateway.insert("defaultModel".into(), json!(default_id));
    gateway.insert("wireProtocol".into(), json!("openai"));
    let mut options = serde_json::Map::new();
    for model in &catalog {
        let max_tokens = if stored_id == model.id || (!stored_in_catalog && model.id == default_id)
        {
            stored_window.map_or(model.context_window, |window| {
                published_context_window(window, model.context_window)
            })
        } else {
            model.context_window
        };
        options.insert(
            model.id.clone(),
            json!({
                "displayName": model.display_name,
                "maxTokens": max_tokens,
                "supportsThinking": true
            }),
        );
    }
    gateway.insert("modelOptions".into(), Value::Object(options));
    Some(expanded)
}

/// Managed subscription profiles contain placeholders; only the proxy obtains tokens.
pub(crate) fn cross_subscription_settings(app: &crate::AppType, codex: bool) -> Value {
    let (model, base, name, context) = if codex {
        (
            "gpt-6.2-sol",
            "https://chatgpt.com/backend-api/codex",
            "GPT-6.2 Sol",
            TEMPLATE_CONTEXT_WINDOW,
        )
    } else {
        ("grok-4.7", "https://api.x.ai/v1", "xAI (Grok)", 500_000i64)
    };
    if *app == crate::AppType::GrokBuild {
        let mut settings = crate::grok_config::build_provider_settings_config(
            name,
            base,
            "cc-switch-tui-managed",
            model,
            "responses",
        );
        let mut doc = settings["config"]
            .as_str()
            .unwrap()
            .parse::<toml_edit::DocumentMut>()
            .unwrap();
        doc["model"][model]["context_window"] = toml_edit::value(context);
        if let Some(windows) = context_window_choices(context) {
            let mut list = toml_edit::Array::new();
            for window in windows {
                list.push(window);
            }
            doc["model"][model]["context_windows"] =
                toml_edit::Item::Value(toml_edit::Value::Array(list));
        }
        settings["config"] = json!(doc.to_string());
        settings
    } else {
        json!({"env":{"GEMINI_API_KEY":"cc-switch-tui-managed", "GOOGLE_GEMINI_BASE_URL":base},
            "gateway":{"wireProtocol":"openai", "models":[model], "defaultModel":model,
                "modelOptions":{model:{"displayName":name,"maxTokens":context,"supportsThinking":true}}}})
    }
}
