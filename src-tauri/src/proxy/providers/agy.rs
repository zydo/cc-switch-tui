//! Antigravity gateway routing. The native client speaks Gemini or OpenAI Chat.
//! OpenAI/Gemini providers pass through; Anthropic providers translate from Chat.
//! Each candidate resolves its own API base, credentials and configured model.
//! Native session IDs keep proxy usage correlated with session-log imports.

use serde_json::{json, Value};

use super::{AuthInfo, AuthStrategy, ProviderAdapter};
use crate::live::project::agy::{
    row_custom_headers, row_wire_protocol, split_effort_marker, GOOG_API_KEY_HEADER, WIRE_OPENAI,
};
use crate::provider::Provider;
use crate::proxy::error::ProxyError;

pub fn uses_subscription(provider: &Provider) -> bool {
    provider.is_codex_oauth() || provider.is_xai_oauth()
}

pub fn uses_anthropic(provider: &Provider) -> bool {
    if uses_subscription(provider) {
        return false;
    }
    crate::live::project::agy::row_upstream_protocol(&provider.settings_config) == "anthropic"
}

/// Preserve a selected model supported by this card; use its configured default
/// when a client still names a model from another failover candidate.
pub fn upstream_model(provider: &Provider, requested: &str) -> Option<String> {
    let gateway = provider.settings_config.get("gateway")?;
    let models = gateway.get("models")?.as_array()?;
    let normalized = || {
        models
            .iter()
            .filter_map(Value::as_str)
            .map(str::trim)
            .filter(|id| !id.is_empty())
    };
    // The stored card still lists the template id. A Codex subscription must
    // decide from the account cache before that list, or gpt-6.2-sol is sent
    // to an account that does not have it.
    if provider.is_codex_oauth() {
        let account = provider.codex_oauth_account_id();
        let catalog = crate::provider_preset_models::codex_account_catalog_for(account.as_deref());
        if !catalog.is_empty() {
            if catalog.iter().any(|model| model.id == requested) {
                return None;
            }
            return crate::provider_preset_models::codex_catalog_default_id(&catalog)
                .map(str::to_string);
        }
    }
    if normalized().any(|model| model == requested) {
        return None;
    }
    gateway
        .get("defaultModel")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|model| normalized().any(|entry| entry == *model))
        .or_else(|| normalized().next())
        .map(str::to_string)
}

pub struct AgyAdapter;

impl AgyAdapter {
    pub fn new() -> Self {
        Self
    }
}

impl Default for AgyAdapter {
    fn default() -> Self {
        Self::new()
    }
}

fn env_text<'a>(provider: &'a Provider, key: &str) -> Option<&'a str> {
    provider
        .settings_config
        .get("env")?
        .get(key)?
        .as_str()
        .map(str::trim)
        .filter(|text| !text.is_empty())
}

/// 行里用户配的请求头。路由模式下加到上游请求上，同名的盖过适配器发的（比如用户自己填的
/// `x-goog-api-key`，直连时也是用户的为准）。
pub fn upstream_headers(provider: &Provider) -> Vec<(String, String)> {
    row_custom_headers(&provider.settings_config)
}

/// agy 请求的是推理强度变体时，改写成上游认的请求：返回改过的路径（去掉 `/agy` 前缀后的）
/// 和档位，`body` 原地改；不是变体返回 `None`，什么都不动。
///
/// - genai：模型在路径里（`/v1beta/models/<模型>:<方法>`）。去掉标记；生成请求再把
///   `generationConfig.thinkingConfig.thinkingLevel` 设成档位、删掉 agy 默认带的
///   `thinkingBudget`（实测 agy 对 gemini 默认发 4000，标了思考发 1024），两个一起发上游
///   可能报错或者照预算走。`countTokens` 和取模型信息只去标记。
/// - openai：模型在 `model` 里。去掉标记，`reasoning_effort` 设成档位。
///
/// 变体的强度压过 agy 自己的 `--effort`：锁死本来就是这个意思。路径里的 `@` 可能被编码成
/// `%40`，两种都认。
pub fn rewrite_effort_variant(path: &str, body: &mut Value) -> Option<(String, &'static str)> {
    if let Some(rest) = path.strip_prefix("/v1beta/models/") {
        let (model, method) = match rest.split_once(':') {
            Some((model, method)) => (model, Some(method)),
            None => (rest, None),
        };
        let model = model.replace("%40", "@");
        let (base, level) = split_effort_marker(&model)?;
        let rewritten = match method {
            Some(method) => format!("/v1beta/models/{base}:{method}"),
            None => format!("/v1beta/models/{base}"),
        };
        if matches!(method, Some("generateContent" | "streamGenerateContent")) {
            set_thinking_level(body, level);
        }
        return Some((rewritten, level));
    }
    if path == "/v1/chat/completions" {
        let model = body.get("model")?.as_str()?;
        let (base, level) = split_effort_marker(model)?;
        let base = base.to_string();
        let object = body.as_object_mut()?;
        object.insert("model".into(), json!(base));
        object.insert("reasoning_effort".into(), json!(level));
        return Some((path.to_string(), level));
    }
    None
}

/// 请求里客户端选的模型 id：genai 在路径里（`/v1beta/models/<id>[:<方法>]`，`%40` 还原成
/// `@`），openai 在请求体的 `model` 里。别的请求（取模型列表等）没有。
pub fn request_model_id(path: &str, body: &Value) -> Option<String> {
    if let Some(rest) = path.strip_prefix("/v1beta/models/") {
        let model = rest.split_once(':').map_or(rest, |(model, _)| model);
        return (!model.is_empty()).then(|| model.replace("%40", "@"));
    }
    if path == "/v1/chat/completions" {
        return body.get("model")?.as_str().map(str::to_string);
    }
    None
}

/// 把请求里的模型换成 `model`（聚合模型解出来的上游名）：genai 返回改写后的路径，openai
/// 改请求体的 `model`、路径不变。
pub fn replace_request_model(path: &str, body: &mut Value, model: &str) -> String {
    if let Some(rest) = path.strip_prefix("/v1beta/models/") {
        return match rest.split_once(':') {
            Some((_, method)) => format!("/v1beta/models/{model}:{method}"),
            None => format!("/v1beta/models/{model}"),
        };
    }
    if let Some(object) = body.as_object_mut() {
        object.insert("model".into(), json!(model));
    }
    path.to_string()
}

/// genai 生成请求对应的会话日志 ID：`agy:<会话>:<步骤>`，和
/// `services::session_usage_agy` 导入时用的一样，代理和导入才不会各记一份。
///
/// agy 在请求体的 `labels` 里带 `cascade_id`（就是会话 ID）和 `last_step_index`，这一轮回复
/// 在会话日志里的步骤号是 `last_step_index + 1`（实测 agy 1.5.20：0→1、3→4、6→7）。`labels`
/// 是 agy 发给上游的私有字段，这里只读，照常原样转发。缺字段或不是生成请求返回 `None`。
pub fn session_usage_id(path: &str, body: &Value) -> Option<String> {
    let method = path.strip_prefix("/v1beta/models/")?.rsplit_once(':')?.1;
    if !matches!(method, "generateContent" | "streamGenerateContent") {
        return None;
    }
    let labels = body.get("labels")?;
    let session = labels
        .get("cascade_id")?
        .as_str()
        .map(str::trim)
        .filter(|id| !id.is_empty() && !id.contains(':'))?;
    let last = labels.get("last_step_index")?;
    let last = last
        .as_u64()
        .or_else(|| last.as_str().and_then(|text| text.trim().parse().ok()))?;
    Some(format!("agy:{session}:{}", last.checked_add(1)?))
}

/// genai 的 `thinkingLevel` 只有 LOW / MEDIUM / HIGH；更高的档不发布，手写的也压到 HIGH。
fn set_thinking_level(body: &mut Value, level: &str) {
    let level = match level {
        "low" => "LOW",
        "medium" => "MEDIUM",
        _ => "HIGH",
    };
    let Some(object) = body.as_object_mut() else {
        return;
    };
    let config = object
        .entry("generationConfig")
        .or_insert_with(|| json!({}));
    if !config.is_object() {
        *config = json!({});
    }
    let thinking = config
        .as_object_mut()
        .expect("generationConfig is an object")
        .entry("thinkingConfig")
        .or_insert_with(|| json!({}));
    if !thinking.is_object() {
        *thinking = json!({});
    }
    let thinking = thinking
        .as_object_mut()
        .expect("thinkingConfig is an object");
    thinking.remove("thinkingBudget");
    thinking.insert("thinkingLevel".into(), json!(level));
}

impl ProviderAdapter for AgyAdapter {
    fn name(&self) -> &'static str {
        "Antigravity"
    }

    fn extract_base_url(&self, provider: &Provider) -> Result<String, ProxyError> {
        if provider.is_codex_oauth() {
            return Ok(super::ProviderType::CodexOAuth.default_endpoint().into());
        }
        if provider.is_xai_oauth() {
            return Ok(super::XAI_API_BASE_URL.into());
        }
        Ok(crate::live::project::agy::upstream_base_url(
            &provider.settings_config,
        ))
    }

    fn extract_auth(&self, provider: &Provider) -> Option<AuthInfo> {
        if uses_subscription(provider) {
            return Some(AuthInfo::new(
                "cc-switch-tui-managed".into(),
                if provider.is_codex_oauth() {
                    AuthStrategy::CodexOAuth
                } else {
                    AuthStrategy::XaiOAuth
                },
            ));
        }
        let key = env_text(provider, "GEMINI_API_KEY")?.to_string();
        let strategy = if uses_anthropic(provider) {
            AuthStrategy::Anthropic
        } else if row_wire_protocol(&provider.settings_config) == WIRE_OPENAI {
            AuthStrategy::Bearer
        } else {
            AuthStrategy::Google
        };
        Some(AuthInfo::new(key, strategy))
    }

    fn build_url(&self, base_url: &str, endpoint: &str) -> String {
        format!(
            "{}/{}",
            base_url.trim_end_matches('/'),
            if endpoint.starts_with("/v1/") {
                endpoint.trim_start_matches("/v1/")
            } else {
                endpoint.trim_start_matches('/')
            }
        )
    }

    fn needs_transform(&self, provider: &Provider) -> bool {
        uses_anthropic(provider) || uses_subscription(provider)
    }
    fn transform_request(&self, body: Value, provider: &Provider) -> Result<Value, ProxyError> {
        if uses_subscription(provider) {
            // The Codex subscription backend rejects max_output_tokens, so its
            // normalizer always drops it; the client's limit only survives on
            // the other subscription routes.
            let explicit_output_limit = !provider.is_codex_oauth()
                && body
                    .get("max_completion_tokens")
                    .or_else(|| body.get("max_tokens"))
                    .is_some();
            let original_tools = body.get("tools").cloned();
            let format = body.get("response_format").cloned();
            let reasoning = body.get("reasoning_effort").cloned();
            let parallel = body.get("parallel_tool_calls").cloned();
            let mut response = super::transform_responses::anthropic_to_responses(
                super::agy_anthropic::request(body)?,
                None,
                provider.is_codex_oauth(),
                provider.codex_fast_mode_enabled(),
            )?;
            if !explicit_output_limit {
                response
                    .as_object_mut()
                    .expect("Responses body")
                    .remove("max_output_tokens");
            }
            if let (Some(source), Some(target)) = (
                original_tools.as_ref().and_then(Value::as_array),
                response.get_mut("tools").and_then(Value::as_array_mut),
            ) {
                for (source, target) in source.iter().zip(target.iter_mut()) {
                    if let Some(strict) = source.pointer("/function/strict") {
                        target["strict"] = strict.clone();
                    }
                }
            }
            if let Some(format) = format.filter(|value| !value.is_null()) {
                response["text"] = json!({"format":match format["type"].as_str() {
                    Some("json_schema") => {
                        let mut schema = format.get("json_schema").cloned().filter(Value::is_object).ok_or_else(|| ProxyError::InvalidRequest(crate::t!("JSON schema format requires a schema object", "JSON Schema 输出格式需要 Schema 对象").into()))?;
                        schema["type"] = json!("json_schema");
                        schema
                    }
                    Some("json_object" | "text") => format,
                    _ => return Err(ProxyError::InvalidRequest(crate::t!("Unsupported response format", "不支持的响应格式").into())),
                }});
            }
            if let Some(effort) = reasoning {
                response["reasoning"] = json!({"effort":effort});
            }
            if let Some(parallel) = parallel {
                response["parallel_tool_calls"] = parallel;
            }
            if provider.is_xai_oauth() {
                super::transform_codex_responses_xai_sanitize::sanitize_xai_responses_request(
                    &mut response,
                );
            }
            Ok(response)
        } else if uses_anthropic(provider) {
            super::agy_anthropic::request(body)
        } else {
            Ok(body)
        }
    }

    fn add_auth_headers(
        &self,
        request: reqwest::RequestBuilder,
        auth: &AuthInfo,
    ) -> reqwest::RequestBuilder {
        if matches!(
            auth.strategy,
            AuthStrategy::CodexOAuth | AuthStrategy::XaiOAuth
        ) {
            return super::ClaudeAdapter::new().add_auth_headers(request, auth);
        }
        if auth.strategy == AuthStrategy::Anthropic {
            return request
                .header("x-api-key", &auth.api_key)
                .header("anthropic-version", "2023-06-01");
        }
        let request = request.bearer_auth(&auth.api_key);
        if auth.strategy == AuthStrategy::Google {
            request.header(GOOG_API_KEY_HEADER, &auth.api_key)
        } else {
            request
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::live::project::agy::GOOGLE_GEMINI_API_URL;
    use serde_json::json;

    #[test]
    fn codex_catalog_model_is_kept_when_the_saved_card_lists_only_its_default() {
        let home = tempfile::tempdir().unwrap();
        let _env = crate::test_support::TestEnvGuard::isolated(home.path());
        let codex = home.path().join(".codex");
        std::fs::create_dir_all(&codex).unwrap();
        std::fs::write(
            codex.join("models_cache.json"),
            r#"{"models":[{"slug":"gpt-5.6-luna","display_name":"GPT-5.6 Luna","visibility":"list"},{"slug":"gpt-5.6-sol","display_name":"GPT-5.6 Sol","visibility":"list"}]}"#,
        )
        .unwrap();
        let mut provider = row(json!({
            "env": {"GEMINI_API_KEY": "placeholder"},
            "gateway": {"models": ["gpt-6.2-sol"], "defaultModel": "gpt-6.2-sol"}
        }));
        provider.meta = Some(crate::provider::ProviderMeta {
            provider_type: Some("codex_oauth".into()),
            ..Default::default()
        });
        assert_eq!(upstream_model(&provider, "gpt-5.6-luna"), None);
        assert_eq!(
            upstream_model(&provider, "gpt-6.2-sol").as_deref(),
            Some("gpt-5.6-sol")
        );
        assert_eq!(
            upstream_model(&provider, "grok-4.7").as_deref(),
            Some("gpt-5.6-sol")
        );
    }

    #[test]
    fn model_fallback_matches_the_normalized_native_catalog() {
        let mut provider = row(
            json!({"env":{"GEMINI_API_KEY":"fixture"},"gateway":{"models":[" a ","b"],"defaultModel":" b "}}),
        );
        assert_eq!(upstream_model(&provider, "a"), None);
        assert_eq!(upstream_model(&provider, "b"), None);
        assert_eq!(
            upstream_model(&provider, "other-provider-model").as_deref(),
            Some("b")
        );
        provider.settings_config["gateway"]
            .as_object_mut()
            .unwrap()
            .remove("defaultModel");
        assert_eq!(
            upstream_model(&provider, "other-provider-model").as_deref(),
            Some("a")
        );
    }

    #[test]
    fn nonstandard_openai_base_and_anthropic_auth_follow_upstream_contract() {
        let provider = row(
            json!({"env":{"GEMINI_API_KEY":"fixture","GOOGLE_GEMINI_BASE_URL":"https://api.z.ai/api/coding/paas/v4"},"gateway":{"wireProtocol":"openai"}}),
        );
        let adapter = AgyAdapter;
        assert_eq!(
            adapter.build_url(
                &adapter.extract_base_url(&provider).unwrap(),
                "/v1/chat/completions"
            ),
            "https://api.z.ai/api/coding/paas/v4/chat/completions"
        );
        let provider = row(
            json!({"env":{"GEMINI_API_KEY":"fixture","GOOGLE_GEMINI_BASE_URL":"https://api.example/anthropic"},"gateway":{"wireProtocol":"anthropic"}}),
        );
        assert!(adapter.needs_transform(&provider));
        assert_eq!(
            adapter.build_url(
                &adapter.extract_base_url(&provider).unwrap(),
                "/v1/messages"
            ),
            "https://api.example/anthropic/v1/messages"
        );
        let mut names = header_names(&provider);
        names.sort();
        assert_eq!(names, ["anthropic-version", "x-api-key"]);
    }

    #[test]
    fn the_requested_model_is_read_and_replaced_where_each_protocol_carries_it() {
        let mut body = json!({"contents": []});
        let path = "/v1beta/models/ccs-rc--gemini-3.5-flash%40high:streamGenerateContent";
        assert_eq!(
            request_model_id(path, &body).as_deref(),
            Some("ccs-rc--gemini-3.5-flash@high")
        );
        assert_eq!(
            replace_request_model(path, &mut body, "gemini-3.5-flash@high"),
            "/v1beta/models/gemini-3.5-flash@high:streamGenerateContent"
        );
        assert_eq!(body, json!({"contents": []}), "genai bodies are untouched");
        assert_eq!(request_model_id("/v1beta/models", &body), None);

        let mut body = json!({"model": "ccs-ds--deepseek-flash", "messages": []});
        let path = "/v1/chat/completions";
        assert_eq!(
            request_model_id(path, &body).as_deref(),
            Some("ccs-ds--deepseek-flash")
        );
        assert_eq!(
            replace_request_model(path, &mut body, "deepseek-flash"),
            path
        );
        assert_eq!(body["model"], "deepseek-flash");
    }

    fn row(settings: serde_json::Value) -> Provider {
        Provider::with_id("relay".into(), "Relay".into(), settings, None)
    }

    fn header_names(provider: &Provider) -> Vec<String> {
        let adapter = AgyAdapter::new();
        let auth = adapter.extract_auth(provider).unwrap();
        let request = adapter
            .add_auth_headers(reqwest::Client::new().get("http://localhost/"), &auth)
            .build()
            .unwrap();
        request.headers().keys().map(ToString::to_string).collect()
    }

    #[test]
    fn urls_follow_the_direct_gateway_rules() {
        let adapter = AgyAdapter::new();
        let relay = row(json!({"env": {"GEMINI_API_KEY": "k",
            "GOOGLE_GEMINI_BASE_URL": "https://relay.test/v1beta/"}}));
        let base = adapter.extract_base_url(&relay).unwrap();
        assert_eq!(
            adapter.build_url(&base, "/v1beta/models/m:streamGenerateContent?alt=sse"),
            "https://relay.test/v1beta/models/m:streamGenerateContent?alt=sse"
        );
        let deepseek = row(json!({"env": {"GEMINI_API_KEY": "k",
            "GOOGLE_GEMINI_BASE_URL": "https://api.deepseek.com/v1"},
            "gateway": {"wireProtocol": "openai"}}));
        let base = adapter.extract_base_url(&deepseek).unwrap();
        assert_eq!(
            adapter.build_url(&base, "/v1/chat/completions"),
            "https://api.deepseek.com/v1/chat/completions"
        );
        let google = row(json!({"env": {"GEMINI_API_KEY": "k"}}));
        assert_eq!(
            adapter.extract_base_url(&google).unwrap(),
            GOOGLE_GEMINI_API_URL
        );
    }

    #[test]
    fn genai_sends_both_key_headers_and_openai_only_bearer() {
        let genai = row(json!({"env": {"GEMINI_API_KEY": "k"}}));
        assert_eq!(header_names(&genai), ["authorization", "x-goog-api-key"]);
        let openai = row(json!({"env": {"GEMINI_API_KEY": "k"},
            "gateway": {"wireProtocol": "openai"}}));
        assert_eq!(header_names(&openai), ["authorization"]);
        assert!(AgyAdapter::new()
            .extract_auth(&row(json!({"env": {"GEMINI_API_KEY": " "}})))
            .is_none());
    }

    #[test]
    fn genai_variants_drop_the_marker_and_lock_the_thinking_level() {
        let mut body = json!({"contents": [{"parts": [{"text": "hi"}]}],
            "generationConfig": {"temperature": 1,
                "thinkingConfig": {"thinkingBudget": 4000, "includeThoughts": true}}});
        let original_contents = body["contents"].clone();
        let (path, level) = rewrite_effort_variant(
            "/v1beta/models/gemini-4-argon%40high:streamGenerateContent",
            &mut body,
        )
        .unwrap();
        assert_eq!(path, "/v1beta/models/gemini-4-argon:streamGenerateContent");
        assert_eq!(level, "high");
        assert_eq!(
            body["generationConfig"],
            json!({"temperature": 1,
                "thinkingConfig": {"includeThoughts": true, "thinkingLevel": "HIGH"}})
        );
        assert_eq!(body["contents"], original_contents, "对话内容不动");

        // 没有 generationConfig 时补上；countTokens 只去标记。
        let mut bare = json!({});
        rewrite_effort_variant("/v1beta/models/m@low:generateContent", &mut bare).unwrap();
        assert_eq!(
            bare,
            json!({"generationConfig": {"thinkingConfig": {"thinkingLevel": "LOW"}}})
        );
        let mut count = json!({"contents": []});
        let (path, _) =
            rewrite_effort_variant("/v1beta/models/m@low:countTokens", &mut count).unwrap();
        assert_eq!(path, "/v1beta/models/m:countTokens");
        assert_eq!(count, json!({"contents": []}));
    }

    #[test]
    fn openai_variants_set_reasoning_effort() {
        let mut body = json!({"model": "deepseek-v4@max", "reasoning_effort": "low",
            "messages": [{"role": "user", "content": "hi"}]});
        let (path, level) = rewrite_effort_variant("/v1/chat/completions", &mut body).unwrap();
        assert_eq!((path.as_str(), level), ("/v1/chat/completions", "max"));
        assert_eq!(body["model"], "deepseek-v4");
        assert_eq!(body["reasoning_effort"], "max");
    }

    #[test]
    fn requests_without_a_variant_are_left_alone() {
        for (path, body) in [
            (
                "/v1beta/models/gemini-4-argon:streamGenerateContent",
                json!({"a": 1}),
            ),
            (
                "/v1beta/models/claude-sonnet-4@20250514:generateContent",
                json!({"a": 1}),
            ),
            ("/v1beta/models", Value::Null),
            (
                "/v1/chat/completions",
                json!({"model": "deepseek-v4", "reasoning_effort": "high"}),
            ),
            ("/v1/models", Value::Null),
        ] {
            let mut copy = body.clone();
            assert!(rewrite_effort_variant(path, &mut copy).is_none(), "{path}");
            assert_eq!(copy, body);
        }
    }

    #[test]
    fn genai_generations_carry_the_session_log_usage_id() {
        let body = json!({"contents": [], "labels": {
            "cascade_id": "5e302f18-142f-491b-9631-874f351b0405",
            "last_step_index": "3", "client": "antigravity-cli"}});
        let path = "/v1beta/models/gemini-3.5-flash:streamGenerateContent";
        assert_eq!(
            session_usage_id(path, &body).as_deref(),
            Some("agy:5e302f18-142f-491b-9631-874f351b0405:4")
        );
        assert_eq!(
            session_usage_id(
                "/v1beta/models/m:generateContent",
                &json!({"labels": {"cascade_id": "c", "last_step_index": 0}})
            )
            .as_deref(),
            Some("agy:c:1")
        );
        // countTokens 不是一轮回复；缺字段、步骤号不是数字都不拼。
        assert!(session_usage_id("/v1beta/models/m:countTokens", &body).is_none());
        for labels in [
            json!({"last_step_index": "3"}),
            json!({"cascade_id": " ", "last_step_index": "3"}),
            json!({"cascade_id": "c", "last_step_index": "x"}),
            json!({"cascade_id": "c"}),
        ] {
            assert!(session_usage_id(path, &json!({"labels": labels})).is_none());
        }
        assert!(session_usage_id(path, &json!({})).is_none());
        assert!(session_usage_id("/v1/chat/completions", &body).is_none());
    }

    #[test]
    fn outgoing_headers_replace_custom_key_and_reject_protected_overrides() {
        let provider = row(
            json!({"env":{"GEMINI_API_KEY":"ordinary"},"gateway":{"customHeaders":{"x-goog-api-key":"custom","authorization":"Bearer unsafe","host":"unsafe.test","x-team":"team"}}}),
        );
        for method in [reqwest::Method::GET, reqwest::Method::POST] {
            let request = reqwest::Client::new()
                .request(method, "http://localhost/")
                .header("x-goog-api-key", "ordinary")
                .header("authorization", "Bearer ordinary");
            let built = apply_upstream_headers(request, &provider).build().unwrap();
            assert_eq!(built.headers().get_all("x-goog-api-key").iter().count(), 1);
            assert_eq!(built.headers()["x-goog-api-key"], "custom");
            assert_eq!(built.headers()["authorization"], "Bearer ordinary");
            assert!(!built.headers().contains_key("host"));
            assert_eq!(built.headers()["x-team"], "team");
        }
    }

    #[test]
    fn user_headers_are_trimmed_and_blank_ones_dropped() {
        let relay = row(json!({"env": {"GEMINI_API_KEY": "k"},
            "gateway": {"customHeaders": {" X-Team ": " 1 ", "x-empty": " ", "": "v"}}}));
        assert_eq!(
            upstream_headers(&relay),
            [("X-Team".to_string(), "1".to_string())]
        );
    }
}

/// Validate row overrides and replace existing values, matching native gateway behavior.
pub fn apply_upstream_headers(
    request: reqwest::RequestBuilder,
    provider: &Provider,
) -> reqwest::RequestBuilder {
    let mut headers = reqwest::header::HeaderMap::new();
    for (name, value) in upstream_headers(provider) {
        let Ok(name) = reqwest::header::HeaderName::from_bytes(name.as_bytes()) else {
            continue;
        };
        if name.as_str() != "x-goog-api-key" && is_protected_local_proxy_override_header(&name) {
            continue;
        }
        let Ok(value) = reqwest::header::HeaderValue::from_str(&value) else {
            continue;
        };
        headers.insert(name, value);
    }
    request.headers(headers)
}

fn is_protected_local_proxy_override_header(name: &reqwest::header::HeaderName) -> bool {
    matches!(
        name.as_str(),
        "host"
            | "content-length"
            | "transfer-encoding"
            | "connection"
            | "proxy-authorization"
            | "proxy-authenticate"
            | "te"
            | "trailer"
            | "upgrade"
            | "accept-encoding"
            | "content-type"
            | "authorization"
            | "x-api-key"
            | "x-goog-api-key"
            | "chatgpt-account-id"
            | "session_id"
            | "copilot-session-token"
            | "x-client-request-id"
            | "x-codex-window-id"
            | "x-forwarded-host"
            | "x-forwarded-port"
            | "x-forwarded-proto"
            | "forwarded"
            | "cf-connecting-ip"
            | "cf-ipcountry"
            | "cf-ray"
            | "cf-visitor"
            | "true-client-ip"
            | "fastly-client-ip"
            | "x-azure-clientip"
            | "x-azure-fdid"
            | "x-azure-ref"
            | "akamai-origin-hop"
            | "x-akamai-config-log-detail"
            | "x-request-id"
            | "x-correlation-id"
            | "x-trace-id"
            | "x-amzn-trace-id"
            | "x-b3-traceid"
            | "x-b3-spanid"
            | "x-b3-parentspanid"
            | "x-b3-sampled"
            | "traceparent"
            | "tracestate"
    )
}

#[cfg(test)]
mod subscription_tests {
    use super::*;
    #[test]
    fn cross_subscription_requests_keep_tools_results_and_reasoning() {
        for auth in ["codex_oauth", "xai_oauth"] {
            let provider: Provider = serde_json::from_value(json!({"id":"sub","name":"Subscription","settingsConfig":{"env":{"GOOGLE_GEMINI_BASE_URL":"https://untrusted.invalid"}},"meta":{"providerType":auth}})).unwrap();
            let adapter = AgyAdapter;
            let base = adapter.extract_base_url(&provider).unwrap();
            assert!(!base.contains("untrusted"));
            assert!(adapter.extract_auth(&provider).is_some());
            let body = adapter.transform_request(json!({"model":"test-model","reasoning_effort":"high","parallel_tool_calls":false,"messages":[
                {"role":"system","content":"Be concise"},
                {"role":"assistant","content":null,"tool_calls":[{"id":"c1","type":"function","function":{"name":"read","arguments":"{\"path\":\"test\"}"}}]},
                {"role":"tool","tool_call_id":"c1","content":"hello"}],
                "tools":[{"type":"function","function":{"name":"read","parameters":{"type":"object","properties":{"path":{"type":"string"}}}}}]}), &provider).unwrap();
            assert_eq!(body["instructions"], "Be concise");
            assert_eq!(body["reasoning"]["effort"], "high");
            assert_eq!(body["parallel_tool_calls"], false);
            assert_eq!(body["tools"][0]["name"], "read");
            assert!(body["input"]
                .as_array()
                .unwrap()
                .iter()
                .any(|i| i["type"] == "function_call_output"
                    && i["call_id"] == "c1"
                    && (i["output"] == "hello" || i["output"][0]["text"] == "hello")));
        }
    }
}

#[cfg(test)]
mod subscription_format_tests {
    use super::*;
    #[test]
    fn subscriptions_preserve_json_formats_and_strict_tools_without_default_output_cap() {
        for auth in ["codex_oauth", "xai_oauth"] {
            let provider: Provider = serde_json::from_value(json!({"id":"sub","name":"Subscription","settingsConfig":{},"meta":{"providerType":auth}})).unwrap();
            for format in [
                json!({"type":"json_object"}),
                json!({"type":"json_schema","json_schema":{"name":"answer","strict":true,"schema":{"type":"object","properties":{"answer":{"type":"string"}},"required":["answer"],"additionalProperties":false}}}),
            ] {
                let body = AgyAdapter.transform_request(json!({"model":"gpt-6.2-sol","messages":[{"role":"user","content":"hello"}],"response_format":format,"tools":[{"type":"function","function":{"name":"read","strict":true,"parameters":{"type":"object"}}}]}), &provider).unwrap();
                assert_eq!(body["text"]["format"]["type"], format["type"]);
                if format["type"] == "json_schema" {
                    assert_eq!(
                        body["text"]["format"]["schema"],
                        format["json_schema"]["schema"]
                    );
                    assert_eq!(body["text"]["format"]["strict"], true);
                }
                assert_eq!(body["tools"][0]["strict"], true);
                assert!(body.get("max_output_tokens").is_none());
            }
        }
    }
}
