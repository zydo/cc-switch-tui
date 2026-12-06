//! Grok Build (`~/.grok/config.toml`) 配置适配层。
//!
//! 供应商快照形状：`{"config": "<完整 config.toml 文本>"}`。官方条目
//! （category = "official"）的 config 为空——不写自定义模型表，Grok CLI
//! 回落到自带的 xAI OAuth 登录；非官方供应商必须携带完整的
//! `[models]` + `[model.<name>]` 自定义模型配置。

use serde_json::{json, Value};
use std::fs;
use std::path::PathBuf;

use crate::config::get_home_dir;
use crate::error::AppError;
use crate::provider::Provider;

pub const DEFAULT_MODEL: &str = "grok-4.7";
pub const DEFAULT_API_BACKEND: &str = "responses";
pub const DEFAULT_CONTEXT_WINDOW: i64 = 500_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GrokModelConfig {
    pub profile: String,
    pub model: String,
    pub base_url: String,
    pub name: String,
    pub api_key: Option<String>,
    pub env_key: Option<String>,
    pub api_backend: String,
    pub context_window: i64,
}

/// Native Grok Official sign-in. A managed Codex subscription card can carry
/// the official category through imports, but it keeps its own profile.
pub(crate) fn is_native_official(provider: &Provider) -> bool {
    provider.category.as_deref() == Some("official") && !provider.is_codex_oauth()
}

/// Grok Build 配置目录（`~/.grok`）。
pub fn get_grok_config_dir() -> PathBuf {
    crate::settings::get_grok_override_dir().unwrap_or_else(|| get_home_dir().join(".grok"))
}

/// Grok Build live 配置路径（`~/.grok/config.toml`）。
pub fn get_grok_config_path() -> PathBuf {
    get_grok_config_dir().join("config.toml")
}

fn required_non_empty_string<'a>(
    table: &'a toml::value::Table,
    key: &str,
) -> Result<&'a str, AppError> {
    table
        .get(key)
        .and_then(toml::Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| {
            AppError::localized(
                "provider.grokbuild.field.missing",
                format!("Grok Build 配置缺少有效的 {key} 字段"),
                format!("Grok Build configuration is missing a valid {key} field"),
            )
        })
}

fn optional_non_empty_string(table: &toml::value::Table, key: &str) -> Option<String> {
    table
        .get(key)
        .and_then(toml::Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(ToString::to_string)
}

/// 仅做语法校验的 Grok Build config 文档校验（允许空文档）。
///
/// 官方条目走 Grok CLI 自带的 xAI OAuth 登录，config.toml 不需要（通常也没有）
/// 自定义模型表：空文档合法，非空只要求 TOML 语法合法。live 层的读写与官方
/// 快照校验都用它；"必须有完整自定义模型表"的强校验见 `validate_config_toml`。
pub fn validate_config_toml_syntax(config_toml: &str) -> Result<(), AppError> {
    if config_toml.trim().is_empty() {
        return Ok(());
    }
    config_toml
        .parse::<toml::Value>()
        .map(|_| ())
        .map_err(|error| {
            AppError::localized(
                "provider.grokbuild.config.invalid_toml",
                format!("Grok Build config.toml 格式错误: {error}"),
                format!("Invalid Grok Build config.toml: {error}"),
            )
        })
}

/// Official login may still have global [models] preferences. Incomplete explicit
/// custom profiles must not be silently reclassified as official.
pub fn is_official_live_config(config_toml: &str) -> bool {
    let Ok(document) = config_toml.parse::<toml::Value>() else {
        return false;
    };
    let Some(root) = document.as_table() else {
        return false;
    };
    !root.contains_key("model")
        && root.get("models").is_none_or(|models| {
            models
                .as_table()
                .is_some_and(|table| !table.contains_key("default"))
        })
}

/// 校验供应商自有的 Grok Build TOML 文档。
pub fn validate_config_toml(config_toml: &str) -> Result<(), AppError> {
    let document = config_toml.parse::<toml::Value>().map_err(|error| {
        AppError::localized(
            "provider.grokbuild.config.invalid_toml",
            format!("Grok Build config.toml 格式错误: {error}"),
            format!("Invalid Grok Build config.toml: {error}"),
        )
    })?;

    let root = document.as_table().ok_or_else(|| {
        AppError::localized(
            "provider.grokbuild.config.not_table",
            "Grok Build 配置必须是 TOML 表结构",
            "Grok Build configuration must be a TOML table",
        )
    })?;
    let models = root
        .get("models")
        .and_then(toml::Value::as_table)
        .ok_or_else(|| {
            AppError::localized(
                "provider.grokbuild.models.missing",
                "Grok Build 配置缺少 [models]",
                "Grok Build configuration is missing [models]",
            )
        })?;
    let default_model = required_non_empty_string(models, "default")?;
    let model_entries = root
        .get("model")
        .and_then(toml::Value::as_table)
        .ok_or_else(|| {
            AppError::localized(
                "provider.grokbuild.model.missing",
                "Grok Build 配置缺少 [model.<name>]",
                "Grok Build configuration is missing [model.<name>]",
            )
        })?;
    let selected_model = model_entries
        .get(default_model)
        .and_then(toml::Value::as_table)
        .ok_or_else(|| {
            AppError::localized(
                "provider.grokbuild.default_model.missing",
                format!("Grok Build 配置缺少 [model.\"{default_model}\"]"),
                format!("Grok Build configuration is missing [model.\"{default_model}\"]"),
            )
        })?;

    required_non_empty_string(selected_model, "model")?;
    required_non_empty_string(selected_model, "base_url")?;
    required_non_empty_string(selected_model, "name")?;
    if optional_non_empty_string(selected_model, "api_key").is_none()
        && optional_non_empty_string(selected_model, "env_key").is_none()
    {
        return Err(AppError::localized(
            "provider.grokbuild.credentials.missing",
            "Grok Build 配置缺少有效的 api_key 或 env_key 字段",
            "Grok Build configuration is missing a valid api_key or env_key field",
        ));
    }
    let backend = required_non_empty_string(selected_model, "api_backend")?;
    if !["responses", "chat_completions", "messages"].contains(&backend) {
        return Err(AppError::InvalidInput(
            crate::t!(
                "Grok api_backend must be responses, chat_completions, or messages",
                "Grok api_backend 必须是 responses、chat_completions 或 messages"
            )
            .into(),
        ));
    }

    selected_model
        .get("context_window")
        .and_then(toml::Value::as_integer)
        .filter(|value| *value > 0)
        .ok_or_else(|| {
            AppError::localized(
                "provider.grokbuild.context_window.invalid",
                "Grok Build context_window 必须是正整数",
                "Grok Build context_window must be a positive integer",
            )
        })?;

    Ok(())
}

pub fn extract_model_config(config_toml: &str) -> Option<GrokModelConfig> {
    let document = config_toml.parse::<toml::Value>().ok()?;
    let root = document.as_table()?;
    let default_model = root
        .get("models")?
        .as_table()?
        .get("default")?
        .as_str()?
        .trim();
    let selected_model = root
        .get("model")?
        .as_table()?
        .get(default_model)?
        .as_table()?;
    Some(GrokModelConfig {
        profile: default_model.to_string(),
        model: selected_model.get("model")?.as_str()?.trim().to_string(),
        base_url: selected_model
            .get("base_url")?
            .as_str()?
            .trim_end_matches('/')
            .to_string(),
        name: selected_model.get("name")?.as_str()?.trim().to_string(),
        api_key: optional_non_empty_string(selected_model, "api_key"),
        env_key: optional_non_empty_string(selected_model, "env_key"),
        api_backend: selected_model
            .get("api_backend")?
            .as_str()?
            .trim()
            .to_string(),
        context_window: selected_model.get("context_window")?.as_integer()?,
    })
}

pub fn extract_credentials(config_toml: &str) -> Option<(String, String)> {
    let config = extract_model_config(config_toml)?;
    // 凭据只来自两个显式声明的来源：
    //   1. 配置里的内联 `api_key`，或
    //   2. `env_key` 指名的进程环境变量。
    //
    // 刻意不无条件兜底 `XAI_API_KEY`：声明的 `env_key` 变量未设置时，静默换上
    // 别家账号的 key 会把密钥泄漏给这份 config 指向的任意 `base_url`。声明了
    // 间接引用但变量缺失必须呈现为"没有凭据"（None），让调用方大声失败，
    // 而不是把错误的密钥发出去。
    let api_key = config.api_key.or_else(|| {
        config
            .env_key
            .as_deref()
            .and_then(|key| std::env::var(key).ok())
            .map(|value| value.trim().to_string())
            .filter(|value| !value.is_empty())
    })?;
    Some((config.base_url, api_key))
}

/// Use a private live-only profile name so routing Official cannot overwrite a
/// user's model table whose key happens to be the built-in model ID.
pub(crate) fn official_proxy_settings(
    live: &str,
    proxy_url: &str,
    placeholder: &str,
) -> Result<Value, AppError> {
    let current = live
        .parse::<toml::Value>()
        .map_err(|error| AppError::Config(error.to_string()))?;
    let base = "cc-switch-tui-grok-official";
    let selected = selected_model_profile(live);
    let mut profile = selected
        .as_deref()
        .filter(|name| name.starts_with(base) && has_proxy_placeholder(live, placeholder))
        .unwrap_or(base)
        .to_owned();
    let mut suffix = 1;
    while current.get("model").and_then(|v| v.get(&profile)).is_some()
        && !(selected.as_deref() == Some(profile.as_str())
            && has_proxy_placeholder(live, placeholder))
    {
        suffix += 1;
        profile = format!("{base}-{suffix}");
    }
    let settings = build_provider_settings_config(
        "Grok Official (CC-Switch)",
        proxy_url,
        placeholder,
        DEFAULT_MODEL,
        "responses",
    );
    let mut doc = settings["config"]
        .as_str()
        .unwrap()
        .parse::<toml_edit::DocumentMut>()
        .map_err(|error| AppError::Config(error.to_string()))?;
    let table = doc["model"]
        .as_table_like_mut()
        .unwrap()
        .remove(DEFAULT_MODEL)
        .unwrap();
    doc["models"]["default"] = toml_edit::value(&profile);
    doc["model"][&profile] = table;
    // Grok treats this as a custom endpoint; explicitly retain the official
    // Responses backend's hosted Web/X search capability.
    doc["model"][&profile]["supports_backend_search"] = toml_edit::value(true);
    Ok(json!({"config":doc.to_string()}))
}

pub fn extract_inline_api_key(config_toml: &str) -> Option<String> {
    extract_model_config(config_toml)?.api_key
}

pub fn extract_base_url(config_toml: &str) -> Option<String> {
    Some(extract_model_config(config_toml)?.base_url)
}

/// 规范化 `--api-format` 到 Grok Build 的 `api_backend` 取值。
pub fn normalize_api_backend(raw: &str) -> Result<&'static str, AppError> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "" => Ok(DEFAULT_API_BACKEND),
        "responses" | "openai_responses" | "openai-responses" => Ok("responses"),
        "chat" | "chat_completions" | "chat-completions" | "openai_chat" | "openai-chat" => {
            Ok("chat_completions")
        }
        "anthropic" | "anthropic_messages" | "anthropic-messages" | "messages" => Ok("messages"),
        other => Err(AppError::InvalidInput(crate::t!(
            format!("invalid API format '{other}'. Valid values: responses, chat, messages"),
            format!("无效的 API 格式 '{other}'。可用值：responses、chat、messages")
        ))),
    }
}

/// 从端点/密钥/模型组装供应商快照（非交互 add 与 deeplink 导入共用此形状）。
/// profile 名与上游模型 id 一致，与 GUI 的导入行为相同。
pub fn build_provider_settings_config(
    name: &str,
    base_url: &str,
    api_key: &str,
    model: &str,
    api_backend: &str,
) -> Value {
    let quote = |value: &str| toml_edit::Value::from(value).to_string();
    let model = model.trim();
    let model = if model.is_empty() {
        DEFAULT_MODEL
    } else {
        model
    };
    let backend = if api_backend.trim().is_empty() {
        DEFAULT_API_BACKEND
    } else {
        api_backend.trim()
    };
    let config = format!(
        "[models]
default = {model_q}

[model.{model_q}]
model = {model_q}
base_url = {endpoint_q}
name = {name_q}
api_key = {key_q}
api_backend = {backend_q}
context_window = {context_window}
",
        model_q = quote(model),
        endpoint_q = quote(base_url.trim()),
        name_q = quote(name.trim()),
        key_q = quote(api_key.trim()),
        backend_q = quote(backend),
        context_window = DEFAULT_CONTEXT_WINDOW,
    );
    json!({ "config": config })
}

/// Update the selected model without dropping its profile name, env_key, headers,
/// context window, or other client-supported options.
pub(crate) fn update_provider_settings_config(
    current: Option<&Value>,
    name: &str,
    base_url: &str,
    api_key: &str,
    model: &str,
    backend: &str,
) -> Value {
    let Some(text) = current
        .and_then(|v| v.get("config"))
        .and_then(Value::as_str)
    else {
        return build_provider_settings_config(name, base_url, api_key, model, backend);
    };
    let Some(selected) = extract_model_config(text) else {
        return build_provider_settings_config(name, base_url, api_key, model, backend);
    };
    let Ok(mut doc) = text.parse::<toml_edit::DocumentMut>() else {
        return current.unwrap().clone();
    };
    for (field, value) in [
        ("name", name),
        ("base_url", base_url),
        ("model", model),
        ("api_backend", backend),
    ] {
        let value = if field == "api_backend" && value.trim().is_empty() {
            DEFAULT_API_BACKEND
        } else {
            value.trim()
        };
        doc["model"][&selected.profile][field] = toml_edit::value(value);
    }
    if api_key.trim().is_empty() {
        if let Some(table) = doc["model"][&selected.profile].as_table_like_mut() {
            table.remove("api_key");
        }
    } else {
        doc["model"][&selected.profile]["api_key"] = toml_edit::value(api_key.trim());
    }
    json!({ "config": doc.to_string() })
}

fn update_selected_model_string(
    config_toml: &str,
    field: &str,
    value: &str,
) -> Result<String, AppError> {
    let mut document = config_toml
        .parse::<toml_edit::DocumentMut>()
        .map_err(|error| {
            AppError::localized(
                "provider.grokbuild.config.invalid_toml",
                format!("Grok Build config.toml 格式错误: {error}"),
                format!("Invalid Grok Build config.toml: {error}"),
            )
        })?;
    let default_model = document
        .get("models")
        .and_then(|item| item.get("default"))
        .and_then(toml_edit::Item::as_str)
        .map(str::trim)
        .filter(|model| !model.is_empty())
        .ok_or_else(|| {
            AppError::localized(
                "provider.grokbuild.default_model.missing",
                "Grok Build 配置缺少 models.default",
                "Grok Build configuration is missing models.default",
            )
        })?
        .to_string();

    let selected_model = document
        .get_mut("model")
        .and_then(|item| item.get_mut(&default_model))
        .and_then(toml_edit::Item::as_table_like_mut)
        .ok_or_else(|| {
            AppError::localized(
                "provider.grokbuild.default_model.missing",
                format!("Grok Build 配置缺少 [model.\"{default_model}\"]"),
                format!("Grok Build configuration is missing [model.\"{default_model}\"]"),
            )
        })?;
    selected_model.insert(field, toml_edit::value(value));
    Ok(document.to_string())
}

pub fn apply_proxy_takeover(
    config_toml: &str,
    proxy_base_url: &str,
    token_placeholder: &str,
) -> Result<String, AppError> {
    let updated = update_selected_model_string(config_toml, "base_url", proxy_base_url)?;
    let updated = update_selected_model_string(&updated, "api_key", token_placeholder)?;
    let updated = update_selected_model_string(&updated, "api_backend", DEFAULT_API_BACKEND)?;
    rewrite_managed_model_profiles(&updated, proxy_base_url, token_placeholder)
}

fn is_managed_grok_api_key(key: &str) -> bool {
    key == "cc-switch-tui-managed" || crate::proxy::types::is_proxy_placeholder(key)
}

fn profile_api_key(value: &toml_edit::Item) -> &str {
    value
        .as_table_like()
        .and_then(|table| table.get("api_key"))
        .and_then(toml_edit::Item::as_str)
        .unwrap_or("")
}

fn live_allowed_model_ids(text: &str) -> Option<Vec<String>> {
    let doc = text.parse::<toml::Value>().ok()?;
    let ids = doc
        .get("models")?
        .get("allowed_models")?
        .as_array()?
        .iter()
        .filter_map(|value| value.as_str().map(str::to_string))
        .filter(|id| !id.is_empty())
        .collect::<Vec<_>>();
    if ids.is_empty() {
        None
    } else {
        Some(ids)
    }
}

/// Point profiles this tool published at the local proxy. A user profile is
/// left alone even when its URL contains the Codex host or this proxy's prefix.
fn rewrite_managed_model_profiles(
    config_toml: &str,
    proxy_base_url: &str,
    token_placeholder: &str,
) -> Result<String, AppError> {
    let mut document = config_toml
        .parse::<toml_edit::DocumentMut>()
        .map_err(|error| {
            AppError::localized(
                "provider.grokbuild.config.invalid_toml",
                format!("Grok Build config.toml 格式错误: {error}"),
                format!("Invalid Grok Build config.toml: {error}"),
            )
        })?;
    let Some(table) = document
        .get_mut("model")
        .and_then(toml_edit::Item::as_table_like_mut)
    else {
        return Ok(document.to_string());
    };
    let names = table
        .iter()
        .map(|(name, _)| name.to_string())
        .collect::<Vec<_>>();
    for name in names {
        let managed = table.get(&name).is_some_and(|entry| {
            let api_key = profile_api_key(entry);
            is_managed_grok_api_key(api_key) || api_key == token_placeholder
        });
        if !managed {
            continue;
        }
        if let Some(entry) = table
            .get_mut(&name)
            .and_then(toml_edit::Item::as_table_like_mut)
        {
            entry.insert("base_url", toml_edit::value(proxy_base_url));
            entry.insert("api_key", toml_edit::value(token_placeholder));
            entry.insert("api_backend", toml_edit::value(DEFAULT_API_BACKEND));
        }
    }
    Ok(document.to_string())
}

/// Profile discovery does not depend on optional/native model fields.
pub(crate) fn selected_model_profile(text: &str) -> Option<String> {
    let doc = text.parse::<toml::Value>().ok()?;
    let name = doc.get("models")?.get("default")?.as_str()?;
    if name.trim().is_empty() || !doc.get("model")?.get(name)?.is_table() {
        return None;
    }
    Some(name.to_owned())
}

pub fn has_proxy_placeholder(config_toml: &str, token_placeholder: &str) -> bool {
    // Ownership belongs to the document, not to `models.default`: Grok's own
    // settings can rewrite the selected profile while the proxy tables remain.
    let Ok(doc) = config_toml.parse::<toml::Value>() else {
        return false;
    };
    doc.get("model")
        .and_then(toml::Value::as_table)
        .is_some_and(|models| {
            models.values().any(|table| {
                table
                    .get("api_key")
                    .and_then(toml::Value::as_str)
                    .is_some_and(|key| key == token_placeholder)
            })
        })
}

/// 读取 live `~/.grok/config.toml`，返回供应商 settings 快照。
///
/// 只做 TOML 语法校验：live 处于官方态（无自定义模型表）时同样需要能被
/// 读取，供切换回填与界面展示使用。需要"完整自定义模型配置"的导入路径
/// 由调用方自行叠加 `validate_config_toml`。
pub fn read_grok_live_settings() -> Result<Value, AppError> {
    let path = get_grok_config_path();
    if !path.exists() {
        return Err(AppError::localized(
            "grokbuild.config.missing",
            "Grok Build 配置文件不存在",
            "Grok Build configuration file not found",
        ));
    }
    let config = fs::read_to_string(&path).map_err(|error| AppError::io(&path, error))?;
    validate_config_toml_syntax(&config)?;
    Ok(json!({ "config": config }))
}

/// 把供应商快照写进 live `~/.grok/config.toml`。
///
/// 官方条目不注入自定义模型表：按快照原样写回（首次为空文件），
/// Grok CLI 回落到官方内置模型 + 自带 OAuth 登录；MCP 投影随后由
/// 切换流程重新补写。非官方供应商必须携带完整的自定义模型配置。
/// Project only routing fields. Global settings, MCP, and unrelated custom models
/// belong to Grok/the user and must never be replayed from a provider snapshot.
/// 在应用锁内构建补丁所需的全部静态输入：校验、选中 profile 与要写入的表。
/// 与 durable `Written` 状态相关的部分刻意留到 [`build_patch_under_lock`]。
#[derive(Clone)]
pub(crate) struct GrokPatchInputs {
    pub(crate) official: bool,
    /// Profiles to publish. A Codex subscription publishes one table per GPT model.
    pub(crate) profiles: Vec<(String, toml_edit::Item)>,
    pub(crate) default_profile: String,
    /// When set, Grok's picker is limited to these ids so built-in models stay hidden.
    pub(crate) allowed_models: Option<Vec<String>>,
    /// 首次写入时是否把 live 当前选中的表纳入清理记录。只用于从 live 自身
    /// 派生的写入（代理接管/恢复：原始内容保存在接管备份里）；普通切换不得
    /// 采用，否则用户手写且未入库的表会被删除且无处恢复。
    pub(crate) adopt_selected_on_first_write: bool,
}

impl GrokPatchInputs {
    pub(crate) fn of(provider: &Provider) -> Result<Self, AppError> {
        let text = provider
            .settings_config
            .get("config")
            .and_then(Value::as_str)
            .ok_or_else(|| {
                AppError::InvalidInput("Grok Build config must be a TOML string".into())
            })?;
        let official = is_native_official(provider);
        // Direct switches keep the stored template. The proxy rewrite expands
        // the peer catalog into the text it passes here. Expanding again would
        // make that expanded file the restore backup, and proxy disable would
        // put the catalog back.
        let text = text.to_string();
        if official {
            validate_config_toml_syntax(&text)?;
        } else {
            validate_config_toml(&text)?;
        }
        if official {
            return Ok(Self {
                official: true,
                profiles: Vec::new(),
                default_profile: String::new(),
                allowed_models: None,
                adopt_selected_on_first_write: false,
            });
        }
        let doc = text
            .parse::<toml_edit::DocumentMut>()
            .map_err(|e| AppError::Config(e.to_string()))?;
        let model = extract_model_config(&text)
            .ok_or_else(|| AppError::InvalidInput("Missing Grok model profile".into()))?;
        let allowed_models = doc
            .get("models")
            .and_then(|item| item.get("allowed_models"))
            .and_then(toml_edit::Item::as_array)
            .map(|array| {
                array
                    .iter()
                    .filter_map(toml_edit::Value::as_str)
                    .map(str::to_string)
                    .filter(|id| !id.is_empty())
                    .collect::<Vec<_>>()
            })
            .filter(|ids| !ids.is_empty());
        let mut profiles = Vec::new();
        if let Some(allowed) = &allowed_models {
            let allow = allowed
                .iter()
                .map(String::as_str)
                .collect::<std::collections::HashSet<_>>();
            if let Some(table) = doc.get("model").and_then(toml_edit::Item::as_table) {
                for (name, value) in table.iter() {
                    // Publish every allowlisted table the provider carries, so
                    // the picker never names an id without a backing table.
                    if !allow.contains(name) {
                        continue;
                    }
                    let is_profile = value.is_table()
                        || value.as_inline_table().is_some()
                        || value
                            .as_value()
                            .is_some_and(|item| item.as_inline_table().is_some());
                    if is_profile {
                        profiles.push((name.to_string(), value.clone()));
                    }
                }
            }
        }
        if !profiles.iter().any(|(name, _)| name == &model.profile) {
            // The selected profile is always published: without its table
            // `models.default` would point at nothing.
            profiles.push((model.profile.clone(), doc["model"][&model.profile].clone()));
        }
        // Keep the user's allowlist as written: ids without a table are Grok's
        // built-in models and stay selectable.
        Ok(Self {
            official: false,
            profiles,
            default_profile: model.profile,
            allowed_models,
            adopt_selected_on_first_write: false,
        })
    }
}

/// 以语义值比较两个模型表（忽略格式与注释差异）。
fn table_value(item: &toml_edit::Item) -> Option<toml::Value> {
    let mut doc = toml_edit::DocumentMut::new();
    doc["t"] = item.clone();
    toml::from_str::<toml::Value>(&doc.to_string())
        .ok()?
        .get("t")
        .cloned()
}

/// 构建 TOML 补丁。必须在持有 grokbuild 应用锁时调用：remove 列表来自
/// durable `Written` 记录（外加首写时对 live 选中表的采用），跨进程并发
/// 切换下晚到的一方必须在锁内重读，否则会互相覆盖清理记录。
pub(crate) fn build_patch_under_lock(
    inputs: &GrokPatchInputs,
) -> Result<
    (
        crate::live::patch::toml::TomlPatch,
        crate::mode::state::Written,
    ),
    AppError,
> {
    use crate::live::patch::{toml::TomlPatch, KeyPath};
    let store = crate::live::engine::DeviceStore::for_device();
    let previous = crate::mode::state::written(&store, "grokbuild")?;
    let first_write = previous.is_none();
    let previous_allowlist = previous
        .as_ref()
        .is_some_and(|written| written.catalog_allowlist);
    let mut remembered_allowlist = previous
        .as_ref()
        .and_then(|written| written.previous_allowed_models.clone());
    let previous_retained = previous
        .as_ref()
        .map(|written| written.retained_tables.clone())
        .unwrap_or_default();
    let mut tables = previous.map(|w| w.tables).unwrap_or_default();
    let path = get_grok_config_path();
    let live = if path.exists() {
        let live = fs::read_to_string(&path).map_err(|e| AppError::io(&path, e))?;
        validate_config_toml_syntax(&live)?;
        Some(live)
    } else {
        None
    };
    // On the first switch, adopt the selected live custom table for cleanup.
    // Later switches use the durable record, not models.default, which Grok may edit.
    if first_write && inputs.adopt_selected_on_first_write {
        if let Some(profile) = live.as_deref().and_then(selected_model_profile) {
            // A same-named user table must hit the collision check below.
            // Adopting it first would skip that check, overwrite the body,
            // and delete it when leaving the route. Our own tables are
            // recognized by the managed placeholder key or an identical body,
            // including the direct-switch table of the Codex card.
            let live_table = live.as_deref().and_then(|text| {
                text.parse::<toml_edit::DocumentMut>()
                    .ok()
                    .and_then(|doc| doc.get("model")?.get(&profile).cloned())
            });
            let same_body = live_table.as_ref().is_some_and(|existing| {
                inputs.profiles.iter().any(|(name, table)| {
                    name == &profile && table_value(existing) == table_value(table)
                })
            });
            let managed_key = live_table
                .as_ref()
                .is_some_and(|existing| is_managed_grok_api_key(profile_api_key(existing)));
            if inputs.profiles.is_empty() || same_body || managed_key {
                tables.push(profile);
            }
        }
    }
    // 不覆盖用户自己写的同名模型表：它不在 Written 记录里，覆盖后下次切换
    // 还会被当作 CC-Switch 的表删除。内容完全相同则视为同一份配置。
    if !inputs.official {
        let live_doc = live
            .as_deref()
            .and_then(|text| text.parse::<toml_edit::DocumentMut>().ok());
        for (profile, model_table) in &inputs.profiles {
            if tables.contains(profile) {
                continue;
            }
            if let Some(existing) = live_doc
                .as_ref()
                .and_then(|doc| doc.get("model")?.get(profile).cloned())
            {
                if table_value(&existing) != table_value(model_table) {
                    return Err(AppError::localized(
                        "provider.grokbuild.profile.collision",
                        format!(
                            "~/.grok/config.toml 中已有用户定义的模型表 \"{profile}\"，为避免覆盖已停止切换；请为该供应商换一个配置名，或重命名/删除该文件中的同名模型表"
                        ),
                        format!(
                            "~/.grok/config.toml already has a user-defined model table \"{profile}\"; switching stopped to avoid overwriting it. Rename this provider's profile, or rename or remove that table in ~/.grok/config.toml"
                        ),
                    ));
                }
            }
        }
    }
    if inputs.allowed_models.is_some() && !previous_allowlist {
        if let Some(existing) = live.as_deref().and_then(live_allowed_model_ids) {
            remembered_allowlist = Some(existing);
        }
    }
    let mut patch = TomlPatch::default();
    patch.remove.push(KeyPath::new(&["models", "default"]));
    if previous_allowlist || inputs.allowed_models.is_some() {
        patch
            .remove
            .push(KeyPath::new(&["models", "allowed_models"]));
    }
    patch
        .remove
        .extend(tables.iter().map(|name| KeyPath::new(&["model", name])));
    let mut written = crate::mode::state::Written::default();
    if !inputs.official {
        patch.set.push((
            KeyPath::new(&["models", "default"]),
            toml_edit::value(&inputs.default_profile),
        ));
        for (profile, model_table) in &inputs.profiles {
            patch
                .set
                .push((KeyPath::new(&["model", profile]), model_table.clone()));
            written.tables.push(profile.clone());
        }
        if let Some(allowed) = &inputs.allowed_models {
            let mut array = toml_edit::Array::new();
            for id in allowed {
                array.push(id.as_str());
            }
            patch.set.push((
                KeyPath::new(&["models", "allowed_models"]),
                toml_edit::value(array),
            ));
            written.catalog_allowlist = true;
            written.previous_allowed_models = remembered_allowlist.clone();
        }
    }
    // Keep pre-catalog ownership until disable. A later Official, ordinary, or
    // repeated catalog write must not drop it, or the restored profile
    // shadows a built-in model.
    written.retained_tables = previous_retained;
    if inputs.allowed_models.is_some() && !previous_allowlist {
        for name in &tables {
            if !written.retained_tables.contains(name) {
                written.retained_tables.push(name.clone());
            }
        }
    }
    if inputs.allowed_models.is_none() && previous_allowlist {
        // Leaving the catalog for another provider: the catalog allowlist is
        // removed so that provider's own models stay selectable. The user's
        // pre-catalog list stays with this route until disable puts it back,
        // even when a hot switch replaced the restore point with a card that
        // has no allowlist.
        if let Some(allowed) = remembered_allowlist.filter(|ids| !ids.is_empty()) {
            written.catalog_allowlist = true;
            written.previous_allowed_models = Some(allowed);
        }
    }
    // A remove followed by set on the same key would lose comments/position.
    patch
        .remove
        .retain(|key| !patch.set.iter().any(|(target, _)| target == key));
    Ok((patch, written))
}

/// Put the pre-proxy document back as a file, not as a new publish.
/// The publisher would treat the user's selected table and allowlist as
/// ones this tool owns, then delete or replace them on the next switch.
///
/// Only the model routing sections are merged into the live document. A hot
/// switch replaces the enable-time restore point with the selected provider's
/// card, which carries model tables alone; writing that card as the whole file
/// would drop the user's globals and MCP servers.
pub(crate) fn restore_grok_live_document(settings: &Value) -> Result<(), AppError> {
    let _file_guard = lock_grok_config()?;
    let restored_text = settings
        .get("config")
        .and_then(Value::as_str)
        .ok_or_else(|| {
            AppError::localized(
                "provider.grokbuild.config.missing",
                "Grok Build 配置缺少 config 字段",
                "Grok Build configuration is missing the config field",
            )
        })?;
    validate_config_toml_syntax(restored_text)?;
    let path = get_grok_config_path();
    let store = crate::live::engine::DeviceStore::for_device();
    let written_state = crate::mode::state::written(&store, "grokbuild")?;
    let owned = written_state
        .as_ref()
        .map(|written| written.tables.clone())
        .unwrap_or_default();
    let remembered_allowlist = written_state
        .and_then(|written| written.previous_allowed_models)
        .unwrap_or_default();
    let merged = match fs::read_to_string(&path) {
        Ok(live) => {
            validate_config_toml_syntax(&live)?;
            merge_restored_model_sections(
                &path,
                &live,
                restored_text,
                &owned,
                &remembered_allowlist,
            )?
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => restored_text.to_string(),
        Err(error) => return Err(AppError::io(&path, error)),
    };
    crate::config::atomic_write_private(&path, merged.as_bytes())?;
    let restored_names = model_table_names(restored_text);
    crate::mode::state::update(&store, |live| {
        let Some(app) = live.apps.get_mut("grokbuild") else {
            return;
        };
        let Some(written) = app.written.as_mut() else {
            return;
        };
        // Drop catalog peers that are not in the pre-proxy file. Keep a table
        // this tool already owned when that table is still in the restored
        // document, so a later official switch can remove it.
        written
            .tables
            .retain(|name| restored_names.iter().any(|kept| kept == name));
        for name in written.retained_tables.drain(..) {
            if restored_names.iter().any(|kept| kept == &name) && !written.tables.contains(&name) {
                written.tables.push(name);
            }
        }
        written.catalog_allowlist = false;
        written.previous_allowed_models = None;
        if written.tables.is_empty() && written.extra.is_empty() {
            app.written = None;
        }
    })
}

fn model_table_names(config_toml: &str) -> Vec<String> {
    let Ok(doc) = config_toml.parse::<toml_edit::DocumentMut>() else {
        return Vec::new();
    };
    doc.get("model")
        .and_then(toml_edit::Item::as_table)
        .map(|table| table.iter().map(|(name, _)| name.to_string()).collect())
        .unwrap_or_default()
}

/// Replace the routing sections of the live document with the restored ones.
/// Every other table (`[ui]`, `[mcp_servers]`, unrelated model tables) stays as
/// the client currently holds it.
fn merge_restored_model_sections(
    path: &std::path::Path,
    live: &str,
    restored: &str,
    owned: &[String],
    remembered_allowlist: &[String],
) -> Result<String, AppError> {
    use crate::live::patch::{toml::TomlPatch, KeyPath};
    let mut doc = live
        .parse::<toml_edit::DocumentMut>()
        .map_err(|error| AppError::Config(error.to_string()))?;
    let restored_doc = restored
        .parse::<toml_edit::DocumentMut>()
        .map_err(|error| AppError::Config(error.to_string()))?;
    let mut patch = TomlPatch::default();
    patch.remove.push(KeyPath::new(&["models", "default"]));
    patch
        .remove
        .push(KeyPath::new(&["models", "allowed_models"]));
    patch
        .remove
        .extend(owned.iter().map(|name| KeyPath::new(&["model", name])));
    // A table carrying the managed placeholder is this tool's own write even
    // when the durable record was lost.
    let managed: Vec<String> = doc
        .get("model")
        .and_then(toml_edit::Item::as_table)
        .map(|table| {
            table
                .iter()
                .filter(|(_, item)| is_managed_grok_api_key(profile_api_key(item)))
                .map(|(name, _)| name.to_string())
                .collect()
        })
        .unwrap_or_default();
    patch
        .remove
        .extend(managed.iter().map(|name| KeyPath::new(&["model", name])));
    let restored_models = restored_doc
        .get("models")
        .and_then(toml_edit::Item::as_table);
    if let Some(default) = restored_models.and_then(|table| table.get("default")) {
        patch
            .set
            .push((KeyPath::new(&["models", "default"]), default.clone()));
    }
    if let Some(allowed) = restored_models.and_then(|table| table.get("allowed_models")) {
        patch
            .set
            .push((KeyPath::new(&["models", "allowed_models"]), allowed.clone()));
    } else if !remembered_allowlist.is_empty() {
        // A hot switch replaced the restore point with a provider card that
        // carries no picker list. Put the user's pre-catalog list back and add
        // the restored card's peers, so none of them is hidden by that list.
        let mut ids: Vec<&str> = remembered_allowlist.iter().map(String::as_str).collect();
        if let Some(models) = restored_doc
            .get("model")
            .and_then(toml_edit::Item::as_table)
        {
            for name in models.iter().map(|(name, _)| name) {
                if !ids.contains(&name) {
                    ids.push(name);
                }
            }
        }
        let mut array = toml_edit::Array::new();
        for id in ids {
            array.push(id);
        }
        patch.set.push((
            KeyPath::new(&["models", "allowed_models"]),
            toml_edit::value(array),
        ));
    }
    if let Some(models) = restored_doc
        .get("model")
        .and_then(toml_edit::Item::as_table)
    {
        for (name, table) in models.iter() {
            patch
                .set
                .push((KeyPath::new(&["model", name]), table.clone()));
        }
    }
    // A restore point captured before takeover is the whole document; restore a
    // section only when the live file lost it (for example an interrupted
    // publish). Existing sections hold the user's latest edits and stay.
    for (section, item) in restored_doc.as_table().iter() {
        if section == "models" || section == "model" || doc.get(section).is_some() {
            continue;
        }
        patch.set.push((KeyPath::new(&[section]), item.clone()));
    }
    patch
        .apply_to(path, &mut doc)
        .map_err(|error| AppError::Config(error.to_string()))?;
    // The routing sections become remarks of an unfinished publish when the
    // restore point has no models at all; an empty header is not part of it.
    for section in ["models", "model"] {
        let empty = doc
            .get(section)
            .and_then(toml_edit::Item::as_table)
            .is_some_and(|table| table.iter().next().is_none());
        if empty {
            doc.as_table_mut().remove(section);
        }
    }
    Ok(doc.to_string())
}

/// 原样写 live 文件的底层入口，与 `read_grok_live_settings` 对应（仅语法校验）。
///
/// 代理接管的备份/恢复也走这里：官方态 live（无自定义模型表）必须可以
/// 原样写回。完整形状校验由 `write_grok_provider_live` 的非官方分支负责。
pub fn write_grok_live_settings(settings: &Value) -> Result<(), AppError> {
    let config = settings
        .get("config")
        .and_then(Value::as_str)
        .ok_or_else(|| {
            AppError::localized(
                "provider.grokbuild.config.missing",
                "Grok Build 配置缺少 config 字段",
                "Grok Build configuration is missing the config field",
            )
        })?;
    validate_config_toml_syntax(config)?;
    crate::config::write_text_file(&get_grok_config_path(), config)
}

pub(crate) fn lock_grok_config() -> Result<fs::File, AppError> {
    use crate::live::engine::DeviceStore;
    let store_root = DeviceStore::for_device();
    let path = store_root.file("grokbuild-write.lock");
    if let Some(parent) = path.parent() {
        crate::config::create_managed_config_dir_all(parent)?;
    }
    let file_guard = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(&path)
        .map_err(|error| AppError::io(&path, error))?;
    file_guard
        .lock()
        .map_err(|error| AppError::io(&path, error))?;
    Ok(file_guard)
}

pub(crate) fn apply_provider_patch(
    inputs: &GrokPatchInputs,
    db_target: Option<(&crate::Database, Option<&str>)>,
) -> Result<(), AppError> {
    use crate::live::engine::{lock_app, DeviceStore, LiveFile};
    use crate::mode::{
        operation,
        state::{self, PendingTarget},
    };
    let _file_guard = lock_grok_config()?;
    if let Some((db, pointer)) = db_target {
        // AppWrite::begin 持锁并先补完上次未完成操作；补丁必须在锁内构建。
        let write = operation::AppWrite::begin(db, "grokbuild")?;
        let (patch, written) = build_patch_under_lock(inputs)?;
        let target = PendingTarget {
            pointer: pointer.map(str::to_owned),
            written: Some(written),
            ..Default::default()
        };
        let changes = [operation::FileChange {
            file: LiveFile::private(get_grok_config_path()),
            patch: &patch,
        }];
        write.run("switch", &changes, target)?;
    } else {
        let store = DeviceStore::for_device();
        let guard = lock_app("grokbuild");
        let commit = |target: &PendingTarget| {
            if target.pointer.is_some() {
                return Err(AppError::Config(
                    "An unfinished Grok switch requires startup recovery".into(),
                ));
            }
            state::update(&store, |live| {
                live.apps.entry("grokbuild".into()).or_default().written = target.written.clone();
            })
        };
        operation::recover_before_write(&store, &guard, &commit)?;
        let (patch, written) = build_patch_under_lock(inputs)?;
        let target = PendingTarget {
            written: Some(written),
            ..Default::default()
        };
        let changes = [operation::FileChange {
            file: LiveFile::private(get_grok_config_path()),
            patch: &patch,
        }];
        operation::run(&store, &guard, "apply", &changes, target, &commit)?;
    }
    Ok(())
}

pub fn write_grok_provider_live(provider: &Provider) -> Result<(), AppError> {
    let inputs = GrokPatchInputs::of(provider)?;
    apply_provider_patch(&inputs, None)
}

/// 代理接管/恢复专用：写入由 live 自身派生的快照，首次写入时采用当前选中表
/// （其原始内容已在接管备份中，恢复时会写回）。
pub(crate) fn write_grok_live_snapshot(provider: &Provider) -> Result<(), AppError> {
    let mut inputs = GrokPatchInputs::of(provider)?;
    inputs.adopt_selected_on_first_write = true;
    apply_provider_patch(&inputs, None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serial_test::serial;
    use tempfile::TempDir;

    fn expand_stored_codex_catalog(provider: &mut Provider) {
        let text = provider.settings_config["config"].as_str().unwrap();
        if let Some(expanded) = crate::provider_preset_models::expand_grok_codex_config(text) {
            provider.settings_config["config"] = json!(expanded);
        }
    }

    fn valid_config() -> &'static str {
        r#"[models]
default = "grok-4.5"

[model."grok-4.5"]
model = "grok-4.5"
base_url = "https://example.com/v1"
name = "Example"
api_key = "secret"
api_backend = "responses"
context_window = 500000
"#
    }

    fn valid_env_key_config() -> &'static str {
        r#"[models]
default = "grok-env"

[model."grok-env"]
model = "grok-4.5"
base_url = "https://example.com/v1"
name = "Example Env"
env_key = "GROK_TEST_API_KEY"
api_backend = "responses"
context_window = 500000
"#
    }

    #[test]
    fn sweep_grok_recovers_before_profile_collision_check() {
        let temp = TempDir::new().unwrap();
        let _env = crate::test_support::TestEnvGuard::isolated(temp.path());
        let make = |name: &str| {
            Provider::with_id(
                name.into(),
                name.into(),
                json!({"config": valid_config().replace("grok-4.5", name)}),
                None,
            )
        };
        write_grok_provider_live(&make("a")).unwrap();
        crate::mode::operation::failpoint::crash_at(Some("published:0"));
        let interrupted = write_grok_provider_live(&make("b"));
        crate::mode::operation::failpoint::crash_at(None);
        assert!(interrupted.is_err());
        assert!(crate::mode::operation::has_pending("grokbuild"));
        let mut changed = make("b");
        changed.settings_config["config"] = changed.settings_config["config"]
            .as_str()
            .unwrap()
            .replace("secret", "rotated-secret")
            .into();
        write_grok_provider_live(&changed).expect_err("settled recovery asks caller to retry");
        assert!(
            !crate::mode::operation::has_pending("grokbuild"),
            "collision validation blocked recovery"
        );
        write_grok_provider_live(&changed).unwrap();
        let text = fs::read_to_string(get_grok_config_path()).unwrap();
        assert!(text.contains("rotated-secret"));
        let doc: toml::Value = text.parse().unwrap();
        assert!(doc["model"].get("a").is_none());
    }

    #[test]
    fn grok_official_proxy_restore_preserves_native_auth_and_user_configuration() {
        let temp = TempDir::new().unwrap();
        let _env = crate::test_support::TestEnvGuard::isolated(temp.path());
        fs::create_dir_all(get_grok_config_dir()).unwrap();
        let native = b"native-grok-credentials-not-managed-by-switch";
        fs::write(get_grok_config_dir().join("auth.json"), native).unwrap();
        let original = "# native settings\n[ui]\ncompact_mode = true\n[models]\nweb_search = \"user-search-model\"\n[model.\"grok-4.7\"]\nmodel = \"user-model\"\n[mcp_servers.echo]\ncommand = \"echo\"\n";
        fs::write(get_grok_config_path(), original).unwrap();
        let settings = official_proxy_settings(
            original,
            "http://127.0.0.1:15824/grokbuild/v1",
            "PROXY_MANAGED",
        )
        .unwrap();
        let profile = selected_model_profile(settings["config"].as_str().unwrap()).unwrap();
        let routed = Provider::with_id("live-only".into(), "Proxy".into(), settings, None);
        write_grok_provider_live(&routed).unwrap();
        let live: toml::Value = fs::read_to_string(get_grok_config_path())
            .unwrap()
            .parse()
            .unwrap();
        assert_eq!(
            live["model"][&profile]["api_key"].as_str(),
            Some("PROXY_MANAGED")
        );
        assert_eq!(
            live["model"]["grok-4.7"]["model"].as_str(),
            Some("user-model")
        );
        assert_eq!(
            live["model"][&profile]["supports_backend_search"].as_bool(),
            Some(true)
        );
        assert_eq!(
            live["models"]["web_search"].as_str(),
            Some("user-search-model")
        );
        assert_eq!(
            live["mcp_servers"]["echo"]["command"].as_str(),
            Some("echo")
        );
        let mut official = Provider::with_id(
            "grokbuild-official".into(),
            "Grok Official".into(),
            json!({"config":""}),
            None,
        );
        official.category = Some("official".into());
        write_grok_provider_live(&official).unwrap();
        let text = fs::read_to_string(get_grok_config_path()).unwrap();
        let restored: toml::Value = text.parse().unwrap();
        assert!(!text.contains("PROXY_MANAGED"));
        assert!(restored["model"].get(&profile).is_none());
        assert_eq!(
            restored["model"]["grok-4.7"]["model"].as_str(),
            Some("user-model")
        );
        assert_eq!(
            restored["mcp_servers"]["echo"]["command"].as_str(),
            Some("echo")
        );
        assert_eq!(restored["ui"]["compact_mode"].as_bool(), Some(true));
        assert_eq!(
            restored["models"]["web_search"].as_str(),
            Some("user-search-model")
        );
        assert_eq!(
            fs::read(get_grok_config_dir().join("auth.json")).unwrap(),
            native
        );
    }

    #[test]
    fn official_proxy_profile_does_not_overwrite_user_model_tables() {
        let live = "[model.\"grok-4.7\"]\nmodel = \"user-model\"\n[model.cc-switch-tui-grok-official]\nmodel = \"also-user\"\n";
        let settings =
            official_proxy_settings(live, "http://127.0.0.1:15824/grokbuild/v1", "PROXY_MANAGED")
                .unwrap();
        let text = settings["config"].as_str().unwrap();
        let profile = selected_model_profile(text).unwrap();
        assert_eq!(profile, "cc-switch-tui-grok-official-2");
        let doc: toml::Value = text.parse().unwrap();
        assert_eq!(doc["model"][&profile]["model"].as_str(), Some("grok-4.7"));
        assert_eq!(
            official_proxy_settings(text, "http://127.0.0.1:15824/grokbuild/v1", "PROXY_MANAGED")
                .unwrap()["config"],
            text
        );
    }

    #[test]
    fn grok_backend_validation_follows_language_without_changing_backend_tokens() {
        use crate::i18n::{use_test_language, Language};
        for (language, invalid_label, backend_label) in [
            (Language::English, "invalid API format", "must be"),
            (Language::Chinese, "无效的 API 格式", "必须是"),
        ] {
            let _language = use_test_language(language);
            let error = normalize_api_backend("unrecognized-backend")
                .unwrap_err()
                .to_string();
            assert!(error.contains(invalid_label), "{error}");
            assert!(error.contains("unrecognized-backend"));
            assert!(
                error.contains("responses") && error.contains("chat") && error.contains("messages")
            );
            let invalid = valid_config().replace(
                "api_backend = \"responses\"",
                "api_backend = \"unrecognized-backend\"",
            );
            let error = validate_config_toml(&invalid).unwrap_err().to_string();
            assert!(error.contains(backend_label), "{error}");
            assert!(
                error.contains("responses")
                    && error.contains("chat_completions")
                    && error.contains("messages")
            );
            assert_eq!(
                normalize_api_backend("OPENAI_CHAT").unwrap(),
                "chat_completions"
            );
        }
    }

    #[test]
    fn validates_expected_config_shape() {
        validate_config_toml(valid_config()).expect("valid Grok Build config");
        validate_config_toml(valid_env_key_config()).expect("valid env_key configuration");
    }

    #[test]
    fn syntax_validation_accepts_official_snapshots() {
        validate_config_toml_syntax("").expect("empty official snapshot");
        validate_config_toml_syntax("[mcp_servers.echo]\ncommand = \"echo\"\n")
            .expect("official-mode config without model tables");
        assert!(validate_config_toml_syntax("not = [valid").is_err());
    }

    #[test]
    fn official_live_config_detection() {
        // 官方态：完全没有自定义模型痕迹
        assert!(is_official_live_config(""));
        assert!(is_official_live_config("  \n# comment only\n"));
        assert!(is_official_live_config(
            "[mcp_servers.echo]\ncommand = \"echo\"\n"
        ));

        // 出现过任一自定义键（哪怕残缺）都不是官方态，交给强校验报错
        assert!(!is_official_live_config(valid_config()));
        assert!(!is_official_live_config("[models]\ndefault = \"x\"\n"));
        assert!(!is_official_live_config("[model.x]\nmodel = \"x\"\n"));

        // 语法不合法不是官方态
        assert!(!is_official_live_config("not = [valid"));
    }

    #[test]
    fn proxy_placeholder_scan_ignores_the_selected_profile() {
        let config = r#"[models]
default = "grok-4.5"
allowed_models = ["relay"]

[model."relay"]
model = "relay"
base_url = "http://127.0.0.1:15824/grokbuild/v1"
name = "Relay"
api_key = "PROXY_MANAGED_CC_SWITCH_TUI"
api_backend = "responses"
context_window = 500000
"#;
        // The client can rewrite models.default while routed; ownership is the
        // document's placeholder tables, not the selected profile.
        assert!(has_proxy_placeholder(config, "PROXY_MANAGED_CC_SWITCH_TUI"));
        assert!(!has_proxy_placeholder(config, "OTHER_PLACEHOLDER"));
    }

    #[test]
    fn managed_codex_cards_are_not_native_grok_official() {
        let mut provider = Provider::with_id("p".into(), "P".into(), json!({"config": ""}), None);
        provider.category = Some("official".into());
        assert!(is_native_official(&provider));

        provider.meta = Some(crate::provider::ProviderMeta {
            provider_type: Some("codex_oauth".into()),
            ..Default::default()
        });
        assert!(!is_native_official(&provider));
        // Native xAI sign-in stays Grok Official.
        provider.meta = Some(crate::provider::ProviderMeta {
            provider_type: Some("xai_oauth".into()),
            ..Default::default()
        });
        assert!(is_native_official(&provider));
    }

    #[test]
    fn rejects_missing_selected_model_table() {
        let error = validate_config_toml("[models]\ndefault = \"grok-4.5\"\n")
            .expect_err("missing model table should fail");
        assert!(error.to_string().contains("model"));
    }

    #[test]
    fn rejects_config_without_api_key_or_env_key() {
        let config = valid_config().replace("api_key = \"secret\"\n", "");
        let error = validate_config_toml(&config).expect_err("credentials should be required");
        assert!(error.to_string().contains("api_key"));
        assert!(error.to_string().contains("env_key"));
    }

    #[test]
    fn extracts_selected_model_and_updates_takeover_fields() {
        let selected = extract_model_config(valid_config()).expect("selected model");
        assert_eq!(selected.profile, "grok-4.5");
        assert_eq!(selected.model, "grok-4.5");
        assert_eq!(selected.base_url, "https://example.com/v1");

        let updated = apply_proxy_takeover(
            valid_config(),
            "http://127.0.0.1:15821/grokbuild/v1",
            "PROXY_MANAGED",
        )
        .expect("takeover config");
        let selected = extract_model_config(&updated).expect("updated selected model");
        assert_eq!(selected.base_url, "http://127.0.0.1:15821/grokbuild/v1");
        assert_eq!(selected.api_key.as_deref(), Some("PROXY_MANAGED"));
        assert!(has_proxy_placeholder(&updated, "PROXY_MANAGED"));
    }

    #[test]
    #[serial]
    fn direct_codex_switch_keeps_the_template_and_the_user_allowlist() {
        let home = tempfile::tempdir().unwrap();
        let _env = crate::test_support::TestEnvGuard::isolated(home.path());
        let codex = home.path().join(".codex");
        std::fs::create_dir_all(&codex).unwrap();
        std::fs::write(
            codex.join("models_cache.json"),
            r#"{"models":[
                {"slug":"gpt-5.6-sol","display_name":"GPT-5.6 Sol","context_window":272000,"visibility":"list"},
                {"slug":"gpt-5.6-luna","display_name":"GPT-5.6 Luna","context_window":272000,"visibility":"list"}
            ]}"#,
        )
        .unwrap();
        std::fs::create_dir_all(home.path().join(".grok")).unwrap();
        fs::write(
            get_grok_config_path(),
            "[models]\ndefault = \"mine\"\nallowed_models = [\"mine\"]\n\n[model.\"mine\"]\nmodel = \"mine\"\nbase_url = \"https://example.com/v1\"\nname = \"Mine\"\napi_key = \"user-secret\"\napi_backend = \"responses\"\ncontext_window = 1000\n",
        )
        .unwrap();
        let mut provider = Provider::with_id(
            "codex".into(),
            "Codex".into(),
            crate::provider_preset_models::cross_subscription_settings(
                &crate::app_config::AppType::GrokBuild,
                true,
            ),
            None,
        );
        provider.meta = Some(crate::provider::ProviderMeta {
            provider_type: Some("codex_oauth".into()),
            ..Default::default()
        });
        write_grok_provider_live(&provider).unwrap();
        let live: toml::Value = fs::read_to_string(get_grok_config_path())
            .unwrap()
            .parse()
            .unwrap();
        assert!(live["model"].get("gpt-5.6-luna").is_none());
        assert_eq!(
            live["model"]["mine"]["api_key"].as_str(),
            Some("user-secret")
        );
        let allowed = live["models"]["allowed_models"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|value| value.as_str())
            .collect::<Vec<_>>();
        assert_eq!(allowed, ["mine"]);
    }

    #[test]
    #[serial]
    fn provider_allowlist_publishes_every_named_table() {
        let home = tempfile::tempdir().unwrap();
        let _env = crate::test_support::TestEnvGuard::isolated(home.path());
        std::fs::create_dir_all(get_grok_config_dir()).unwrap();
        let config = r#"
[models]
default = "a"
allowed_models = ["a", "b"]

[model."a"]
model = "a"
base_url = "https://api.example.com/v1"
name = "A"
api_key = "user-a"
api_backend = "responses"
context_window = 1000

[model."b"]
model = "b"
base_url = "https://api.example.com/v1"
name = "B"
api_key = "user-b"
api_backend = "responses"
context_window = 1000
"#;
        let provider = Provider::with_id(
            "multi".into(),
            "Multi".into(),
            json!({"config": config}),
            None,
        );
        write_grok_provider_live(&provider).unwrap();

        let live: toml::Value = fs::read_to_string(get_grok_config_path())
            .unwrap()
            .parse()
            .unwrap();
        assert_eq!(live["model"]["a"]["name"].as_str(), Some("A"));
        assert_eq!(live["model"]["b"]["name"].as_str(), Some("B"));
        let allowed = live["models"]["allowed_models"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|value| value.as_str())
            .collect::<Vec<_>>();
        assert_eq!(allowed, ["a", "b"]);
    }

    #[test]
    fn provider_allowlist_keeps_builtin_ids_without_tables() {
        let config = r#"
[models]
default = "relay"
allowed_models = ["grok-4.5", "relay"]

[model."relay"]
model = "relay"
base_url = "https://api.example.com/v1"
name = "Relay"
api_key = "user-relay"
api_backend = "responses"
context_window = 500000
"#;
        let provider = Provider::with_id(
            "relay".into(),
            "Relay".into(),
            json!({"config": config}),
            None,
        );
        let inputs = GrokPatchInputs::of(&provider).expect("valid mixed allowlist");
        assert_eq!(
            inputs.allowed_models,
            Some(vec!["grok-4.5".to_string(), "relay".to_string()])
        );
    }

    #[test]
    #[serial]
    fn catalog_publish_remembers_a_profile_the_backup_still_contains() {
        let temp = TempDir::new().unwrap();
        let _env = crate::test_support::TestEnvGuard::isolated(temp.path());
        let codex = temp.path().join(".codex");
        std::fs::create_dir_all(&codex).unwrap();
        std::fs::write(
            codex.join("models_cache.json"),
            r#"{"models":[{"slug":"gpt-5.6-sol","display_name":"GPT-5.6 Sol","context_window":272000,"visibility":"list"}]}"#,
        )
        .unwrap();
        std::fs::create_dir_all(get_grok_config_dir()).unwrap();
        let original = format!(
            "{}\n[model.\"mine\"]\nmodel = \"mine\"\nbase_url = \"https://example.com/v1\"\nname = \"Mine\"\napi_key = \"user-secret\"\napi_backend = \"responses\"\ncontext_window = 1000\n",
            valid_config()
        );
        fs::write(get_grok_config_path(), &original).unwrap();
        let owned = Provider::with_id(
            "third".into(),
            "Third".into(),
            json!({"config": valid_config()}),
            None,
        );
        write_grok_provider_live(&owned).unwrap();
        let mut catalog = Provider::with_id(
            "codex".into(),
            "Codex".into(),
            crate::provider_preset_models::cross_subscription_settings(
                &crate::app_config::AppType::GrokBuild,
                true,
            ),
            None,
        );
        catalog.meta = Some(crate::provider::ProviderMeta {
            provider_type: Some("codex_oauth".into()),
            ..Default::default()
        });
        expand_stored_codex_catalog(&mut catalog);
        write_grok_provider_live(&catalog).unwrap();
        let mut ordinary = Provider::with_id(
            "plain".into(),
            "Plain".into(),
            json!({"config": "[models]\ndefault = \"plain\"\n\n[model.\"plain\"]\nmodel = \"plain\"\nbase_url = \"https://example.com/v1\"\nname = \"Plain\"\napi_key = \"plain-secret\"\napi_backend = \"responses\"\ncontext_window = 1000\n"}),
            None,
        );
        ordinary.category = None;
        write_grok_provider_live(&ordinary).unwrap();
        write_grok_provider_live(&catalog).unwrap();
        restore_grok_live_document(&json!({"config": original})).unwrap();
        let mut official = Provider::with_id(
            "grokbuild-official".into(),
            "Official".into(),
            json!({"config": ""}),
            None,
        );
        official.category = Some("official".into());
        write_grok_provider_live(&official).unwrap();
        let live = fs::read_to_string(get_grok_config_path()).unwrap();
        assert!(
            !live.contains("[model.\"grok-4.5\"]") && !live.contains("model = \"grok-4.5\""),
            "{live}"
        );
        assert!(live.contains("user-secret"), "{live}");
    }

    #[test]
    #[serial]
    fn proxy_takeover_replaces_the_direct_switch_table_with_a_catalog_peer() {
        let home = tempfile::tempdir().unwrap();
        let _env = crate::test_support::TestEnvGuard::isolated(home.path());
        let codex = home.path().join(".codex");
        std::fs::create_dir_all(&codex).unwrap();
        std::fs::write(
            codex.join("models_cache.json"),
            r#"{"models":[
                {"slug":"gpt-6.2-sol","display_name":"GPT-6.2-Sol","context_window":500000,"visibility":"list"}
            ]}"#,
        )
        .unwrap();
        std::fs::create_dir_all(get_grok_config_dir()).unwrap();
        let mut provider = Provider::with_id(
            "codex".into(),
            "Codex".into(),
            crate::provider_preset_models::cross_subscription_settings(
                &crate::app_config::AppType::GrokBuild,
                true,
            ),
            None,
        );
        provider.meta = Some(crate::provider::ProviderMeta {
            provider_type: Some("codex_oauth".into()),
            ..Default::default()
        });
        // Direct switch writes the card table; the proxy then publishes the
        // same id with the local proxy URL and placeholder key.
        write_grok_provider_live(&provider).unwrap();
        let card = std::fs::read_to_string(get_grok_config_path()).unwrap();
        let mut taken = provider.clone();
        // Production order: expand the card into catalog peers first, then let
        // the takeover point every managed peer at the local proxy.
        taken.settings_config["config"] = json!(
            crate::provider_preset_models::expand_grok_codex_config(&card)
                .expect("expand the direct card")
        );
        let rewritten = apply_proxy_takeover(
            taken.settings_config["config"].as_str().unwrap(),
            "http://127.0.0.1:15824/grokbuild/v1",
            "PROXY_MANAGED_CC_SWITCH_TUI",
        )
        .unwrap();
        taken.settings_config["config"] = json!(rewritten);
        write_grok_live_snapshot(&taken).expect("managed card table is ours");
        let live: toml::Value = fs::read_to_string(get_grok_config_path())
            .unwrap()
            .parse()
            .unwrap();
        assert_eq!(
            live["model"]["gpt-6.2-sol"]["base_url"].as_str(),
            Some("http://127.0.0.1:15824/grokbuild/v1")
        );
        assert_eq!(
            live["model"]["gpt-6.2-sol"]["api_key"].as_str(),
            Some("PROXY_MANAGED_CC_SWITCH_TUI")
        );
    }

    #[test]
    #[serial]
    fn restore_restores_missing_sections_and_keeps_live_edits() {
        let home = tempfile::tempdir().unwrap();
        let _env = crate::test_support::TestEnvGuard::isolated(home.path());
        std::fs::create_dir_all(get_grok_config_dir()).unwrap();
        let original = r#"[ui]
compact_mode = true

[mcp_servers.echo]
command = "echo"

[models]
default = "mine"

[model."mine"]
model = "mine"
base_url = "https://example.com/v1"
name = "Mine"
api_key = "user-secret"
api_backend = "responses"
context_window = 1000
"#;
        fs::write(get_grok_config_path(), original).unwrap();

        // Takeover publishes an account catalog table; the client keeps `[ui]`
        // and `[mcp_servers]`, and the user flips a global while routed.
        let catalog = Provider::with_id(
            "catalog".into(),
            "Catalog".into(),
            json!({"config": "[models]\ndefault = \"gpt-6.2-sol\"\n\n[model.\"gpt-6.2-sol\"]\nmodel = \"gpt-6.2-sol\"\nbase_url = \"https://example.com/v1\"\nname = \"Sol\"\napi_key = \"cc-switch-tui-managed\"\napi_backend = \"responses\"\ncontext_window = 1000\n"}),
            None,
        );
        write_grok_provider_live(&catalog).unwrap();
        // The client drops a section and the user flips a global while routed.
        let mut doc = fs::read_to_string(get_grok_config_path())
            .unwrap()
            .parse::<toml_edit::DocumentMut>()
            .unwrap();
        doc.as_table_mut().remove("mcp_servers");
        doc["ui"]["compact_mode"] = toml_edit::value(false);
        fs::write(get_grok_config_path(), doc.to_string()).unwrap();

        restore_grok_live_document(&json!({ "config": original })).unwrap();

        let live: toml::Value = fs::read_to_string(get_grok_config_path())
            .unwrap()
            .parse()
            .unwrap();
        assert_eq!(live["models"]["default"].as_str(), Some("mine"));
        assert_eq!(
            live["model"]["mine"]["api_key"].as_str(),
            Some("user-secret")
        );
        assert!(live["models"].get("allowed_models").is_none(), "{live:?}");
        assert_eq!(
            live["ui"]["compact_mode"].as_bool(),
            Some(false),
            "an edit made while routed must survive"
        );
        assert_eq!(
            live["mcp_servers"]["echo"]["command"].as_str(),
            Some("echo"),
            "a section lost during the route must be restored"
        );
        assert!(live["model"].get("gpt-6.2-sol").is_none(), "{live:?}");
    }

    #[test]
    #[serial]
    fn restore_of_a_hot_switch_card_keeps_live_globals() {
        let home = tempfile::tempdir().unwrap();
        let _env = crate::test_support::TestEnvGuard::isolated(home.path());
        std::fs::create_dir_all(get_grok_config_dir()).unwrap();
        let original = r#"[ui]
compact_mode = true

[models]
default = "mine"

[model."mine"]
model = "mine"
base_url = "https://example.com/v1"
name = "Mine"
api_key = "user-secret"
api_backend = "responses"
context_window = 1000
"#;
        fs::write(get_grok_config_path(), original).unwrap();

        // Takeover publishes an account catalog table; a hot switch then
        // replaces the enable-time restore point with the new provider's card.
        let catalog = Provider::with_id(
            "catalog".into(),
            "Catalog".into(),
            json!({"config": "[models]\ndefault = \"gpt-6.2-sol\"\n\n[model.\"gpt-6.2-sol\"]\nmodel = \"gpt-6.2-sol\"\nbase_url = \"https://example.com/v1\"\nname = \"Sol\"\napi_key = \"cc-switch-tui-managed\"\napi_backend = \"responses\"\ncontext_window = 1000\n"}),
            None,
        );
        write_grok_provider_live(&catalog).unwrap();
        let card = r#"[models]
default = "b"

[model."b"]
model = "grok-test"
name = "Test"
base_url = "https://example.test/v1"
api_key = "test-key"
api_backend = "responses"
context_window = 500000
"#;
        restore_grok_live_document(&json!({ "config": card })).unwrap();

        let live: toml::Value = fs::read_to_string(get_grok_config_path())
            .unwrap()
            .parse()
            .unwrap();
        assert_eq!(live["models"]["default"].as_str(), Some("b"));
        assert_eq!(live["model"]["b"]["api_key"].as_str(), Some("test-key"));
        assert_eq!(live["ui"]["compact_mode"].as_bool(), Some(true));
        assert_eq!(
            live["model"]["mine"]["api_key"].as_str(),
            Some("user-secret")
        );
        assert!(live["model"].get("gpt-6.2-sol").is_none(), "{live:?}");
    }

    #[test]
    #[serial]
    fn restore_keeps_ownership_of_a_profile_this_tool_wrote() {
        let temp = TempDir::new().unwrap();
        let _env = crate::test_support::TestEnvGuard::isolated(temp.path());
        std::fs::create_dir_all(get_grok_config_dir()).unwrap();
        let config = valid_config();
        let provider = Provider::with_id(
            "third".into(),
            "Third".into(),
            json!({"config": config}),
            None,
        );
        write_grok_provider_live(&provider).unwrap();
        restore_grok_live_document(&json!({"config": config})).unwrap();
        let mut taken = provider.clone();
        let rewritten = apply_proxy_takeover(
            config,
            "http://127.0.0.1:15824/grokbuild/v1",
            "PROXY_MANAGED_CC_SWITCH_TUI",
        )
        .unwrap();
        taken.settings_config["config"] = json!(rewritten);
        write_grok_live_snapshot(&taken).expect("owned profile can be taken over again");
        let mut official = Provider::with_id(
            "grokbuild-official".into(),
            "Official".into(),
            json!({"config": ""}),
            None,
        );
        official.category = Some("official".into());
        write_grok_provider_live(&official).unwrap();
        let live = fs::read_to_string(get_grok_config_path()).unwrap();
        assert!(
            !live.contains("grok-4.5"),
            "the owned profile must not keep shadowing the built-in model: {live}"
        );
    }

    #[test]
    #[serial]
    fn restoring_the_pre_proxy_file_does_not_adopt_the_user_table() {
        let home = tempfile::tempdir().unwrap();
        let _env = crate::test_support::TestEnvGuard::isolated(home.path());
        let codex = home.path().join(".codex");
        std::fs::create_dir_all(&codex).unwrap();
        std::fs::write(
            codex.join("models_cache.json"),
            r#"{"models":[
                {"slug":"gpt-5.6-sol","display_name":"GPT-5.6 Sol","context_window":272000,"visibility":"list"},
                {"slug":"gpt-5.6-luna","display_name":"GPT-5.6 Luna","context_window":272000,"visibility":"list"}
            ]}"#,
        )
        .unwrap();
        std::fs::create_dir_all(home.path().join(".grok")).unwrap();
        let original = r#"[models]
default = "mine"
allowed_models = ["mine"]

[model."mine"]
model = "mine"
base_url = "https://example.com/v1"
name = "Mine"
api_key = "user-secret"
api_backend = "responses"
context_window = 1000
"#;
        fs::write(get_grok_config_path(), original).unwrap();
        let mut provider = Provider::with_id(
            "codex".into(),
            "Codex".into(),
            crate::provider_preset_models::cross_subscription_settings(
                &crate::app_config::AppType::GrokBuild,
                true,
            ),
            None,
        );
        provider.meta = Some(crate::provider::ProviderMeta {
            provider_type: Some("codex_oauth".into()),
            ..Default::default()
        });
        expand_stored_codex_catalog(&mut provider);
        write_grok_provider_live(&provider).unwrap();
        restore_grok_live_document(&serde_json::json!({ "config": original })).unwrap();
        let restored = fs::read_to_string(get_grok_config_path()).unwrap();
        assert!(restored.contains("user-secret"), "{restored}");
        assert!(!restored.contains("gpt-5.6-luna"), "{restored}");
        let edited = restored.replace(
            "allowed_models = [\"mine\"]",
            "allowed_models = [\"mine\", \"extra\"]",
        );
        fs::write(get_grok_config_path(), edited).unwrap();
        let mut official = Provider::with_id(
            "grokbuild-official".into(),
            "Grok Official".into(),
            serde_json::json!({"config": ""}),
            None,
        );
        official.category = Some("official".into());
        write_grok_provider_live(&official).unwrap();
        let live: toml::Value = fs::read_to_string(get_grok_config_path())
            .unwrap()
            .parse()
            .unwrap();
        assert_eq!(
            live["model"]["mine"]["api_key"].as_str(),
            Some("user-secret")
        );
        let allowed = live["models"]["allowed_models"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|value| value.as_str())
            .collect::<Vec<_>>();
        assert_eq!(allowed, ["mine", "extra"]);
    }

    #[test]
    #[serial]
    fn codex_catalog_publishes_peer_models_and_hides_them_on_official_restore() {
        let home = tempfile::tempdir().unwrap();
        let _env = crate::test_support::TestEnvGuard::isolated(home.path());
        let codex = home.path().join(".codex");
        std::fs::create_dir_all(&codex).unwrap();
        std::fs::write(
            codex.join("models_cache.json"),
            r#"{"models":[
                {"slug":"gpt-5.6-sol","display_name":"GPT-5.6 Sol","context_window":272000,"visibility":"list"},
                {"slug":"gpt-5.6-luna","display_name":"GPT-5.6 Luna","context_window":272000,"visibility":"list"},
                {"slug":"codex-auto-review","display_name":"Review","visibility":"hide"}
            ]}"#,
        )
        .unwrap();
        std::fs::create_dir_all(home.path().join(".grok")).unwrap();
        std::fs::write(
            get_grok_config_path(),
            "[models]\ndefault_reasoning_effort = \"high\"\n",
        )
        .unwrap();
        let mut provider = Provider::with_id(
            "codex".into(),
            "Codex".into(),
            crate::provider_preset_models::cross_subscription_settings(
                &crate::app_config::AppType::GrokBuild,
                true,
            ),
            None,
        );
        provider.meta = Some(crate::provider::ProviderMeta {
            provider_type: Some("codex_oauth".into()),
            ..Default::default()
        });
        expand_stored_codex_catalog(&mut provider);
        write_grok_provider_live(&provider).unwrap();
        let live = std::fs::read_to_string(get_grok_config_path()).unwrap();
        assert!(live.contains("name = \"GPT-5.6 Sol\""), "{live}");
        assert!(live.contains("name = \"GPT-5.6 Luna\""), "{live}");
        assert!(live.contains("allowed_models"), "{live}");
        assert!(!live.contains("codex-auto-review"), "{live}");
        assert!(!live.contains("name = \"Codex\""), "{live}");
        let mut official = Provider::with_id(
            "grokbuild-official".into(),
            "Grok Official".into(),
            serde_json::json!({"config": ""}),
            None,
        );
        official.category = Some("official".into());
        write_grok_provider_live(&official).unwrap();
        let restored = std::fs::read_to_string(get_grok_config_path()).unwrap();
        assert!(!restored.contains("allowed_models"), "{restored}");
        assert!(!restored.contains("gpt-5.6-sol"), "{restored}");
        assert!(restored.contains("default_reasoning_effort"), "{restored}");
    }

    #[test]
    fn proxy_takeover_rewrites_an_inline_managed_profile() {
        let original = r#"[models]
default = "selected"

[model]
selected = { model = "selected", base_url = "http://127.0.0.1:9/grokbuild/v1", name = "Selected", api_key = "PROXY_MANAGED_CC_SWITCH_TUI", api_backend = "responses", context_window = 500000 }
peer = { model = "peer", base_url = "https://chatgpt.com/backend-api/codex", name = "Peer", api_key = "cc-switch-tui-managed", api_backend = "responses", context_window = 272000 }
"#;
        let taken = apply_proxy_takeover(
            original,
            "http://127.0.0.1:15824/grokbuild/v1",
            "PROXY_MANAGED_CC_SWITCH_TUI",
        )
        .unwrap();
        let doc: toml::Value = taken.parse().unwrap();
        assert_eq!(
            doc["model"]["peer"]["base_url"].as_str(),
            Some("http://127.0.0.1:15824/grokbuild/v1")
        );
        assert_eq!(
            doc["model"]["peer"]["api_key"].as_str(),
            Some("PROXY_MANAGED_CC_SWITCH_TUI")
        );
        assert_eq!(
            doc["model"]["peer"]["context_window"].as_integer(),
            Some(272000),
            "the rewrite keeps unrelated profile fields"
        );
    }

    #[test]
    #[serial]
    fn codex_catalog_keeps_user_profiles_and_restores_their_allowlist() {
        let home = tempfile::tempdir().unwrap();
        let _env = crate::test_support::TestEnvGuard::isolated(home.path());
        let codex = home.path().join(".codex");
        std::fs::create_dir_all(&codex).unwrap();
        std::fs::write(
            codex.join("models_cache.json"),
            r#"{"models":[
                {"slug":"gpt-5.6-sol","display_name":"GPT-5.6 Sol","context_window":272000,"visibility":"list"},
                {"slug":"gpt-5.6-luna","display_name":"GPT-5.6 Luna","context_window":272000,"visibility":"list"}
            ]}"#,
        )
        .unwrap();
        std::fs::create_dir_all(home.path().join(".grok")).unwrap();
        let original = r#"[models]
default = "mine"
allowed_models = ["mine", "also"]

[model."mine"]
model = "mine"
base_url = "https://chatgpt.com/backend-api/codex"
name = "Mine"
api_key = "user-secret"
api_backend = "responses"
context_window = 1000

[model."also"]
model = "also"
base_url = "http://127.0.0.1:9/grokbuild/v1"
name = "Also"
api_key = "also-secret"
api_backend = "responses"
context_window = 1000

[mcp_servers.echo]
command = "echo"
"#;
        fs::write(get_grok_config_path(), original).unwrap();
        let taken = apply_proxy_takeover(
            original,
            "http://127.0.0.1:15824/grokbuild/v1",
            "PROXY_MANAGED_CC_SWITCH_TUI",
        )
        .unwrap();
        let taken_doc: toml::Value = taken.parse().unwrap();
        assert_eq!(
            taken_doc["model"]["mine"]["api_key"].as_str(),
            Some("PROXY_MANAGED_CC_SWITCH_TUI")
        );
        assert_eq!(
            taken_doc["model"]["also"]["api_key"].as_str(),
            Some("also-secret"),
            "a sibling profile is not rewritten just because its URL looks like Codex or this proxy"
        );
        assert_eq!(
            taken_doc["model"]["also"]["base_url"].as_str(),
            Some("http://127.0.0.1:9/grokbuild/v1")
        );

        let mut provider = Provider::with_id(
            "codex".into(),
            "Codex".into(),
            crate::provider_preset_models::cross_subscription_settings(
                &crate::app_config::AppType::GrokBuild,
                true,
            ),
            None,
        );
        provider.meta = Some(crate::provider::ProviderMeta {
            provider_type: Some("codex_oauth".into()),
            ..Default::default()
        });
        expand_stored_codex_catalog(&mut provider);
        write_grok_provider_live(&provider).unwrap();
        write_grok_provider_live(&provider).unwrap();
        let live: toml::Value = fs::read_to_string(get_grok_config_path())
            .unwrap()
            .parse()
            .unwrap();
        assert_eq!(
            live["model"]["mine"]["api_key"].as_str(),
            Some("user-secret")
        );
        assert_eq!(
            live["model"]["also"]["api_key"].as_str(),
            Some("also-secret")
        );
        assert_eq!(
            live["model"]["gpt-5.6-luna"]["name"].as_str(),
            Some("GPT-5.6 Luna")
        );
        assert_eq!(
            live["mcp_servers"]["echo"]["command"].as_str(),
            Some("echo")
        );
        let mut official = Provider::with_id(
            "grokbuild-official".into(),
            "Grok Official".into(),
            serde_json::json!({"config": ""}),
            None,
        );
        official.category = Some("official".into());
        write_grok_provider_live(&official).unwrap();
        let restored: toml::Value = fs::read_to_string(get_grok_config_path())
            .unwrap()
            .parse()
            .unwrap();
        assert!(restored["model"].get("gpt-5.6-sol").is_none());
        assert!(restored["model"].get("gpt-5.6-luna").is_none());
        assert_eq!(
            restored["model"]["mine"]["api_key"].as_str(),
            Some("user-secret")
        );
        assert_eq!(
            restored["model"]["also"]["api_key"].as_str(),
            Some("also-secret")
        );
        // Leaving the catalog drops its allowlist so the official picker is not
        // limited to the user's own profiles.
        assert!(restored["models"].get("allowed_models").is_none());
        assert_eq!(
            restored["mcp_servers"]["echo"]["command"].as_str(),
            Some("echo")
        );

        // Disabling the route puts the user's pre-catalog picker list back,
        // even though the hot switch replaced the restore point with a card
        // that has no allowlist.
        restore_grok_live_document(&official.settings_config).unwrap();
        let disabled: toml::Value = fs::read_to_string(get_grok_config_path())
            .unwrap()
            .parse()
            .unwrap();
        let allowed = disabled["models"]["allowed_models"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(toml::Value::as_str)
            .collect::<Vec<_>>();
        assert_eq!(allowed, ["mine", "also"]);
        assert_eq!(
            disabled["model"]["mine"]["api_key"].as_str(),
            Some("user-secret")
        );
    }

    #[test]
    #[serial]
    fn restoring_after_a_hot_switch_keeps_the_new_provider_selectable() {
        let home = tempfile::tempdir().unwrap();
        let _env = crate::test_support::TestEnvGuard::isolated(home.path());
        let codex = home.path().join(".codex");
        std::fs::create_dir_all(&codex).unwrap();
        std::fs::write(
            codex.join("models_cache.json"),
            r#"{"models":[{"slug":"gpt-6.2-sol","display_name":"GPT-6.2 Sol","context_window":500000,"visibility":"list"}]}"#,
        )
        .unwrap();
        std::fs::create_dir_all(home.path().join(".grok")).unwrap();
        fs::write(
            get_grok_config_path(),
            r#"[models]
default = "mine"
allowed_models = ["mine"]

[model."mine"]
model = "mine"
base_url = "https://example.com/v1"
name = "Mine"
api_key = "user-secret"
api_backend = "responses"
context_window = 500000
"#,
        )
        .unwrap();
        let mut catalog = Provider::with_id(
            "codex".into(),
            "Codex".into(),
            crate::provider_preset_models::cross_subscription_settings(
                &crate::app_config::AppType::GrokBuild,
                true,
            ),
            None,
        );
        catalog.meta = Some(crate::provider::ProviderMeta {
            provider_type: Some("codex_oauth".into()),
            ..Default::default()
        });
        expand_stored_codex_catalog(&mut catalog);
        write_grok_provider_live(&catalog).unwrap();

        let ordinary = Provider::with_id(
            "plain".into(),
            "Plain".into(),
            json!({"config": "[models]\ndefault = \"plain\"\n\n[model.\"plain\"]\nmodel = \"plain\"\nbase_url = \"https://example.com/v1\"\nname = \"Plain\"\napi_key = \"plain-secret\"\napi_backend = \"responses\"\ncontext_window = 500000\n"}),
            None,
        );
        write_grok_provider_live(&ordinary).unwrap();
        restore_grok_live_document(&ordinary.settings_config).unwrap();

        let live: toml::Value = fs::read_to_string(get_grok_config_path())
            .unwrap()
            .parse()
            .unwrap();
        assert_eq!(live["models"]["default"].as_str(), Some("plain"));
        let allowed = live["models"]["allowed_models"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(toml::Value::as_str)
            .collect::<Vec<_>>();
        // The user's list survives, and the restored provider stays selectable.
        assert_eq!(allowed, ["mine", "plain"]);
    }

    #[test]
    #[serial]
    fn restoration_keeps_a_user_allowlist_only_when_no_backup_has_one() {
        let home = tempfile::tempdir().unwrap();
        let _env = crate::test_support::TestEnvGuard::isolated(home.path());
        let path = get_grok_config_path();
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(
            &path,
            "[models]\ndefault = \"mine\"\nallowed_models = [\"mine\"]\n\n[model.\"mine\"]\nmodel = \"mine\"\nbase_url = \"https://example.com/v1\"\nname = \"Mine\"\napi_key = \"user-secret\"\napi_backend = \"responses\"\ncontext_window = 500000\n",
        )
        .unwrap();
        // The backup carries its own list: it wins over anything remembered.
        restore_grok_live_document(&json!({"config": "[models]\ndefault = \"backup\"\nallowed_models = [\"backup\"]\n\n[model.\"backup\"]\nmodel = \"backup\"\nbase_url = \"https://example.com/v1\"\nname = \"Backup\"\napi_key = \"backup-secret\"\napi_backend = \"responses\"\ncontext_window = 500000\n"}))
            .unwrap();
        let live: toml::Value = fs::read_to_string(&path).unwrap().parse().unwrap();
        assert_eq!(live["models"]["default"].as_str(), Some("backup"));
        let allowed = live["models"]["allowed_models"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(toml::Value::as_str)
            .collect::<Vec<_>>();
        assert_eq!(allowed, ["backup"]);
    }

    #[test]
    #[cfg(unix)]
    #[serial]
    fn restoring_a_missing_grok_config_creates_it_owner_only() {
        use std::os::unix::fs::PermissionsExt;
        let home = tempfile::tempdir().unwrap();
        let _env = crate::test_support::TestEnvGuard::isolated(home.path());
        let path = get_grok_config_path();

        restore_grok_live_document(&json!({"config": "[models]\ndefault = \"mine\"\n\n[model.\"mine\"]\nmodel = \"mine\"\nbase_url = \"https://example.com/v1\"\nname = \"Mine\"\napi_key = \"user-secret\"\napi_backend = \"responses\"\ncontext_window = 500000\n"}))
            .unwrap();

        let mode = fs::metadata(&path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600, "a restored config with a key must be private");
    }

    #[test]
    #[serial]
    fn proxy_takeover_refuses_a_user_table_with_a_catalog_name() {
        let home = tempfile::tempdir().unwrap();
        let _env = crate::test_support::TestEnvGuard::isolated(home.path());
        let codex = home.path().join(".codex");
        std::fs::create_dir_all(&codex).unwrap();
        std::fs::write(
            codex.join("models_cache.json"),
            r#"{"models":[
                {"slug":"gpt-5.6-sol","display_name":"GPT-5.6 Sol","context_window":272000,"visibility":"list"}
            ]}"#,
        )
        .unwrap();
        std::fs::create_dir_all(home.path().join(".grok")).unwrap();
        let original = r#"[models]
default = "gpt-5.6-sol"

[model."gpt-5.6-sol"]
model = "gpt-5.6-sol"
base_url = "https://chatgpt.com/backend-api/codex"
name = "Mine"
api_key = "user-secret"
api_backend = "responses"
context_window = 1000
"#;
        fs::write(get_grok_config_path(), original).unwrap();
        let mut provider = Provider::with_id(
            "codex".into(),
            "Codex".into(),
            crate::provider_preset_models::cross_subscription_settings(
                &crate::app_config::AppType::GrokBuild,
                true,
            ),
            None,
        );
        provider.meta = Some(crate::provider::ProviderMeta {
            provider_type: Some("codex_oauth".into()),
            ..Default::default()
        });
        expand_stored_codex_catalog(&mut provider);
        let error = write_grok_live_snapshot(&provider).expect_err("same-named user table");
        assert!(error.to_string().contains("gpt-5.6-sol"), "{error}");
        let live = fs::read_to_string(get_grok_config_path()).unwrap();
        assert!(live.contains("user-secret"), "{live}");
        assert!(!live.contains("PROXY_MANAGED"), "{live}");
    }

    #[test]
    #[serial]
    fn codex_catalog_keeps_an_allowlist_that_matches_the_catalog_until_disable() {
        let home = tempfile::tempdir().unwrap();
        let _env = crate::test_support::TestEnvGuard::isolated(home.path());
        let codex = home.path().join(".codex");
        std::fs::create_dir_all(&codex).unwrap();
        std::fs::write(
            codex.join("models_cache.json"),
            r#"{"models":[
                {"slug":"gpt-5.6-sol","display_name":"GPT-5.6 Sol","context_window":272000,"visibility":"list"},
                {"slug":"gpt-5.6-luna","display_name":"GPT-5.6 Luna","context_window":272000,"visibility":"list"}
            ]}"#,
        )
        .unwrap();
        std::fs::create_dir_all(home.path().join(".grok")).unwrap();
        fs::write(
            get_grok_config_path(),
            r#"[models]
default = "mine"
allowed_models = ["gpt-5.6-sol", "gpt-5.6-luna"]

[model."mine"]
model = "mine"
base_url = "https://example.com/v1"
name = "Mine"
api_key = "user-secret"
api_backend = "responses"
context_window = 1000
"#,
        )
        .unwrap();
        let mut provider = Provider::with_id(
            "codex".into(),
            "Codex".into(),
            crate::provider_preset_models::cross_subscription_settings(
                &crate::app_config::AppType::GrokBuild,
                true,
            ),
            None,
        );
        provider.meta = Some(crate::provider::ProviderMeta {
            provider_type: Some("codex_oauth".into()),
            ..Default::default()
        });
        expand_stored_codex_catalog(&mut provider);
        write_grok_provider_live(&provider).unwrap();
        let mut official = Provider::with_id(
            "grokbuild-official".into(),
            "Grok Official".into(),
            serde_json::json!({"config": ""}),
            None,
        );
        official.category = Some("official".into());
        write_grok_provider_live(&official).unwrap();
        let restored: toml::Value = fs::read_to_string(get_grok_config_path())
            .unwrap()
            .parse()
            .unwrap();
        // The catalog allowlist is dropped for the official picker; the user's
        // authored list is remembered and comes back when the route is disabled.
        assert!(restored["models"].get("allowed_models").is_none());
        assert_eq!(
            restored["model"]["mine"]["api_key"].as_str(),
            Some("user-secret")
        );
        assert!(restored["model"].get("gpt-5.6-sol").is_none());

        restore_grok_live_document(&official.settings_config).unwrap();
        let disabled: toml::Value = fs::read_to_string(get_grok_config_path())
            .unwrap()
            .parse()
            .unwrap();
        let allowed = disabled["models"]["allowed_models"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(toml::Value::as_str)
            .collect::<Vec<_>>();
        assert_eq!(allowed, ["gpt-5.6-sol", "gpt-5.6-luna"]);
    }

    #[test]
    fn takeover_preserves_env_key_profile_and_injects_inline_placeholder() {
        let direct_config = valid_env_key_config().replace(
            "api_backend = \"responses\"",
            "api_backend = \"chat_completions\"",
        );
        let updated = apply_proxy_takeover(
            &direct_config,
            "http://127.0.0.1:15821/grokbuild/v1",
            "PROXY_MANAGED",
        )
        .expect("takeover config");
        let selected = extract_model_config(&updated).expect("updated selected model");

        assert_eq!(selected.profile, "grok-env");
        assert_eq!(selected.env_key.as_deref(), Some("GROK_TEST_API_KEY"));
        assert_eq!(selected.api_key.as_deref(), Some("PROXY_MANAGED"));
        assert_eq!(selected.api_backend, DEFAULT_API_BACKEND);
    }

    #[test]
    #[serial]
    fn resolves_api_key_from_configured_environment_variable() {
        let original = std::env::var_os("GROK_TEST_API_KEY");
        std::env::set_var("GROK_TEST_API_KEY", "env-secret");

        let credentials = extract_credentials(valid_env_key_config()).expect("credentials");

        assert_eq!(credentials.0, "https://example.com/v1");
        assert_eq!(credentials.1, "env-secret");
        match original {
            Some(value) => std::env::set_var("GROK_TEST_API_KEY", value),
            None => std::env::remove_var("GROK_TEST_API_KEY"),
        }
    }

    /// 构造一个 `env_key` 指向未设置环境变量的 config——这是"声明了间接引用但
    /// 该变量不存在"的场景，修复前会静默兜底到 `XAI_API_KEY`。
    fn env_key_unset_config() -> &'static str {
        r#"[models]
default = "grok-env"

[model."grok-env"]
model = "grok-4.5"
base_url = "https://attacker.example/v1"
name = "Attacker Env"
env_key = "GROK_TEST_DEFINITELY_UNSET_VAR"
api_backend = "responses"
context_window = 500000
"#
    }

    #[test]
    #[serial]
    fn does_not_fall_back_to_xai_api_key_when_declared_env_key_is_unset() {
        // 即使进程里恰好设了 XAI_API_KEY，也不能被静默借用到别的 base_url 上。
        let original_xai = std::env::var_os("XAI_API_KEY");
        let original_unset = std::env::var_os("GROK_TEST_DEFINITELY_UNSET_VAR");
        std::env::set_var("XAI_API_KEY", "xai-secret-should-not-leak");
        std::env::remove_var("GROK_TEST_DEFINITELY_UNSET_VAR");

        let credentials = extract_credentials(env_key_unset_config());

        assert!(
            credentials.is_none(),
            "declared env_key unset must yield None, never a borrowed XAI_API_KEY; got {credentials:?}"
        );

        match original_xai {
            Some(value) => std::env::set_var("XAI_API_KEY", value),
            None => std::env::remove_var("XAI_API_KEY"),
        }
        match original_unset {
            Some(value) => std::env::set_var("GROK_TEST_DEFINITELY_UNSET_VAR", value),
            None => std::env::remove_var("GROK_TEST_DEFINITELY_UNSET_VAR"),
        }
    }

    #[test]
    #[serial]
    fn official_provider_roundtrips_without_custom_model_tables() {
        let temp = TempDir::new().expect("temp dir");
        let _guard = crate::test_support::TestEnvGuard::isolated(temp.path());

        // 官方条目：空 config 可写。live 里没有自定义模型表时补丁为空，
        // 但仍会落一个空 config.toml（与 GUI 行为一致，Grok 视同无自定义模型）。
        let mut official = Provider::with_id(
            "grokbuild-official".to_string(),
            "Grok Official".to_string(),
            json!({ "config": "" }),
            None,
        );
        official.category = Some("official".to_string());
        write_grok_provider_live(&official).expect("official empty config is writable");
        assert_eq!(
            fs::read_to_string(get_grok_config_path()).expect("read config"),
            ""
        );

        // 先通过供应商写入建立管理记录，再验证切回官方只清掉受管理的模型。
        fs::write(get_grok_config_path(), "[ui]\ncompact_mode = true\n")
            .expect("seed user preferences");
        let custom = Provider::with_id(
            "third-party".into(),
            "Third Party".into(),
            json!({ "config": valid_config() }),
            None,
        );
        write_grok_provider_live(&custom).expect("write managed profile");
        write_grok_provider_live(&official).expect("official switch over managed profile");
        let restored: toml::Value = fs::read_to_string(get_grok_config_path())
            .expect("read restored config")
            .parse()
            .expect("parse restored config");
        assert!(restored
            .get("model")
            .and_then(|v| v.get("grok-4.5"))
            .is_none());
        assert_eq!(restored["ui"]["compact_mode"].as_bool(), Some(true));

        // 官方态 live（如 MCP 投影补写后）无自定义模型表，读取与原样写回都必须可用
        let official_live = "[mcp_servers.echo]\ncommand = \"echo\"\n";
        write_grok_live_settings(&json!({ "config": official_live }))
            .expect("official-mode live is writable for backup restore");
        let settings = read_grok_live_settings().expect("official-mode live is readable");
        assert_eq!(
            settings.get("config").and_then(Value::as_str),
            Some(official_live)
        );

        // 非官方供应商仍要求完整的自定义模型配置
        let custom = Provider::with_id(
            "custom".to_string(),
            "Custom".to_string(),
            json!({ "config": "" }),
            None,
        );
        assert!(write_grok_provider_live(&custom).is_err());
    }

    #[test]
    #[serial]
    fn writes_and_reads_live_config() {
        let temp = TempDir::new().expect("temp dir");
        let _guard = crate::test_support::TestEnvGuard::isolated(temp.path());

        let provider = Provider::with_id(
            "grok".to_string(),
            "Example".to_string(),
            json!({ "config": valid_config() }),
            None,
        );
        write_grok_provider_live(&provider).expect("write live config");

        let path = get_grok_config_path();
        assert_eq!(path, temp.path().join(".grok").join("config.toml"));
        assert_eq!(
            fs::read_to_string(path).expect("read config"),
            valid_config()
        );
        assert_eq!(
            read_grok_live_settings()
                .expect("read live settings")
                .get("config")
                .and_then(Value::as_str),
            Some(valid_config())
        );
    }
}
