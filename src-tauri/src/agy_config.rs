//! Antigravity CLI and Desktop share `~/.gemini/config` customizations.
//! Native Google authentication remains in Antigravity's system keychain entry.
use std::path::{Path, PathBuf};

pub fn gemini_dir() -> PathBuf {
    crate::config::get_home_dir().join(".gemini")
}
/// Where agy keeps its sign-in when it runs over SSH (no keyring there).
pub fn cli_token_path() -> PathBuf {
    gemini_dir().join("antigravity-cli/antigravity-oauth-token")
}
pub fn customizations_dir() -> PathBuf {
    gemini_dir().join("config")
}
pub fn gateway_config_path() -> PathBuf {
    customizations_dir().join("config.json")
}
pub fn mcp_path() -> PathBuf {
    customizations_dir().join("mcp_config.json")
}
pub fn prompts_path() -> PathBuf {
    customizations_dir().join("AGENTS.md")
}
pub fn skills_dir() -> PathBuf {
    customizations_dir().join("skills")
}
pub fn is_initialized() -> bool {
    gemini_dir().join("antigravity-cli/settings.json").is_file()
        || gemini_dir().join("antigravity").is_dir()
        || [gateway_config_path(), mcp_path(), prompts_path()]
            .iter()
            .any(|p| p.is_file())
        || skills_dir().is_dir()
}

pub(crate) fn background_command(bin: &Path) -> tokio::process::Command {
    let mut command = tokio::process::Command::new(bin);
    #[cfg(windows)]
    command.creation_flags(0x0800_0000);
    command.env("AGY_CLI_DISABLE_AUTO_UPDATE", "true");
    if let Some(url) = crate::proxy::http_client::get_current_proxy_url() {
        for name in ["HTTPS_PROXY", "HTTP_PROXY", "https_proxy", "http_proxy"] {
            if std::env::var_os(name).is_none() {
                command.env(name, &url);
            }
        }
    }
    command
}
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn is_windows_native_exe(bin: &Path) -> bool {
    bin.extension()
        .and_then(std::ffi::OsStr::to_str)
        .is_some_and(|ext| ext.eq_ignore_ascii_case("exe"))
}
pub(crate) fn isolate_windows_background_exe(command: &mut tokio::process::Command, bin: &Path) {
    #[cfg(windows)]
    {
        command.env("NoDefaultCurrentDirectoryInExePath", "1");
        if is_windows_native_exe(bin) {
            command.env("PATH", "");
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (command, bin);
    }
}
pub(crate) fn apply_neutral_current_dir(command: &mut tokio::process::Command) {
    command.current_dir(std::env::temp_dir());
}
pub fn real_agy_bin() -> Option<PathBuf> {
    let executable = if cfg!(windows) { "agy.exe" } else { "agy" };
    let mut dirs: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|v| std::env::split_paths(&v).collect())
        .unwrap_or_default();
    let home = crate::config::get_home_dir();
    dirs.extend([
        home.join(".local/bin"),
        home.join(".gemini/bin"),
        PathBuf::from("/opt/homebrew/bin"),
        PathBuf::from("/usr/local/bin"),
    ]);
    #[cfg(windows)]
    if let Some(local) = dirs::data_local_dir() {
        dirs.push(local.join("agy/bin"));
    }
    dirs.into_iter()
        .filter(|dir| !dir.as_os_str().is_empty())
        .map(|dir| dir.join(executable))
        .find_map(|path| {
            if !path.is_file() {
                return None;
            }
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                if fs::metadata(&path).ok()?.permissions().mode() & 0o111 == 0 {
                    return None;
                }
            }
            use std::io::Read;
            let mut head = Vec::new();
            fs::File::open(&path)
                .ok()?
                .take(4096)
                .read_to_end(&mut head)
                .ok()?;
            if head
                .windows(b"cc-switch-agy-wrapper".len())
                .any(|w| w == b"cc-switch-agy-wrapper")
            {
                return None;
            }
            path.canonicalize().ok()
        })
}

use crate::error::AppError;
use crate::live::project::agy::{
    direct_patch, AgyProjection, EFFORT_LEVELS, WIRE_GENAI, WIRE_OPENAI,
};
use crate::provider::Provider;
use serde_json::{json, Value};
use std::fs;

pub fn settings_path() -> PathBuf {
    gemini_dir().join("antigravity-cli/settings.json")
}
pub fn is_official(provider: &Provider) -> bool {
    if provider.is_codex_oauth() || provider.is_xai_oauth() {
        return false;
    }
    provider.category.as_deref() == Some("official")
}
pub fn projection(provider: &Provider) -> Result<AgyProjection, AppError> {
    if (provider.is_codex_oauth() || provider.is_xai_oauth())
        && crate::live::project::agy::row_upstream_protocol(&provider.settings_config) != "openai"
    {
        return Err(AppError::InvalidInput(
            crate::t!(
                "Antigravity subscription providers require OpenAI Chat transport",
                "Antigravity 订阅供应商必须使用 OpenAI Chat 协议"
            )
            .into(),
        ));
    }
    let official = is_official(provider);
    let settings = live_settings_of(&provider.settings_config, official)?;
    Ok(AgyProjection::of(&settings, official))
}
pub fn can_route(provider: &Provider) -> bool {
    projection(provider).is_ok_and(|p| !p.is_login() && !p.exclusive.contains_key("caCertPath"))
}

pub(crate) fn lock_native_transition() -> Result<std::sync::Arc<fs::File>, AppError> {
    let path = crate::live::engine::DeviceStore::for_device().file("agy-native-transition.lock");
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|error| AppError::io(parent, error))?;
    }
    let mut options = fs::OpenOptions::new();
    options.create(true).truncate(false).read(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let file = options
        .open(&path)
        .map_err(|error| AppError::io(&path, error))?;
    file.try_lock().map_err(|_| {
        AppError::Message(
            crate::t!(
                "Another Antigravity login, activation or recovery is in progress",
                "另一个 Antigravity 登录、激活或恢复操作正在进行"
            )
            .into(),
        )
    })?;
    Ok(std::sync::Arc::new(file))
}

pub(crate) fn lock_config() -> Result<fs::File, AppError> {
    let path = crate::live::engine::DeviceStore::for_device().file("agy-write.lock");
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| AppError::io(parent, e))?;
    }
    let mut options = fs::OpenOptions::new();
    options.create(true).truncate(false).read(true).write(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let file = options.open(&path).map_err(|e| AppError::io(&path, e))?;
    file.lock().map_err(|e| AppError::io(&path, e))?;
    Ok(file)
}

pub(crate) fn with_codex_model_catalog(provider: &Provider) -> Provider {
    if !provider.is_codex_oauth() {
        return provider.clone();
    }
    let Some(settings) = crate::provider_preset_models::expand_agy_codex_settings_for(
        &provider.settings_config,
        provider.codex_oauth_account_id().as_deref(),
    ) else {
        return provider.clone();
    };
    let mut provider = provider.clone();
    provider.settings_config = settings;
    provider
}

pub fn write_provider(
    provider: &Provider,
    db_target: Option<(&crate::Database, Option<&str>)>,
) -> Result<(), AppError> {
    // Direct activation stores the template. The proxy rewrite publishes the
    // Codex peer catalog, and that expanded gateway must not become the backup.
    let target_projection = projection(provider)?;
    write_projection(target_projection, db_target, false, None)
}
pub(crate) fn write_raw_config(config: &Value, db: &crate::Database) -> Result<(), AppError> {
    let mut projection = AgyProjection::default();
    let obj = config.as_object().ok_or_else(|| {
        AppError::Config(
            crate::t!(
                "Antigravity config must be an object",
                "Antigravity 配置必须是对象"
            )
            .into(),
        )
    })?;
    for field in ["gateway", "models"] {
        if let Some(value) = obj.get(field) {
            projection.top.insert(field.into(), value.clone());
        }
    }
    write_projection(projection, Some((db, None)), true, None)
}
pub fn read_raw_config() -> Result<Value, AppError> {
    let path = gateway_config_path();
    match fs::read(&path) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(|_| {
            AppError::Config(
                crate::t!(
                    "Invalid Antigravity config.json",
                    "Antigravity config.json 无效"
                )
                .into(),
            )
        }),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(json!({})),
        Err(e) => Err(AppError::io(&path, e)),
    }
}
fn write_projection(
    target_projection: AgyProjection,
    db_target: Option<(&crate::Database, Option<&str>)>,
    preserve_written: bool,
    activation_id: Option<&str>,
) -> Result<(), AppError> {
    use crate::live::engine::{lock_app, DeviceStore, LiveFile};
    use crate::mode::{
        operation,
        state::{self, PendingTarget, Written},
    };
    let _native_guard = if activation_id.is_none() {
        Some(lock_native_transition()?)
    } else {
        None
    };
    let _file_guard = lock_config()?;
    if activation_id.is_none() {
        if let Some((db, _)) = db_target {
            drop(operation::AppWrite::begin(db, "agy")?);
        }
        recover_native_activation_under_lease()?;
    }
    let store = DeviceStore::for_device();
    let build = || -> Result<(_, Written), AppError> {
        let prior = state::load(&store)?
            .apps
            .get("agy")
            .and_then(|a| a.written.as_ref())
            .cloned()
            .unwrap_or_default();
        let mut previous_extra = prior.extra.clone();
        previous_extra.remove(crate::services::agy_account::activation::MARKER);
        let previous = AgyProjection {
            exclusive: previous_extra,
            ..Default::default()
        };
        let patch = direct_patch((!preserve_written).then_some(&previous), &target_projection);
        let mut written = if preserve_written {
            prior
        } else {
            Written {
                extra: target_projection.exclusive.clone(),
                ..Default::default()
            }
        };
        if let Some(id) = activation_id {
            written.extra.insert(
                crate::services::agy_account::activation::MARKER.into(),
                json!(id),
            );
        }
        Ok((patch, written))
    };
    if let Some((db, pointer)) = db_target {
        let write = operation::AppWrite::begin(db, "agy")?;
        let (patch, written) = build()?;
        let untouched = target_projection.is_login() && !gateway_config_path().exists();
        let changes: Vec<_> = (!untouched)
            .then_some(operation::FileChange {
                file: LiveFile::private(gateway_config_path()),
                patch: &patch,
            })
            .into_iter()
            .collect();
        write.run(
            "switch",
            &changes,
            PendingTarget {
                pointer: pointer.map(str::to_owned),
                written: Some(written),
                ..Default::default()
            },
        )?;
    } else {
        let guard = lock_app("agy");
        let commit = |target: &PendingTarget| {
            if target.pointer.is_some() {
                return Err(AppError::Config(
                    crate::t!(
                        "An unfinished Antigravity switch requires startup recovery",
                        "未完成的 Antigravity 切换需要启动恢复"
                    )
                    .into(),
                ));
            }
            state::update(&store, |live| {
                live.apps.entry("agy".into()).or_default().written = target.written.clone();
            })
        };
        operation::recover_before_write(&store, &guard, &commit)?;
        let (patch, written) = build()?;
        let untouched = target_projection.is_login() && !gateway_config_path().exists();
        let changes: Vec<_> = (!untouched)
            .then_some(operation::FileChange {
                file: LiveFile::private(gateway_config_path()),
                patch: &patch,
            })
            .into_iter()
            .collect();
        operation::run(
            &store,
            &guard,
            "apply",
            &changes,
            PendingTarget {
                written: Some(written),
                ..Default::default()
            },
            &commit,
        )?;
    }
    Ok(())
}
fn live_settings_of(row: &Value, official: bool) -> Result<Value, AppError> {
    crate::gemini_config::validate_gemini_settings(row)?;
    let mut settings = row.clone();
    if official {
        if let Some(env) = settings.get_mut("env").and_then(Value::as_object_mut) {
            env.remove("GEMINI_API_KEY");
            env.remove("GOOGLE_GEMINI_BASE_URL");
        } else {
            settings
                .as_object_mut()
                .map(|obj| obj.insert("env".to_string(), json!({})));
        }
    }
    for value in [
        settings.pointer("/env/GEMINI_API_KEY"),
        settings.pointer("/env/GOOGLE_GEMINI_BASE_URL"),
        settings.pointer("/config/model/name"),
        settings.pointer("/env/GEMINI_MODEL"),
    ]
    .into_iter()
    .flatten()
    {
        if !value.is_null() && !value.is_string() {
            return Err(AppError::Config(
                crate::t!(
                    "Antigravity credentials, endpoint and model must be strings",
                    "Antigravity 凭据、端点和模型必须是字符串"
                )
                .into(),
            ));
        }
        if value
            .as_str()
            .is_some_and(|text| text.chars().any(char::is_control))
        {
            return Err(AppError::Config(
                crate::t!(
                    "Antigravity credentials, endpoint and model must be single-line values",
                    "Antigravity 凭据、端点和模型必须是单行值"
                )
                .into(),
            ));
        }
    }
    // A model-only environment still uses native login. Gemini CLI's generic
    // validator treats any nonempty env as API authentication, which rejects
    // GEMINI_MODEL written by the shared editor when no key is needed.
    let has_key = settings["env"]["GEMINI_API_KEY"]
        .as_str()
        .is_some_and(|value| !value.trim().is_empty());
    let has_endpoint = settings["env"]["GOOGLE_GEMINI_BASE_URL"]
        .as_str()
        .is_some_and(|value| !value.trim().is_empty());
    if has_endpoint && !has_key {
        return Err(AppError::localized(
            "agy.validation.missing_api_key",
            "Antigravity 供应商缺少 API 密钥",
            "Antigravity provider is missing an API key",
        ));
    }
    validate_gateway_options(settings.get("gateway"), has_endpoint)?;
    Ok(settings)
}

/// 行里 `gateway` 选项的形状：都是单行字符串（模型是字符串数组，请求头是字符串到字符串的
/// 对象）。agy 只认 `genai` / `openai`；OpenAI 协议必须填地址，Google 的默认地址不是
/// Chat Completions。
fn validate_gateway_options(options: Option<&Value>, has_endpoint: bool) -> Result<(), AppError> {
    let invalid = |en: &str, zh: &str| {
        AppError::localized(
            "agy.gateway.invalid",
            format!("Antigravity 网关设置无效：{zh}"),
            format!("Invalid Antigravity gateway settings: {en}"),
        )
    };
    let Some(options) = options.filter(|value| !value.is_null()) else {
        return Ok(());
    };
    let options = options
        .as_object()
        .ok_or_else(|| invalid("gateway must be an object", "gateway 必须是对象"))?;
    let single_line = |value: &Value, what: &str| match value {
        Value::Null => Ok(()),
        Value::String(text) if !text.chars().any(char::is_control) => Ok(()),
        _ => Err(invalid(what, what)),
    };
    for key in ["wireProtocol", "defaultModel", "caCertPath"] {
        if let Some(value) = options.get(key) {
            single_line(value, key)?;
        }
    }
    match options
        .get("wireProtocol")
        .and_then(Value::as_str)
        .map(str::trim)
    {
        None | Some("") | Some(WIRE_GENAI) => {}
        Some(WIRE_OPENAI | "anthropic") if has_endpoint => {}
        Some(WIRE_OPENAI | "anthropic") => {
            return Err(invalid(
                "the OpenAI/Anthropic protocol needs an endpoint URL",
                "OpenAI/Anthropic 协议需要端点 URL",
            ))
        }
        Some(_) => {
            return Err(invalid(
                "wireProtocol must be genai, openai or anthropic",
                "wireProtocol 必须为 genai、openai 或 anthropic",
            ))
        }
    }
    match options.get("models") {
        None | Some(Value::Null) => {}
        Some(Value::Array(models)) => {
            for model in models {
                if !model.is_string() {
                    return Err(invalid("models must be strings", "models 必须是字符串"));
                }
                single_line(model, "models")?;
            }
        }
        Some(_) => return Err(invalid("models must be a list", "models 必须是列表")),
    }
    validate_model_options(options.get("modelOptions"))?;
    match options.get("customHeaders") {
        None | Some(Value::Null) => {}
        Some(Value::Object(headers)) => {
            for (name, value) in headers {
                if name.chars().any(|c| c.is_control() || c == ':') || !value.is_string() {
                    return Err(invalid("customHeaders", "customHeaders"));
                }
                single_line(value, "customHeaders")?;
            }
        }
        Some(_) => {
            return Err(invalid(
                "customHeaders must be an object",
                "customHeaders 必须是对象",
            ))
        }
    }
    Ok(())
}

/// agy 收到的输出上限超过上下文的一半时，每次对话都报 `maxMessageTokens must be positive`
/// （实测 agy 1.5.20：64000 / 32000 能用，48000 / 32000 不行）；只给输出上限也一样报错。
const AGY_MIN_CONTEXT_TO_OUTPUT_RATIO: u64 = 2;

/// 行里 `gateway.modelOptions`：模型 ID → agy `models.list[]` 条目上的选项。
fn validate_model_options(value: Option<&Value>) -> Result<(), AppError> {
    let invalid = |model: &str, zh: &str, en: &str| {
        AppError::localized(
            "agy.gateway.model_options",
            format!("Antigravity 模型 {model}：{zh}"),
            format!("Antigravity model {model}: {en}"),
        )
    };
    let Some(all) = value.filter(|value| !value.is_null()) else {
        return Ok(());
    };
    let Some(all) = all.as_object() else {
        return Err(invalid(
            "",
            "模型选项格式不对",
            "model options must be an object",
        ));
    };
    for (model, options) in all {
        let Some(options) = options.as_object() else {
            return Err(invalid(
                model,
                "模型选项格式不对",
                "options must be an object",
            ));
        };
        match options.get("displayName") {
            None | Some(Value::Null) => {}
            Some(Value::String(name)) if !name.chars().any(char::is_control) => {}
            Some(_) => return Err(invalid(model, "显示名无效", "invalid display name")),
        }
        let limit = |key: &str, zh: &str, en: &str| match options.get(key) {
            None | Some(Value::Null) => Ok(None),
            Some(value) => match value.as_u64().filter(|value| *value > 0) {
                Some(value) => Ok(Some(value)),
                None => Err(invalid(model, zh, en)),
            },
        };
        let context = limit(
            "maxTokens",
            "上下文窗口要填正整数",
            "the context window must be a positive integer",
        )?;
        let output = limit(
            "maxOutputTokens",
            "输出上限要填正整数",
            "the output limit must be a positive integer",
        )?;
        if let Some(output) = output {
            match context {
                None => {
                    return Err(invalid(
                        model,
                        "填了输出上限也要填上下文窗口，agy 只收输出上限会报错",
                        "set the context window too; agy fails with an output limit alone",
                    ))
                }
                Some(context) if context < output.saturating_mul(AGY_MIN_CONTEXT_TO_OUTPUT_RATIO) => {
                    return Err(invalid(
                        model,
                        "上下文窗口至少要是输出上限的 2 倍，否则 agy 每次对话都会报错",
                        "the context window must be at least twice the output limit, or every agy turn fails",
                    ))
                }
                Some(_) => {}
            }
        }
        match options.get("supportsThinking") {
            None | Some(Value::Null) | Some(Value::Bool(_)) => {}
            Some(_) => {
                return Err(invalid(
                    model,
                    "思考强度开关格式不对",
                    "supportsThinking must be a boolean",
                ))
            }
        }
        match options.get("supportsImages") {
            None | Some(Value::Null) | Some(Value::Bool(_)) => {}
            Some(_) => {
                return Err(invalid(
                    model,
                    "图片输入开关格式不对",
                    "supportsImages must be a boolean",
                ))
            }
        }
        // 推理强度变体只在路由模式下发布；genai 协议用不到的档位（xhigh、max）发布时跳过，
        // 不在这里拦，换协议不会让已存的卡存不进去。
        let levels_ok = match options.get("effortVariants") {
            None | Some(Value::Null) => true,
            Some(Value::Array(levels)) => levels.iter().all(|level| {
                level
                    .as_str()
                    .is_some_and(|level| EFFORT_LEVELS.contains(&level))
            }),
            Some(_) => false,
        };
        let default_ok = match options.get("defaultEffort") {
            None | Some(Value::Null) => true,
            Some(level) => level
                .as_str()
                .is_some_and(|level| EFFORT_LEVELS.contains(&level)),
        };
        if !levels_ok || !default_ok {
            return Err(invalid(
                model,
                "推理强度档位只能是 low、medium、high、xhigh、max",
                "effort variants must be low, medium, high, xhigh or max",
            ));
        }
    }
    Ok(())
}

pub fn read_live_settings() -> Result<Value, AppError> {
    if let Some(settings) = read_gateway_settings()? {
        return Ok(settings);
    }
    let settings_file = settings_path();
    if !settings_file.exists() {
        return Err(AppError::localized(
            "agy.config.missing",
            "Antigravity 配置文件不存在",
            "Antigravity configuration files are missing",
        ));
    }
    let raw = fs::read(&settings_file).map_err(|e| AppError::io(&settings_file, e))?;
    let settings: Value = serde_json::from_slice(&raw).map_err(|e| {
        AppError::Config(crate::t!(
            format!("Invalid agy settings.json: {e}"),
            format!("agy settings.json 无效：{e}")
        ))
    })?;
    let model = settings.get("model").cloned().filter(|v| !v.is_null());
    Ok(json!({
        "env": {},
        "config": {
            "model": { "name": model.unwrap_or(Value::Null) }
        }
    }))
}

/// `config.json` 里开着的网关读回成行；没有文件、没开网关或没有 Key 时为 `None`。
/// 投影时自动补的 `x-goog-api-key`（值就是 Key）不读回，下次投影会再补上。
fn read_gateway_settings() -> Result<Option<Value>, AppError> {
    let path = gateway_config_path();
    let raw = match fs::read(&path) {
        Ok(raw) => raw,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(AppError::io(&path, error)),
    };
    let doc: Value = serde_json::from_slice(&raw).map_err(|e| {
        AppError::Config(crate::t!(
            format!("Invalid agy config.json: {e}"),
            format!("agy config.json 无效：{e}")
        ))
    })?;
    let Some(gateway) = doc.get("gateway").and_then(Value::as_object) else {
        return Ok(None);
    };
    let text = |value: Option<&Value>| {
        value
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|text| !text.is_empty())
            .map(str::to_string)
    };
    let Some(key) = text(gateway.get("apiKey")) else {
        return Ok(None);
    };
    if gateway.get("enabled").and_then(Value::as_bool) != Some(true) {
        return Ok(None);
    }
    let mut env = serde_json::Map::new();
    env.insert("GEMINI_API_KEY".into(), json!(key));
    if let Some(url) = text(gateway.get("url")) {
        env.insert("GOOGLE_GEMINI_BASE_URL".into(), json!(url));
    }
    let mut options = serde_json::Map::new();
    let protocol = text(gateway.get("wireProtocol"));
    // 投影只在 genai 协议下自动补 x-goog-api-key，所以也只在 genai 下不读回它。
    let auto_goog_header = protocol
        .as_deref()
        .is_none_or(|protocol| protocol == crate::live::project::agy::WIRE_GENAI);
    if let Some(protocol) = protocol {
        options.insert("wireProtocol".into(), json!(protocol));
    }
    let headers: serde_json::Map<String, Value> = gateway
        .get("customHeaders")
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
        .filter(|(name, value)| {
            !(auto_goog_header
                && name.eq_ignore_ascii_case("x-goog-api-key")
                && value.as_str() == Some(&key))
        })
        .map(|(name, value)| (name.clone(), value.clone()))
        .collect();
    if !headers.is_empty() {
        options.insert("customHeaders".into(), Value::Object(headers));
    }
    let models = doc.get("models");
    let ids: Vec<Value> = models
        .and_then(|models| models.get("list"))
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|entry| text(entry.get("modelId")).map(Value::String))
        .collect();
    // 条目上 agy 认的模型选项原样读回行的 `modelOptions`（投影的逆向，见 live::project::agy）。
    let mut model_options = serde_json::Map::new();
    for entry in models
        .and_then(|models| models.get("list"))
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let Some(id) = text(entry.get("modelId")) else {
            continue;
        };
        let mut own = serde_json::Map::new();
        if let Some(name) = text(entry.get("displayName")) {
            own.insert("displayName".into(), json!(name));
        }
        for key in ["maxTokens", "maxOutputTokens"] {
            if let Some(value) = entry.get(key).and_then(Value::as_u64).filter(|v| *v > 0) {
                own.insert(key.into(), json!(value));
            }
        }
        for key in ["supportsThinking", "supportsImages"] {
            if entry.get(key).and_then(Value::as_bool) == Some(true) {
                own.insert(key.into(), json!(true));
            }
        }
        if !own.is_empty() {
            model_options.insert(id, Value::Object(own));
        }
    }
    if !ids.is_empty() {
        options.insert("models".into(), Value::Array(ids));
        if !model_options.is_empty() {
            options.insert("modelOptions".into(), Value::Object(model_options));
        }
        if let Some(default) = text(models.and_then(|models| models.get("defaultModelId"))) {
            options.insert("defaultModel".into(), json!(default));
        }
    }
    if let Some(ca) = text(doc.get("caCertPath")) {
        options.insert("caCertPath".into(), json!(ca));
    }
    let mut settings = json!({ "env": env, "config": {} });
    if !options.is_empty() {
        settings["gateway"] = Value::Object(options);
    }
    Ok(Some(settings))
}

pub fn sync_mcp(id: &str, spec: Option<&Value>) -> Result<(), AppError> {
    if !is_initialized() {
        return Ok(());
    }
    let _guard = lock_config()?;
    let path = mcp_path();
    let mut document = read_mcp_document()?;
    if document.get("mcpServers").is_none() {
        document["mcpServers"] = json!({});
    }
    let servers = document["mcpServers"].as_object_mut().ok_or_else(|| {
        AppError::Config(
            crate::t!(
                "Invalid Antigravity mcpServers",
                "Antigravity mcpServers 无效"
            )
            .into(),
        )
    })?;
    if let Some(spec) = spec {
        let mut unified = spec.clone();
        if let Some(obj) = unified.as_object_mut() {
            if let Some(url) = obj.remove("serverUrl") {
                obj.entry("url").or_insert(url);
            }
            if !obj.contains_key("type") && obj.contains_key("url") {
                obj.insert("type".into(), json!("http"));
            }
        }
        crate::mcp::validate_server_spec(&unified)?;
        let spec = spec.as_object().ok_or_else(|| {
            AppError::Config(
                crate::t!("MCP configuration must be an object", "MCP 配置必须是对象").into(),
            )
        })?;
        if spec.get("type").and_then(Value::as_str) == Some("sse") {
            return Err(AppError::Config(
                crate::t!(
                    "Antigravity supports stdio and streamable HTTP, not SSE",
                    "Antigravity 支持 stdio 和流式 HTTP，不支持 SSE"
                )
                .into(),
            ));
        }
        let mut merged = servers.get(id).cloned().unwrap_or_else(|| json!({}));
        let target = merged.as_object_mut().ok_or_else(|| {
            AppError::Config(
                crate::t!("Invalid Antigravity MCP entry", "Antigravity MCP 条目无效").into(),
            )
        })?;
        for field in [
            "command",
            "args",
            "env",
            "url",
            "headers",
            "type",
            "serverUrl",
            "enabled",
            "disabled",
        ] {
            target.shift_remove(field);
        }
        target.extend(spec.clone());
        if let Some(url) = target.shift_remove("serverUrl") {
            target.entry("url").or_insert(url);
        }
        target.shift_remove("type");
        target.shift_remove("enabled");
        target.insert("disabled".into(), json!(false));
        servers.insert(id.into(), merged);
    } else if let Some(server) = servers.get_mut(id) {
        let object = server.as_object_mut().ok_or_else(|| {
            AppError::Config(
                crate::t!("Invalid Antigravity MCP entry", "Antigravity MCP 条目无效").into(),
            )
        })?;
        object.insert("disabled".into(), json!(true));
    } else {
        return Ok(());
    }
    let bytes = serde_json::to_vec_pretty(&document)
        .map_err(|source| AppError::JsonSerialize { source })?;
    crate::config::atomic_write_private(&path, &bytes)
}
fn read_mcp_document() -> Result<Value, AppError> {
    let path = mcp_path();
    let raw = match fs::read_to_string(&path) {
        Ok(raw) => raw,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(json!({"mcpServers":{}})),
        Err(e) => return Err(AppError::io(&path, e)),
    };
    if raw.trim().is_empty() {
        return Ok(json!({"mcpServers":{}}));
    }
    let value: Value = serde_json::from_str(&raw).map_err(|_| {
        AppError::Config(
            crate::t!("Invalid Antigravity MCP JSON", "Antigravity MCP JSON 无效").into(),
        )
    })?;
    if !value.is_object() || value.get("mcpServers").is_some_and(|v| !v.is_object()) {
        return Err(AppError::Config(
            crate::t!(
                "Invalid Antigravity MCP configuration",
                "Antigravity MCP 配置无效"
            )
            .into(),
        ));
    }
    Ok(value)
}
pub fn import_mcp(config: &mut crate::app_config::MultiAppConfig) -> Result<usize, AppError> {
    let document = read_mcp_document()?;
    let servers = config.mcp.servers.get_or_insert_with(Default::default);
    let mut changed = 0;
    for (id, native) in document
        .get("mcpServers")
        .and_then(Value::as_object)
        .into_iter()
        .flatten()
    {
        let mut spec = native.clone();
        let Some(object) = spec.as_object_mut() else {
            return Err(AppError::Config(
                crate::t!("Invalid Antigravity MCP entry", "Antigravity MCP 条目无效").into(),
            ));
        };
        let enabled = object
            .shift_remove("disabled")
            .and_then(|v| v.as_bool())
            .map(|v| !v)
            .unwrap_or(true);
        object.shift_remove("enabled");
        if let Some(url) = object.shift_remove("serverUrl") {
            object.entry("url").or_insert(url);
        }
        let transport = if object.get("command").is_some() {
            "stdio"
        } else {
            "http"
        };
        object.insert("type".into(), json!(transport));
        if let Some(existing) = servers.get_mut(id) {
            if existing.server != spec {
                continue;
            }
            if existing.apps.agy != enabled {
                existing.apps.agy = enabled;
                changed += 1;
            }
        } else {
            servers.insert(
                id.clone(),
                crate::app_config::McpServer {
                    id: id.clone(),
                    name: id.clone(),
                    server: spec,
                    apps: crate::app_config::McpApps {
                        agy: enabled,
                        ..Default::default()
                    },
                    description: None,
                    homepage: None,
                    docs: None,
                    tags: vec![],
                },
            );
            changed += 1;
        }
    }
    Ok(changed)
}

pub fn normalize_wire_protocol(value: &str) -> Result<&'static str, AppError> {
    match value.trim() {
        "genai" | "gemini" | "gemini_native" => Ok("genai"),
        "openai" | "openai_chat" => Ok("openai"),
        "anthropic" | "messages" => Ok("anthropic"),
        _ => Err(AppError::InvalidInput(
            crate::t!(
                "Antigravity wire protocol must be genai, openai or anthropic",
                "Antigravity 协议必须为 genai、openai 或 anthropic"
            )
            .into(),
        )),
    }
}
pub fn settings_from_fields(
    current: Option<&Value>,
    key: Option<&str>,
    url: Option<&str>,
    model: Option<&str>,
    protocol: Option<&str>,
) -> Result<Value, AppError> {
    let mut settings = current
        .cloned()
        .unwrap_or_else(|| json!({"env":{},"config":{}}));
    if !settings.is_object() {
        return Err(AppError::InvalidInput(
            crate::t!(
                "Antigravity settings must be an object",
                "Antigravity 设置必须是对象"
            )
            .into(),
        ));
    }
    if settings.get("env").is_none() {
        settings["env"] = json!({});
    }
    if !settings["env"].is_object()
        || settings
            .get("gateway")
            .is_some_and(|value| !value.is_object())
    {
        return Err(AppError::InvalidInput(
            crate::t!(
                "Antigravity env and gateway settings must be objects",
                "Antigravity env 和 gateway 配置必须是对象"
            )
            .into(),
        ));
    }
    if let Some(key) = key {
        settings["env"]["GEMINI_API_KEY"] = json!(key);
    }
    if let Some(url) = url {
        settings["env"]["GOOGLE_GEMINI_BASE_URL"] = json!(url);
    }
    if model.is_some() || protocol.is_some() {
        if settings.get("gateway").is_none() {
            settings["gateway"] = json!({});
        }
    }
    if let Some(model) = model.filter(|m| !m.trim().is_empty()) {
        settings["gateway"]["models"] = json!([model.trim()]);
        settings["gateway"]["defaultModel"] = json!(model.trim());
    }
    if let Some(protocol) = protocol {
        settings["gateway"]["wireProtocol"] = json!(normalize_wire_protocol(protocol)?);
    }
    live_settings_of(&settings, false)
}

/// Explicit provider activation may select its bound native Google account.
/// Run its async keychain work on a dedicated runtime, also when called from a TUI worker.
pub fn activate_provider(provider: &Provider, db: &crate::Database) -> Result<(), AppError> {
    // Settle an older live operation before changing native credentials.
    if let Err(error) = recover_on_startup(db) {
        if !crate::services::agy_account::activation::needs_choice(&error) {
            return Err(error);
        }
    }
    let account = is_official(provider)
        .then(|| {
            provider
                .meta
                .as_ref()
                .and_then(|m| m.managed_account_id_for("agy_oauth"))
        })
        .flatten();
    let Some(id) = account else {
        return write_provider(provider, Some((db, Some(&provider.id))));
    };
    std::thread::scope(|scope| {
        scope
            .spawn(move || {
                let runtime = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .map_err(|e| AppError::Message(e.to_string()))?;
                runtime.block_on(
                    crate::services::agy_account::AgyAccountManager::shared().activate_provider(
                        &id,
                        |activation_id| {
                            write_projection(
                                projection(provider)?,
                                Some((db, Some(&provider.id))),
                                false,
                                Some(activation_id),
                            )
                        },
                    ),
                )
            })
            .join()
            .map_err(|_| {
                AppError::Message(
                    crate::t!(
                        "Antigravity activation worker stopped",
                        "Antigravity 激活任务已停止"
                    )
                    .into(),
                )
            })?
    })
}

pub(crate) fn recover_on_startup(db: &crate::Database) -> Result<(), AppError> {
    let journal = crate::config::get_app_config_dir().join("auth/agy/provider-activation.json");
    let has_journal = journal
        .try_exists()
        .map_err(|error| AppError::io(&journal, error))?;
    let pending =
        match crate::mode::state::pending(&crate::live::engine::DeviceStore::for_device(), "agy") {
            Ok(pending) => pending,
            Err(error) if has_journal => return Err(error),
            // Without an account intent, keep the generic startup recovery's
            // existing diagnostic behavior for an unreadable shared state file.
            Err(_) => return Ok(()),
        };
    if !has_journal && pending.is_none() {
        return Ok(());
    }
    std::thread::scope(|scope| {
        scope
            .spawn(|| {
                let runtime = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .map_err(|e| AppError::Message(e.to_string()))?;
                runtime.block_on(
                    crate::services::agy_account::AgyAccountManager::shared()
                        .recover_with_live_state(db),
                )
            })
            .join()
            .map_err(|_| {
                AppError::Message(
                    crate::t!(
                        "Antigravity recovery worker stopped",
                        "Antigravity 恢复任务已停止"
                    )
                    .into(),
                )
            })?
    })
}

fn recover_native_activation_under_lease() -> Result<(), AppError> {
    let journal = crate::config::get_app_config_dir().join("auth/agy/provider-activation.json");
    if !journal
        .try_exists()
        .map_err(|error| AppError::io(&journal, error))?
    {
        return Ok(());
    }
    std::thread::spawn(|| {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|e| AppError::Message(e.to_string()))?;
        runtime.block_on(
            crate::services::agy_account::AgyAccountManager::shared()
                .recover_under_external_lease(),
        )
    })
    .join()
    .map_err(|_| {
        AppError::Message(
            crate::t!(
                "Antigravity recovery worker stopped",
                "Antigravity 恢复任务已停止"
            )
            .into(),
        )
    })?
}

#[cfg(test)]
pub(crate) fn write_activation_for_test(
    provider: &Provider,
    db: &crate::Database,
    id: &str,
) -> Result<(), AppError> {
    write_projection(
        projection(provider)?,
        Some((db, Some(&provider.id))),
        false,
        Some(id),
    )
}

pub(crate) fn live_gateway_enabled() -> bool {
    read_raw_config()
        .ok()
        .and_then(|v| v.pointer("/gateway/enabled").and_then(Value::as_bool))
        .unwrap_or(false)
}

#[cfg(test)]
mod input_tests {
    use super::*;

    #[test]
    fn agy_recovery_without_account_intent_keeps_shared_state_errors_in_generic_recovery() {
        let dir = tempfile::tempdir().unwrap();
        let _env = crate::test_support::TestEnvGuard::isolated(dir.path());
        let path = crate::live::engine::DeviceStore::for_device().state_path();
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, b"invalid shared state").unwrap();
        recover_on_startup(&crate::Database::memory().unwrap()).unwrap();
    }

    #[test]
    fn agy_field_edits_reject_malformed_nested_objects() {
        for value in [json!({"env":"bad"}), json!({"env":{},"gateway":[]})] {
            assert!(settings_from_fields(
                Some(&value),
                Some("key"),
                Some("https://example.test"),
                Some("model"),
                Some("openai")
            )
            .is_err());
        }
    }
}
