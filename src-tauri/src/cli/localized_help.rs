//! Translate authored Clap descriptions and framework headings without changing
//! command names, option spellings, possible values, or parser semantics.
use clap::Command;

pub fn localize_clap_command(mut command: Command) -> Command {
    if !crate::i18n::is_chinese() {
        return command;
    }
    command.build();
    if let Some(text) = command
        .get_about()
        .and_then(|v| description(&v.to_string()))
    {
        command = command.about(text);
    }
    if let Some(text) = command
        .get_long_about()
        .and_then(|v| description(&v.to_string()))
    {
        command = command.long_about(text);
    }
    if let Some(text) = command
        .get_after_long_help()
        .and_then(|value| description(&value.to_string()))
    {
        command = command.after_long_help(text);
    }
    command = command.mut_args(|mut arg| {
        if let Some(text) = arg.get_help().and_then(|v| description(&v.to_string())) {
            arg = arg.help(text);
        }
        if let Some(text) = arg
            .get_long_help()
            .and_then(|v| description(&v.to_string()))
        {
            arg = arg.long_help(text);
        }
        let mut metadata = Vec::new();
        let mut hide_possible_values = false;
        if !arg.is_hide_possible_values_set() {
            if let Some(values) = arg.get_value_parser().possible_values() {
                let labels: Vec<_> = values
                    .filter(|value| !value.is_hide_set())
                    .map(|value| match value.get_help() {
                        Some(help) => {
                            let original = help.to_string();
                            format!(
                                "{}：{}",
                                value.get_name(),
                                description(&original).unwrap_or(&original)
                            )
                        }
                        None => value.get_name().to_owned(),
                    })
                    .collect();
                if !labels.is_empty() {
                    metadata.push(format!("[可用值：{}]", labels.join("、")));
                    hide_possible_values = true;
                }
            }
        }
        if hide_possible_values {
            arg = arg.hide_possible_values(true);
        }
        if !arg.is_hide_default_value_set() && !arg.get_default_values().is_empty() {
            let values = arg
                .get_default_values()
                .iter()
                .map(|v| v.to_string_lossy())
                .collect::<Vec<_>>()
                .join(" ");
            metadata.push(format!("[默认值：{values}]"));
            arg = arg.hide_default_value(true);
        }
        if !arg.is_hide_env_set() {
            if let Some(name) = arg.get_env() {
                metadata.push(format!("[环境变量：{}]", name.to_string_lossy()));
                arg = arg.hide_env(true);
            }
        }
        if !metadata.is_empty() {
            let suffix = metadata.join(" ");
            let short = arg.get_help().map(ToString::to_string).unwrap_or_default();
            let long = arg
                .get_long_help()
                .map(ToString::to_string)
                .unwrap_or_else(|| short.clone());
            arg = arg
                .help(format!("{short}\n{suffix}"))
                .long_help(format!("{long}\n{suffix}"));
        }
        arg
    });
    let usage = command.render_usage().to_string();
    let usage = usage
        .strip_prefix("Usage: ")
        .unwrap_or(&usage)
        .replace("[OPTIONS]", "[选项]")
        .replace("[COMMAND]", "[命令]")
        .replace("<COMMAND>", "<命令>");
    command = command.override_usage(usage);
    let has_subcommands = command.get_subcommands().any(|s| !s.is_hide_set());
    let has_positionals = command
        .get_arguments()
        .any(|a| a.is_positional() && !a.is_hide_set());
    let has_options = command
        .get_arguments()
        .any(|a| !a.is_positional() && !a.is_hide_set());
    let mut template = String::from("{before-help}{about-with-newline}\n用法：{usage}\n");
    if has_subcommands {
        template.push_str("\n命令：\n{subcommands}");
    }
    if has_positionals {
        template.push_str("\n参数：\n{positionals}");
    }
    if has_options {
        template.push_str("\n选项：\n{options}");
    }
    template.push_str("{after-help}");
    command
        .help_template(template)
        .mut_subcommands(localize_clap_command)
}

/// Preserve Clap's English diagnostics and successful help/version rendering.
/// Chinese errors are built from typed context, never by replacing user text.
pub fn exit_clap_error(error: clap::Error) -> ! {
    if !crate::i18n::is_chinese() || is_help_or_version(&error) {
        error.exit();
    }
    use std::io::Write;
    let message = render_clap_error(&error);
    if error.use_stderr() {
        let _ = writeln!(std::io::stderr().lock(), "{message}");
    } else {
        let _ = writeln!(std::io::stdout().lock(), "{message}");
    }
    std::process::exit(error.exit_code())
}

fn is_help_or_version(error: &clap::Error) -> bool {
    use clap::error::ErrorKind;
    matches!(
        error.kind(),
        ErrorKind::DisplayHelp
            | ErrorKind::DisplayVersion
            | ErrorKind::DisplayHelpOnMissingArgumentOrSubcommand
    )
}

fn render_clap_error(error: &clap::Error) -> String {
    use clap::error::{ContextKind as C, ErrorKind as E};
    if !crate::i18n::is_chinese() || is_help_or_version(error) {
        return error.to_string();
    }
    let context = |key| {
        error
            .get(key)
            .map(|value| {
                // Keep identifiers and values intact, but do not execute terminal controls.
                value
                    .to_string()
                    .chars()
                    .map(|c| {
                        if c.is_control() {
                            c.escape_default().to_string()
                        } else {
                            c.to_string()
                        }
                    })
                    .collect::<String>()
            })
            .unwrap_or_default()
    };
    let arg = context(C::InvalidArg);
    let value = context(C::InvalidValue);
    let detail = match error.kind() {
        E::UnknownArgument => format!("无法识别的参数：{arg}"),
        E::InvalidSubcommand => format!("无法识别的子命令：{}", context(C::InvalidSubcommand)),
        E::InvalidValue => format!("参数 {arg} 的值无效：{value}"),
        E::ValueValidation => format!("参数 {arg} 的值未通过校验：{value}"),
        E::NoEquals => format!("参数 {arg} 必须使用 '=' 指定值。"),
        E::TooManyValues => format!("参数 {arg} 的值过多：{value}"),
        E::TooFewValues => format!(
            "参数 {arg} 的值不足，至少需要 {} 个，实际提供 {} 个。",
            context(C::MinValues),
            context(C::ActualNumValues)
        ),
        E::WrongNumberOfValues => format!(
            "参数 {arg} 需要 {} 个值，实际提供 {} 个。",
            context(C::ExpectedNumValues),
            context(C::ActualNumValues)
        ),
        E::ArgumentConflict => format!("参数 {arg} 不能与 {} 同时使用。", context(C::PriorArg)),
        E::MissingRequiredArgument => format!("缺少必填参数：{arg}"),
        E::MissingSubcommand => "缺少子命令。".to_owned(),
        E::Io => "读取命令行输入失败。".to_owned(),
        E::Format => "格式化命令行输出失败。".to_owned(),
        _ => "命令行参数无效。".to_owned(),
    };
    let mut message = format!("错误：{detail}");
    for (key, label) in [
        (C::ValidValue, "可用值"),
        (C::ValidSubcommand, "可用子命令"),
        (C::SuggestedArg, "建议参数"),
        (C::SuggestedSubcommand, "建议子命令"),
        (C::SuggestedValue, "建议值"),
    ] {
        let values = context(key);
        if !values.is_empty() {
            message.push_str(&format!("\n{label}：{values}"));
        }
    }
    if matches!(error.kind(), E::ValueValidation | E::Io | E::Format) {
        if let Some(source) = std::error::Error::source(error) {
            message.push_str(&format!("\n详细信息：{source}"));
        }
    }
    if let Some(usage) = error.get(C::Usage) {
        let usage = usage.to_string();
        let usage = usage
            .strip_prefix("Usage: ")
            .or_else(|| usage.strip_prefix("用法："))
            .unwrap_or(&usage);
        message.push_str(&format!("\n\n用法：{usage}"));
    }
    message.push_str("\n\n使用 --help 查看帮助。");
    message
}

fn description(text: &str) -> Option<&'static str> {
    // Clap short help trims the final period from doc comments.
    description_exact(text).or_else(|| description_exact(&format!("{text}.")))
}

fn description_exact(text: &str) -> Option<&'static str> {
    Some(match text {
        "API key used by the general template" => "general 模板使用的 API 密钥",
        "Access token used by the newapi template" => "newapi 模板使用的访问令牌",
        "Account ID (defaults to active account)" => "账号 ID（默认为当前账号）",
        "Account id to make default" => "要设为默认值的账号 ID",
        "Account id to remove" => "要移除的账号 ID",
        "Add a fallback model" => "添加备用模型",
        "Add a provider to the failover queue" => "将供应商加入故障转移队列",
        "Add a rule" => "添加规则",
        "Apply Jianguoyun preset settings" => "应用坚果云预设设置",
        "Automatic query interval in minutes; 0 disables automatic querying" => "自动查询间隔分钟数；0 表示关闭自动查询",
        "Backup ID to restore (from list)" => "要恢复的备份 ID（来自备份列表）",
        "Base URL used by the general and newapi templates" => "general 和 newapi 模板使用的基础 URL",
        "Check OpenClaw config health" => "检查 OpenClaw 配置健康状态",
        "Check for environment variable conflicts" => "检查环境变量冲突",
        "Check whether an allowed workspace file exists" => "检查允许的工作区文件是否存在",
        "Check whether supported app CLIs are installed locally" => "检查受支持应用的 CLI 是否已在本地安装",
        "Check whether the current S3 settings can connect successfully" => "检查当前 S3 设置是否能成功连接",
        "Check whether the current WebDAV settings can connect successfully" => "检查当前 WebDAV 设置是否能成功连接",
        "Clear OpenClaw config directory override" => "清除 OpenClaw 配置目录覆盖值",
        "Clear a memory file (writes empty content)" => "清空记忆文件（写入空内容）",
        "Clear a provider Usage Query configuration" => "清除供应商的用量查询配置",
        "Clear all fallback models" => "清除所有备用模型",
        "Clear all rules" => "清除所有规则",
        "Clear common config snippet for the selected app" => "清除所选应用的通用配置片段",
        "Clear stored S3 sync settings" => "清除已保存的 S3 同步设置",
        "Clear stored WebDAV sync settings" => "清除已保存的 WebDAV 同步设置",
        "Clear the completed marker so Claude onboarding can run again" => "清除完成标记，让 Claude 重新显示首次使用引导",
        "Clear the failover queue" => "清空故障转移队列",
        "Clear the saved proxy and fall back to environment proxy variables" => "清除已保存的代理，回退到代理环境变量",
        "Compatibility:\n  --json <SNIPPET>  Legacy alias for --snippet <SNIPPET>." => "兼容性：\n  --json <SNIPPET>  --snippet <SNIPPET> 的旧版别名。",
        "Configure the selected app's proxy route" => "配置所选应用的代理路由",
        "Create a backup of current configuration" => "创建当前配置的备份",
        "Create or update S3 sync settings" => "创建或更新 S3 同步设置",
        "Create or update WebDAV sync settings" => "创建或更新 WebDAV 同步设置",
        "Delete a daily memory file" => "删除每日记忆文件",
        "Delete a saved session" => "删除已保存的会话",
        "Directory containing openclaw.json" => "包含 openclaw.json 的目录",
        "Disable Claude plugin integration and sync current provider state" => "禁用 Claude 插件集成，并同步当前供应商状态",
        "Disable a memory blob (writes the corresponding `*_enabled = false`)" => "禁用记忆文件（写入对应的 `*_enabled = false`）",
        "Disable automatic failover for the selected app" => "为所选应用禁用自动故障转移",
        "Disable one app and switch visibility to manual mode" => "隐藏一个应用，并切换为手动可见性模式",
        "Disable the persisted proxy switch" => "禁用持久化代理开关",
        "Disable unified Codex session history" => "禁用统一 Codex 会话历史",
        "Download the current remote snapshot from S3" => "从 S3 下载当前远程快照",
        "Download the current remote snapshot from WebDAV" => "从 WebDAV 下载当前远程快照",
        "Enable Claude plugin integration and sync current provider state" => "启用 Claude 插件集成，并同步当前供应商状态",
        "Enable a memory blob (writes `memory_enabled` / `user_profile_enabled = true`)" => "启用记忆文件（写入 `memory_enabled` / `user_profile_enabled = true`）",
        "Enable automatic failover for the selected app" => "为所选应用启用自动故障转移",
        "Enable one app and switch visibility to manual mode" => "显示一个应用，并切换为手动可见性模式",
        "Enable the persisted proxy switch" => "启用持久化代理开关",
        "Enable unified Codex session history" => "启用统一 Codex 会话历史",
        "Examples:\n  cc-switch-tui start claude demo\n  cc-switch-tui start claude demo --dry-run\n  cc-switch-tui start claude demo -- --dangerously-skip-permissions" => "示例：\n  cc-switch-tui start claude demo\n  cc-switch-tui start claude demo --dry-run\n  cc-switch-tui start claude demo -- --dangerously-skip-permissions",
        "Examples:\n  cc-switch-tui start codex demo\n  cc-switch-tui start codex demo --shared-sessions\n  cc-switch-tui start codex demo --dry-run\n  cc-switch-tui start codex demo -- --model gpt-5.4" => "示例：\n  cc-switch-tui start codex demo\n  cc-switch-tui start codex demo --shared-sessions\n  cc-switch-tui start codex demo --dry-run\n  cc-switch-tui start codex demo -- --model gpt-5.4",
        "Export configuration to file" => "将配置导出到文件",
        "External file path to restore from" => "用于恢复的外部文件路径",
        "Extract a common config snippet from a provider or settings payload" => "从供应商或设置数据中提取通用配置片段",
        "Format a common config snippet and print the normalized result" => "格式化通用配置片段并输出规范化结果",
        "Get or set the TUI language" => "查看或设置 TUI 语言",
        "Hermes memory blob (MEMORY.md / USER.md) operations" => "操作 Hermes 记忆文件（MEMORY.md / USER.md）",
        "Import configuration from file" => "从文件导入配置",
        "Inline JSON object" => "内联 JSON 对象",
        "Inline content (takes precedence over stdin)" => "内联内容（优先于标准输入）",
        "Inline file content" => "内联文件内容",
        "Inline settingsConfig JSON payload to extract from" => "用于提取的内联 settingsConfig JSON 数据",
        "Inline snippet text (Claude/Gemini/OpenCode/OpenClaw: JSON object; Codex: TOML)" => "内联配置片段（Claude/Gemini/OpenCode/OpenClaw 使用 JSON 对象；Codex 使用 TOML）",
        "Inline snippet text (Claude/Gemini/OpenCode: JSON object; Codex: TOML)" => "内联配置片段（Claude/Gemini/OpenCode 使用 JSON 对象；Codex 使用 TOML）",
        "Input file path" => "输入文件路径",
        "Insert a fallback model before a 1-based list index; use len+1 to append" => "在从 1 开始的索引前插入备用模型；使用 len+1 追加",
        "Insert a rule before a 1-based list index; use len+1 to append" => "在从 1 开始的索引前插入规则；使用 len+1 追加",
        "Install managed shell completions for bash or zsh" => "为 bash 或 zsh 安装托管补全",
        "JavaScript code for the Usage Query request/extractor" => "用量查询请求和数据提取的 JavaScript 代码",
        "List all relevant environment variables" => "列出所有相关环境变量",
        "List allowed OpenClaw workspace files" => "列出允许的 OpenClaw 工作区文件",
        "List daily memory files" => "列出每日记忆文件",
        "List fallback models" => "列出备用模型",
        "List providers that can be added to the failover queue" => "列出可加入故障转移队列的供应商",
        "List queued failover providers" => "列出故障转移队列中的供应商",
        "List rules" => "列出规则",
        "List saved assistant sessions" => "列出已保存的助手会话",
        "List signed-in ChatGPT accounts" => "列出已登录的 ChatGPT 账号",
        "List signed-in xAI accounts" => "列出已登录的 xAI 账号",
        "Manage ChatGPT Codex OAuth accounts (same as the bare `auth` subcommands)" => "管理 ChatGPT Codex OAuth 账号（与直接使用 `auth` 子命令相同）",
        "Manage Codex official login preservation for direct provider switches" => "管理直连切换供应商时的 Codex 官方登录保留设置",
        "Manage OpenClaw agents defaults" => "管理 OpenClaw 智能体默认设置",
        "Manage OpenClaw config directory override" => "管理 OpenClaw 配置目录覆盖设置",
        "Manage OpenClaw config, workspace, and daily memory" => "管理 OpenClaw 配置、工作区和每日记忆",
        "Manage OpenClaw daily memory files" => "管理 OpenClaw 每日记忆文件",
        "Manage OpenClaw env config" => "管理 OpenClaw 环境配置",
        "Manage OpenClaw tools config" => "管理 OpenClaw 工具配置",
        "Manage OpenClaw workspace files" => "管理 OpenClaw 工作区文件",
        "Manage S3-compatible sync settings and operations" => "管理 S3 兼容同步设置和操作",
        "Manage WebDAV sync settings and operations" => "管理 WebDAV 同步设置和操作",
        "Manage common configuration snippet (per app)" => "按应用管理通用配置片段",
        "Manage fallback model list" => "管理备用模型列表",
        "Manage runtime defaults" => "管理运行时默认设置",
        "Manage the persistent global outbound proxy" => "管理持久化的全局出站代理",
        "Manage tools allow rules" => "管理工具允许规则",
        "Manage tools deny rules" => "管理工具拒绝规则",
        "Manage unified Codex session history" => "管理统一 Codex 会话历史",
        "Manage visible apps shown in the TUI" => "管理 TUI 中的可见应用",
        "Manage xAI (Grok) OAuth accounts" => "管理 xAI (Grok) OAuth 账号",
        "Mark Claude onboarding as completed and skip the first-run prompt" => "将 Claude 首次使用引导标为完成，并跳过首次运行提示",
        "Migrate existing official Codex sessions into the shared bucket" => "将已有 Codex 官方会话迁入共享目录",
        "Migrate legacy V1 remote data to V2 protocol" => "将旧版 V1 远程数据迁移到 V2 协议",
        "Move a queued provider up or down" => "向上或向下移动队列中的供应商",
        "Open the Hermes memories directory in the system file manager" => "在系统文件管理器中打开 Hermes 记忆目录",
        "Open the OpenClaw daily memory directory in the system file manager" => "在系统文件管理器中打开 OpenClaw 每日记忆目录",
        "Open the OpenClaw workspace directory in the system file manager" => "在系统文件管理器中打开 OpenClaw 工作区目录",
        "Optional custom name for the backup" => "可选的备份自定义名称",
        "Optional proxy password" => "可选的代理密码",
        "Optional proxy username" => "可选的代理用户名",
        "Output file path" => "输出文件路径",
        "Override listen address for this run only" => "仅为本次运行覆盖监听地址",
        "Override listen port for this run only" => "仅为本次运行覆盖监听端口",
        "Preserve the Codex official login on future direct third-party switches" => "之后直连切换到第三方时保留 Codex 官方登录",
        "Primary model id" => "主模型 ID",
        "Print daemon status (running, worker pid, restart count)" => "显示守护进程状态（运行状态、工作进程 ID、重启次数）。",
        "Print messages for a session" => "输出指定会话的消息",
        "Print the content of a memory file to stdout" => "将记忆文件内容输出到标准输出",
        "Provider ID to extract from; defaults to the current provider" => "来源供应商 ID；默认为当前供应商",
        "Provider ID to inspect" => "要查看的供应商 ID",
        "Provider ID to update" => "要更新的供应商 ID",
        "Proxy URL (http, https, socks5, or socks5h)" => "代理 URL（http、https、socks5 或 socks5h）",
        "Read JSON object from file" => "从文件读取 JSON 对象",
        "Read settingsConfig JSON payload from file" => "从文件读取 settingsConfig JSON 数据",
        "Read snippet text from file using the selected app's format rules" => "按所选应用的格式规则从文件读取配置片段",
        "Reauthenticate this local account while preserving provider bindings" => "重新认证此本地账号，同时保留供应商绑定",
        "Remove a ChatGPT account" => "移除 ChatGPT 账号",
        "Remove a fallback model by exact value" => "按精确值移除备用模型",
        "Remove a provider from the failover queue" => "从故障转移队列移除供应商",
        "Remove a rule by exact value" => "按精确值移除规则",
        "Remove all ChatGPT Codex OAuth authentication data" => "移除所有 ChatGPT Codex OAuth 认证数据",
        "Remove all xAI OAuth authentication data" => "移除所有 xAI OAuth 认证数据",
        "Remove an xAI account" => "移除 xAI 账号",
        "Remove managed shell completions for bash or zsh" => "移除 bash 或 zsh 的托管补全",
        "Remove one env key" => "移除一个环境键",
        "Remove one fallback model by 1-based list index" => "按从 1 开始的列表索引移除备用模型",
        "Remove one rule by 1-based list index" => "按从 1 开始的列表索引移除规则",
        "Replace OpenClaw agents defaults from JSON" => "使用 JSON 替换 OpenClaw 智能体默认设置",
        "Replace OpenClaw env config from JSON" => "使用 JSON 替换 OpenClaw 环境配置",
        "Replace OpenClaw tools config from JSON" => "使用 JSON 替换 OpenClaw 工具配置",
        "Replace the Codex official login on future direct third-party switches" => "之后直连切换到第三方时替换 Codex 官方登录",
        "Replace the visible app list and switch visibility to manual mode" => "替换可见应用列表，并切换为手动模式",
        "Reset Codex rate limit quota using a banked reset credit" => "使用已存的重置额度重置 Codex 速率限制配额",
        "Reset to default configuration" => "重置为默认配置",
        "Resolve against a specific provider instead of --app" => "在指定供应商中查找，而非 --app 选定的应用",
        "Restore from a backup" => "从备份恢复",
        "Restore migrated official Codex sessions from backups" => "从备份恢复已迁移的 Codex 官方会话",
        "Resume a session using its saved resume command" => "使用已保存的恢复命令继续会话",
        "Save a global outbound proxy" => "保存全局出站代理",
        "Scan a specific provider instead of --app" => "扫描指定供应商，而非 --app 选定的应用",
        "Script timeout in seconds" => "脚本超时秒数",
        "Search daily memory files" => "搜索每日记忆文件",
        "Search full conversation content across all sessions" => "搜索所有会话的完整对话内容",
        "Search query (case-insensitive, matches message content)" => "搜索词（不区分大小写，匹配消息内容）",
        "Session id or unique id prefix. Also accepts provider/id" => "会话 ID 或唯一的 ID 前缀；也支持 provider/id。",
        "Set OpenClaw config directory override" => "设置 OpenClaw 配置目录覆盖值",
        "Set a fallback model by 1-based list index" => "按从 1 开始的列表索引设置备用模型",
        "Set a provider Usage Query configuration" => "设置供应商的用量查询配置",
        "Set a rule by 1-based list index" => "按从 1 开始的列表索引设置规则",
        "Set a runtime field" => "设置运行时字段",
        "Set common config snippet for the selected app" => "设置所选应用的通用配置片段",
        "Set one env key to a JSON value, or a string when parsing fails" => "将环境键设置为 JSON 值；解析失败时使用字符串",
        "Set or clear primary model" => "设置或清除主模型",
        "Set or clear tools profile" => "设置或清除工具配置档",
        "Set the default ChatGPT account" => "设置默认 ChatGPT 账号",
        "Set the default xAI account" => "设置默认 xAI 账号",
        "Set the global proxy listen address" => "设置全局代理监听地址",
        "Set the selected app's daemon worker listen port" => "设置所选应用的守护工作进程监听端口",
        "Set visible apps mode" => "设置可见应用模式",
        "Show ChatGPT Codex OAuth authentication status" => "显示 ChatGPT Codex OAuth 认证状态",
        "Show OpenClaw agents defaults" => "显示 OpenClaw 智能体默认设置",
        "Show OpenClaw config paths" => "显示 OpenClaw 配置路径",
        "Show OpenClaw env config" => "显示 OpenClaw 环境配置",
        "Show OpenClaw tools config" => "显示 OpenClaw 工具配置",
        "Show a provider Usage Query configuration" => "显示供应商的用量查询配置",
        "Show automatic failover status and queue" => "显示自动故障转移状态和队列",
        "Show character limits and enable flags for both memory blobs" => "显示两类记忆的字符限制和启用状态",
        "Show configuration file path" => "显示配置文件路径",
        "Show current Claude plugin integration setting" => "显示当前 Claude 插件集成设置",
        "Show current OpenClaw config directory" => "显示当前 OpenClaw 配置目录",
        "Show current S3 sync settings" => "显示当前 S3 同步设置",
        "Show current WebDAV sync settings" => "显示当前 WebDAV 同步设置",
        "Show current common config snippet" => "显示当前通用配置片段",
        "Show current configuration" => "显示当前配置",
        "Show current onboarding skip setting" => "显示当前首次使用引导跳过设置",
        "Show current proxy configuration and routes" => "显示当前代理配置和路由",
        "Show daily memory file content" => "显示每日记忆文件内容",
        "Show managed shell completions status for bash or zsh" => "显示 bash 或 zsh 的托管补全状态",
        "Show persisted cc-switch-tui settings" => "显示已保存的 cc-switch-tui 设置",
        "Show session metadata and messages" => "显示会话元数据和消息",
        "Show the path to the daemon log file" => "显示守护进程日志文件路径。",
        "Show the saved outbound proxy and effective source" => "显示已保存的出站代理及生效来源",
        "Show unified Codex session history setting" => "显示统一 Codex 会话历史设置",
        "Show visible app settings" => "显示可见应用设置",
        "Show whether direct third-party switches preserve the Codex official login" => "显示直连切换到第三方时是否保留 Codex 官方登录",
        "Show workspace file content" => "显示工作区文件内容",
        "Show xAI OAuth authentication status" => "显示 xAI OAuth 认证状态",
        "Show, enable, or disable Claude plugin integration" => "查看、启用或禁用 Claude 插件集成",
        "Show, skip, or require Claude onboarding" => "查看、跳过或要求 Claude 首次使用引导",
        "Sign in to ChatGPT with the Codex OAuth device flow" => "使用 Codex OAuth 设备流程登录 ChatGPT",
        "Sign in to xAI with the OAuth device flow (opens a verification URL)" => "使用 OAuth 设备流程登录 xAI（打开验证网址）",
        "Specific credit ID to consume (defaults to earliest expiring)" => "要消耗的额度 ID（默认选择最早到期的额度）",
        "Start the local proxy in the foreground for debugging" => "在前台启动本地代理以进行调试",
        "Sync a specific provider instead of --app" => "同步指定供应商，而非 --app 选定的应用",
        "Sync local session logs into usage statistics" => "将本地会话日志同步到用量统计",
        "Tell the running daemon to stop the worker (if any) and exit" => "通知运行中的守护进程停止工作进程（若存在）并退出。",
        "The ccswitch://v1/import?... URL to import" => "要导入的 ccswitch://v1/import?... URL",
        "Unset a runtime field" => "清除运行时字段",
        "Upload the current local snapshot to S3" => "将当前本地快照上传到 S3",
        "Upload the current local snapshot to WebDAV" => "将当前本地快照上传到 WebDAV",
        "User ID used by the newapi template" => "newapi 模板使用的用户 ID",
        "Validate configuration file" => "验证配置文件",
        "Write content into a memory file\n\nIf `--content` is omitted, the new content is read from stdin." => "向记忆文件写入内容\n\n省略 `--content` 时，从标准输入读取新内容。",
        "Write daily memory content, reading stdin when --content is omitted" => "写入每日记忆内容；省略 --content 时读取标准输入",
        "Write workspace file content, reading stdin when --content is omitted" => "写入工作区文件内容；省略 --content 时读取标准输入",
        "Provider API format (Claude: anthropic|openai_chat|openai_responses|gemini_native; Codex: responses|chat|anthropic; Antigravity: genai|openai|anthropic)" => "供应商 API 格式（Claude：anthropic|openai_chat|openai_responses|gemini_native；Codex：responses|chat|anthropic；Antigravity：genai|openai|anthropic）",
        "Start the supervisor daemon. Without --detach, runs in the foreground (useful for debugging or running under systemd / launchd)" => "启动监督守护进程；不使用 --detach 时在前台运行（适合调试或由 systemd／launchd 管理）",
        "Write content into a memory file" => "写入记忆文件内容",
        "Manage Antigravity native Google subscription accounts" => "管理 Antigravity 原生 Google 订阅账号",
        "Show native Antigravity sign-in status without importing it" => "查看 Antigravity 原生登录状态，不自动导入",
        "List explicitly collected Google accounts" => "列出已显式收录的 Google 账号",
        "Sign in through the installed agy CLI's own Google OAuth flow" => "通过已安装的 agy CLI 原生 Google OAuth 流程登录",
        "Collect the account already signed in through Antigravity CLI or Desktop" => "收录 Antigravity CLI 或桌面端当前已登录的账号",
        "Switch Antigravity's native sign-in; restart existing Desktop sessions afterwards" => "切换 Antigravity 原生登录；切换后请重启已有桌面会话",
        "Remove only this manager's copy, leaving Antigravity signed in" => "仅删除本管理器的账号副本，保留 Antigravity 原生登录",
        "Manage coding assistant configurations" => "管理编程助手配置",
        "Unified management for Claude Code, Codex, Antigravity, Gemini, Grok Build, OpenCode, Hermes, OpenClaw, and Pi provider configurations, MCP servers, skills, prompts, local proxy routes, and environment checks.\n\nRun without arguments to enter interactive mode." => "统一管理 Claude Code、Codex、Antigravity、Gemini、Grok Build、OpenCode、Hermes、OpenClaw 和 Pi 的供应商配置、MCP 服务器、技能、提示词、本地代理路由及环境检查。\n\n不带参数运行即可进入交互模式。",
        "Unified management for Claude Code, Codex, Antigravity, Gemini, Grok Build, OpenCode, Hermes, OpenClaw, and Pi provider configurations, MCP servers, skills, prompts, local proxy routes, and environment checks.  Run without arguments to enter interactive mode." => "统一管理 Claude Code、Codex、Antigravity、Gemini、Grok Build、OpenCode、Hermes、OpenClaw 和 Pi 的供应商配置、MCP 服务器、技能、提示词、本地代理路由及环境检查。\n\n不带参数运行即可进入交互模式。",
        "Specify the application type" => "指定应用类型",
        "Enable verbose output" => "启用详细输出",
        "Manage ChatGPT/Codex, xAI and Antigravity accounts" => "管理 ChatGPT/Codex、xAI 和 Antigravity 账号",
        "Manage providers (list, switch, export, speedtest, stream-check, fetch-models, quota)" => "管理供应商（列表、切换、导出、测速、流式检查、模型查询、额度）",
        "Switch to a provider (shortcut for `provider switch <id>`)" => "切换供应商（`provider switch <id>` 的快捷方式）",
        "Manage MCP servers (list, add, edit, delete, sync)" => "管理 MCP 服务器（列表、添加、编辑、删除、同步）",
        "Manage prompts (list, current, live, import, activate, create, rename, edit)" => "管理提示词（列表、当前项、应用文件、导入、激活、创建、重命名、编辑）",
        "Manage skills and skill repositories" => "管理技能及技能仓库",
        "Manage configuration, backups, common snippets, and WebDAV sync" => "管理配置、备份、公共片段及 WebDAV 同步",
        "Manage local multi-app proxy" => "管理多应用本地代理",
        "Manage persisted UI and integration settings" => "管理界面和集成设置",
        "Manage automatic failover and provider queue" => "管理自动故障转移及供应商队列",
        "Manage saved assistant sessions" => "管理已保存的助手会话",
        "Hermes-specific commands (memory blobs etc.)" => "Hermes 专用命令（记忆文件等）",
        "Start an app with a provider selector without switching the global current provider" => "使用指定供应商启动应用，不切换全局当前供应商",
        "Manage the cc-switch-tui supervisor daemon (start/stop/status/logs)" => "管理 cc-switch-tui 守护进程（启动、停止、状态、日志）",
        "Manage environment variables and local CLI tool checks" => "管理环境变量及本地 CLI 工具检查",
        "Import a resource (provider/mcp/prompt/skill) from a ccswitch-tui:// or legacy ccswitch:// deep link URL" => "从 ccswitch-tui:// 或旧版 ccswitch:// 深链导入资源（供应商、MCP、提示词、技能）",
        "Update cc-switch-tui binary to latest release" => "将 cc-switch-tui 更新至最新版本",
        "Enter interactive mode" => "进入交互模式",
        "Generate, install, inspect, or uninstall shell completions" => "生成、安装、查看或卸载 shell 补全",
        "Print help" => "显示帮助",
        "Print help (see more with '--help')" => "显示帮助（使用 '--help' 查看更多）",
        "Print help (see a summary with '-h')" => "显示帮助（使用 '-h' 查看摘要）",
        "Print version" => "显示版本",
        "Print this message or the help of the given subcommand(s)" => "显示本帮助或指定子命令的帮助",
        "List all MCP servers" => "列出全部 MCP 服务器",
        "Add a new MCP server (interactive)" => "交互式添加 MCP 服务器",
        "Edit an MCP server" => "编辑 MCP 服务器",
        "Server ID to edit" => "要编辑的服务器 ID",
        "Delete an MCP server" => "删除 MCP 服务器",
        "Server ID to delete" => "要删除的服务器 ID",
        "Enable an MCP server for specific app(s)" => "为指定应用启用 MCP 服务器",
        "Server ID to enable" => "要启用的服务器 ID",
        "Target apps. Accepts repeated values or comma-separated backend ids." => "目标应用；可重复指定或使用逗号分隔的应用标识。",
        "Disable an MCP server for specific app(s)" => "为指定应用禁用 MCP 服务器",
        "Server ID to disable" => "要禁用的服务器 ID",
        "Replace the app matrix for an MCP server" => "替换 MCP 服务器的启用应用列表",
        "Server ID to update" => "要更新的服务器 ID",
        "Complete enabled app list for this server" => "此服务器完整的启用应用列表",
        "Validate a command is in PATH" => "验证命令是否位于 PATH 中",
        "Command to validate" => "要验证的命令",
        "Sync MCP configuration across all supported apps" => "跨所有受支持的应用同步 MCP 配置",
        "Import MCP servers from all supported apps" => "从所有受支持的应用导入 MCP 服务器",
        "List all prompt presets" => "列出全部提示词预设",
        "Show current active prompt" => "显示当前激活的提示词",
        "Show the current live prompt file content" => "显示当前应用提示词文件内容",
        "Import the current live prompt file as an inactive preset" => "将当前应用提示词文件导入为未激活预设",
        "Activate a prompt preset" => "激活提示词预设",
        "Prompt preset ID" => "提示词预设 ID",
        "Deactivate the current active prompt" => "停用当前激活的提示词",
        "Create a new prompt preset" => "创建提示词预设",
        "Prompt preset name" => "提示词预设名称",
        "Prompt preset name (legacy positional form)" => "提示词预设名称（旧版位置参数形式）",
        "Prompt preset description" => "提示词预设说明",
        "Edit a prompt preset" => "编辑提示词预设",
        "Rename a prompt preset" => "重命名提示词预设",
        "Existing prompt preset ID" => "现有提示词预设 ID",
        "New prompt preset ID" => "新的提示词预设 ID",
        "New prompt name" => "新的提示词名称",
        "New prompt description" => "新的提示词说明",
        "New prompt name (legacy positional form)" => "新的提示词名称（旧版位置参数形式）",
        "Delete a prompt preset" => "删除提示词预设",
        "Show prompt content" => "显示提示词内容",
        "Manage Pi's native SYSTEM.md or APPEND_SYSTEM.md" => "管理 Pi 原生 SYSTEM.md 或 APPEND_SYSTEM.md",
        "Manage Pi's native slash-command prompt templates" => "管理 Pi 原生斜杠命令提示词模板",
        "APPEND_SYSTEM.md (recommended)" => "APPEND_SYSTEM.md（推荐）",
        "SYSTEM.md (replaces Pi's built-in system prompt)" => "SYSTEM.md（替换 Pi 内置系统提示词）",
        "Show a native Pi system prompt file" => "显示 Pi 原生系统提示词文件",
        "Edit a native Pi system prompt file" => "编辑 Pi 原生系统提示词文件",
        "Delete a native Pi system prompt file" => "删除 Pi 原生系统提示词文件",
        "List Pi prompt templates" => "列出 Pi 提示词模板",
        "Show a Pi prompt template" => "显示 Pi 提示词模板",
        "Create a Pi prompt template" => "创建 Pi 提示词模板",
        "Edit or rename a Pi prompt template" => "编辑或重命名 Pi 提示词模板",
        "Delete a Pi prompt template" => "删除 Pi 提示词模板",
        "List installed skills (from SSOT + database state)" => "列出已安装技能（来自统一技能源及数据库状态）",
        "Discover available skills (from enabled repos)" => "发现可用技能（来自已启用的仓库）",
        "Optional query filter (matches name/directory)" => "可选的搜索条件（匹配名称或目录）",
        "Search the public skills.sh marketplace" => "搜索公开的 skills.sh 技能市场",
        "Search query" => "搜索内容",
        "Maximum number of results to show" => "最多显示的结果数",
        "Result offset for pagination" => "分页结果偏移量",
        "Install a skill (SSOT -> app skills dir)" => "安装技能（统一技能源 → 应用技能目录）",
        "Skill directory name or full key (owner/name:directory)" => "技能目录名或完整标识（owner/name:directory）",
        "Manually check installed repository-backed skills for updates" => "手动检查已安装仓库技能的更新",
        "Manually update one repository-backed skill or every detected update" => "手动更新单个仓库技能或全部已发现的更新",
        "Installed skill directory or id" => "已安装技能的目录或 ID",
        "Update every skill reported by a fresh manual check" => "更新本次手动检查发现的全部技能",
        "Uninstall a skill (remove from SSOT and app dirs)" => "卸载技能（从统一技能源及应用目录移除）",
        "Skill directory or id" => "技能目录或 ID",
        "Enable a skill for the selected app" => "为所选应用启用技能",
        "Disable a skill for the selected app" => "为所选应用禁用技能",
        "Replace the app matrix for a skill" => "替换技能的启用应用列表",
        "Complete enabled app list for this skill" => "此技能完整的启用应用列表",
        "Sync enabled skills to app skills dirs" => "将已启用技能同步至应用技能目录",
        "Scan unmanaged skills in app skills dirs" => "扫描应用技能目录中的未托管技能",
        "Import unmanaged skills from app skills dirs into SSOT" => "将应用目录中的未托管技能导入统一技能源",
        "Enabled apps for every imported skill. Defaults to the apps where each skill was found." => "为各导入技能启用的应用；默认使用发现该技能的应用。",
        "One or more skill directories to import" => "要导入的一个或多个技能目录",
        "Show skill information" => "显示技能信息",
        "Get or set the skills sync method (auto|symlink|copy)" => "查看或设置技能同步方式（auto|symlink|copy）",
        "Optional method to set (omit to show current)" => "要设置的可选同步方式（省略则显示当前值）",
        "Get or change the managed Skills storage location" => "查看或更改托管技能的存储位置",
        "Optional location to set (omit to show current)" => "要设置的可选位置（省略则显示当前值）",
        "Manage skill repositories" => "管理技能仓库",
        "List all repositories" => "列出全部仓库",
        "Add a repository" => "添加仓库",
        "Repository (GitHub URL or owner/name[@branch])" => "仓库（GitHub URL 或 owner/name[@branch]）",
        "Remove a repository" => "移除仓库",
        "Repository (GitHub URL or owner/name)" => "仓库（GitHub URL 或 owner/name）",
        "Enable a repository without changing its branch" => "启用仓库，不更改其分支",
        "Disable a repository without changing its branch" => "禁用仓库，不更改其分支",
        "Use ANTHROPIC_AUTH_TOKEN (default)" => "使用 ANTHROPIC_AUTH_TOKEN（默认）",
        "Use ANTHROPIC_API_KEY" => "使用 ANTHROPIC_API_KEY",
        "List all providers" => "列出全部供应商",
        "Show current provider" => "显示当前供应商",
        "Switch to a provider" => "切换供应商",
        "Provider ID to switch to" => "要切换到的供应商 ID",
        "Add a new provider (non-interactive; use the TUI for interactive add)" => "添加供应商（非交互式；交互式添加请使用 TUI）",
        "Provider template to apply before creation" => "创建时使用的供应商模板",
        "Provider display name (required)" => "供应商显示名称（必填）",
        "Explicit provider ID (default: generated from the name)" => "指定供应商 ID（默认由名称生成）",
        "API endpoint base URL for provider field mode" => "供应商字段模式的 API 基础 URL",
        "API key or token for provider field mode" => "供应商字段模式的 API 密钥或令牌",
        "Default model for provider field mode (optional)" => "供应商字段模式的默认模型（可选）",
        "Claude Haiku role model ([1M] is ignored because Haiku does not support it)" => "Claude Haiku 角色模型（Haiku 不支持 [1M]，此标记会被忽略）",
        "Claude Sonnet role model (append [1M] to enable 1M context)" => "Claude Sonnet 角色模型（添加 [1M] 启用百万上下文）",
        "Claude Opus role model (append [1M] to enable 1M context)" => "Claude Opus 角色模型（添加 [1M] 启用百万上下文）",
        "Claude Fable role model (append [1M] to enable 1M context)" => "Claude Fable 角色模型（添加 [1M] 启用百万上下文）",
        "Claude Subagent role model (append [1M] to enable 1M context)" => "Claude Subagent 角色模型（添加 [1M] 启用百万上下文）",
        "Raw settings_config as a JSON string (any app, advanced use)" => "以 JSON 字符串提供原始 settings_config（适用于任意应用，高级用法）",
        "Raw settings_config read from a JSON file (any app, advanced use)" => "从 JSON 文件读取原始 settings_config（适用于任意应用，高级用法）",
        "Website URL (optional)" => "网站 URL（可选）",
        "Notes (optional)" => "备注（可选）",
        "Sort index (optional)" => "排序索引（可选）",
        "Claude API-key field, or Codex Anthropic upstream auth field" => "Claude API 密钥字段，或 Codex Anthropic 上游认证字段",
        "Provider API format (Claude: anthropic|openai_chat|openai_responses|gemini_native; Codex: responses|chat|anthropic)" => "供应商 API 格式（Claude：anthropic|openai_chat|openai_responses|gemini_native；Codex：responses|chat|anthropic）",
        "Emulate the Claude Code client for a Codex Anthropic upstream" => "为 Codex Anthropic 上游模拟 Claude Code 客户端",
        "Override max_tokens for a Codex Anthropic upstream" => "覆盖 Codex Anthropic 上游的 max_tokens",
        "Attach the app-level common config snippet (Codex/Gemini)" => "附加应用级公共配置片段（Codex/Gemini）",
        "Managed account ID for the selected OAuth template (codex-oauth or xai-oauth). Required for Claude's codex-oauth template; optional for Grok Build/Antigravity, which use the default account or an existing login" => "所选 OAuth 模板（codex-oauth 或 xai-oauth）的托管账号 ID。Claude 的 codex-oauth 模板必填；Grok Build/Antigravity 可选，默认使用托管账号或已有的登录",
        "Enable Codex fast mode (codex-oauth template)" => "启用 Codex 快速模式（codex-oauth 模板）",
        "Edit a provider" => "编辑供应商",
        "Provider ID to edit" => "要编辑的供应商 ID",
        "Delete a provider" => "删除供应商",
        "Provider ID to delete" => "要删除的供应商 ID",
        "Duplicate a provider" => "复制供应商",
        "Provider ID to duplicate" => "要复制的供应商 ID",
        "Edit copied provider fields before saving" => "保存前编辑复制后的供应商字段",
        "Import providers from the current live app config" => "从当前应用配置导入供应商",
        "Remove a provider from additive live app config without deleting it" => "从增量式应用配置中移除供应商，不删除其记录",
        "Provider ID to remove from live config" => "要从应用配置移除的供应商 ID",
        "Set the default provider/model for apps that support it" => "为支持的应用设置默认供应商或模型",
        "Provider ID to set as default" => "要设为默认的供应商 ID",
        "OpenClaw model ID to set as primary; defaults to the first live model" => "要设为主要模型的 OpenClaw 模型 ID；默认使用应用中的第一个模型",
        "Test provider endpoint speed" => "测试供应商端点速度",
        "Provider ID to test" => "要测试的供应商 ID",
        "Check provider endpoint connectivity (not model inference)" => "检查供应商端点连通性（不测试模型推理）",
        "Provider ID to check" => "要检查的供应商 ID",
        "Fetch remote model list for a provider" => "获取供应商的远程模型列表",
        "Provider ID to query" => "要查询的供应商 ID",
        "Base URL to query without saving a provider" => "不保存供应商而直接查询的基础 URL",
        "API key for the one-off request" => "本次请求使用的 API 密钥",
        "Authentication/header strategy for the one-off request" => "本次请求的认证及请求头策略",
        "Query provider quota or usage" => "查询供应商额度或用量",
        "Work with the provider pool every app draws from" => "管理各应用共用的供应商池",
        "List every provider in the pool and the apps that use it" => "列出池中的每个供应商及使用它的应用",
        "List pool providers the selected app can use but has not added" => "列出所选应用可用但尚未添加的池中供应商",
        "Add a pool provider to the selected app (shares its key and endpoints)" => "将池中供应商添加到所选应用（共享其密钥和端点）",
        "Pool provider ID (see `provider pool unbound`)" => "池中供应商 ID（见 `provider pool unbound`）",
        "Show or choose the dialect a provider's endpoint speaks" => "查看或指定供应商端点使用的方言",
        "Give a provider an endpoint in another wire format" => "为供应商添加另一种协议格式的端点",
        "Wire format: anthropic, openai_chat, openai_responses or gemini" => "协议格式：anthropic、openai_chat、openai_responses 或 gemini",
        "The endpoint's base URL" => "端点的基础地址",
        "Provider ID" => "供应商 ID",
        "Dialect name (e.g. deep_seek, kimi, open_router), or `auto` to follow the endpoint's host. Omit to show the current one" => "方言名称（如 deep_seek、kimi、open_router），或用 `auto` 按端点主机推断。省略则显示当前方言",
        "Output raw quota result as JSON" => "以 JSON 输出原始额度结果",
        "Redeem a rate limit reset credit to reset quota (Codex / OpenAI only)" => "兑换限流重置卡以重置额度（仅 Codex / OpenAI）",
        "Specific credit ID to consume (defaults to earliest expiring credit)" => "要使用的重置卡 ID（默认选择最早过期的卡）",
        "Confirm consumption of a rate limit reset credit (safety gate; required to actually consume)" => "确认兑换限流重置卡（实际兑换必须确认）",
        "Configure provider Usage Query" => "配置供应商用量查询",
        "Export a Claude provider to a standalone settings file" => "将 Claude 供应商导出为独立设置文件",
        "Provider ID to export" => "要导出的供应商 ID",
        "Output path (default: {cwd}/.claude/settings.local.json)\nIf path is a directory, appends settings-{provider-name}.json" => "输出路径（默认：{cwd}/.claude/settings.local.json）\n如果指定目录，则追加 settings-{provider-name}.json",
        "Output path (default: {cwd}/.claude/settings.local.json) If path is a directory, appends settings-{provider-name}.json" => "输出路径（默认：{cwd}/.claude/settings.local.json）\n如果指定目录，则追加 settings-{provider-name}.json",
        "Target version (example: v0.1.0). Defaults to latest release." => "目标版本（例如 v0.1.0）；默认使用最新版本。",
        "Check for updates without downloading or applying them" => "检查更新，不下载或应用",
        "Output check result as JSON (requires --check)" => "以 JSON 输出检查结果（需要 --check）",
        "Start Claude with a provider selector without switching the global current provider" => "使用指定供应商启动 Claude，不切换全局当前供应商",
        "Provider selector: exact ID first, then exact Name" => "供应商选择：先精确匹配 ID，再精确匹配名称",
        "Preview the resolved launch without starting Claude" => "预览启动配置，不启动 Claude",
        "Native Claude CLI arguments to pass through after `--`" => "在 `--` 后传递给原生 Claude CLI 的参数",
        "Start Codex with a provider selector without switching the global current provider" => "使用指定供应商启动 Codex，不切换全局当前供应商",
        "Preview the resolved launch without starting Codex" => "预览启动配置，不启动 Codex",
        "Share persistent Codex history while keeping provider credentials isolated" => "共享持久化 Codex 历史记录，同时隔离供应商凭据",
        "Native Codex CLI arguments to pass through after `--`" => "在 `--` 后传递给原生 Codex CLI 的参数",
        "Release an inherited launch lock after Codex and credential capture finish." => "在 Codex 及凭据捕获完成后释放继承的启动锁。",
        "Persist Codex files written during `cc-switch-tui start codex`." => "保存 `cc-switch-tui start codex` 运行期间写入的 Codex 文件。",
        "Capture credentials without persisting launch-only configuration" => "捕获凭据，不保存仅用于启动的配置",
        "Auto choose: prefer symlink, fallback to copy." => "自动选择：优先符号链接，无法使用时复制。",
        "Always use symlink." => "始终使用符号链接。",
        "Always use directory copy." => "始终复制目录。",
        "Only check for updates; do not download or replace the binary." => "仅检查更新，不下载或替换程序。",
        "Print machine-readable JSON for --check." => "为 --check 输出可供程序读取的 JSON。",
        "CC Switch TUI managed directory (`~/.cc-switch-tui/skills/`)" => "CC Switch TUI 托管目录（`~/.cc-switch-tui/skills/`）",
        "Shared Agent Skills directory (`~/.agents/skills/`)" => "共享 Agent Skills 目录（`~/.agents/skills/`）",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::{use_test_language, Language};
    use clap::CommandFactory;

    #[test]
    fn cli_language_help_localizes_authored_text_and_framework_headings() {
        for (language, usage, options, about) in [
            (
                Language::English,
                "Usage:",
                "Options:",
                "Unified management",
            ),
            (Language::Chinese, "用法：", "选项：", "统一管理"),
        ] {
            let _language = use_test_language(language);
            let mut command = localize_clap_command(crate::cli::Cli::command());
            let help = command.render_long_help().to_string();
            assert!(help.contains(usage), "{help}");
            assert!(help.contains(options), "{help}");
            assert!(help.contains(about), "{help}");
            assert!(help.contains("--app"));
            assert!(help.contains("provider"));
            let mut mcp = command.find_subcommand_mut("mcp").unwrap().clone();
            let help = mcp.render_long_help().to_string();
            assert!(
                help.contains(if language == Language::Chinese {
                    "添加 MCP 服务器"
                } else {
                    "Add a new MCP server"
                }),
                "{help}"
            );
            let mut prompts = command.find_subcommand_mut("prompts").unwrap().clone();
            let help = prompts.render_long_help().to_string();
            assert!(
                help.contains(if language == Language::Chinese {
                    "激活提示词预设"
                } else {
                    "Activate a prompt preset"
                }),
                "{help}"
            );
        }
    }

    #[test]
    fn cli_language_help_keeps_command_and_flag_parsing_unchanged() {
        let _language = use_test_language(Language::Chinese);
        let matches = localize_clap_command(crate::cli::Cli::command())
            .try_get_matches_from([
                "cc-switch-tui",
                "--app",
                "codex",
                "provider",
                "switch",
                "test-provider",
            ])
            .unwrap();
        assert_eq!(matches.subcommand_name(), Some("provider"));
        assert_eq!(
            matches
                .subcommand_matches("provider")
                .unwrap()
                .subcommand_name(),
            Some("switch")
        );
    }
    #[test]
    fn cli_language_command_tree_has_no_untranslated_authored_prose() {
        fn collect(
            command: &Command,
            prefix: &str,
            output: &mut std::collections::BTreeMap<String, String>,
        ) {
            if command.is_hide_set() {
                return;
            }
            let path = format!("{prefix}/{}", command.get_name());
            for (field, value) in [
                ("about", command.get_about()),
                ("long_about", command.get_long_about()),
                ("after_help", command.get_after_help()),
                ("after_long_help", command.get_after_long_help()),
            ] {
                if let Some(value) = value {
                    output.insert(format!("{path}:{field}"), value.to_string());
                }
            }
            for arg in command.get_arguments().filter(|arg| !arg.is_hide_set()) {
                if let Some(values) = arg.get_value_parser().possible_values() {
                    for value in values {
                        if let Some(help) = value.get_help() {
                            output.insert(
                                format!("{path}:{}:value:{}", arg.get_id(), value.get_name()),
                                help.to_string(),
                            );
                        }
                    }
                }
                for (field, value) in [("help", arg.get_help()), ("long_help", arg.get_long_help())]
                {
                    if let Some(value) = value {
                        output.insert(
                            format!("{path}:{}:{field}", arg.get_id()),
                            value.to_string(),
                        );
                    }
                }
            }
            for child in command.get_subcommands() {
                collect(child, &path, output);
            }
        }
        let mut english = std::collections::BTreeMap::new();
        {
            let _lang = use_test_language(Language::English);
            let mut command = localize_clap_command(crate::cli::Cli::command());
            command.build();
            collect(&command, "", &mut english);
        }
        let mut chinese = std::collections::BTreeMap::new();
        {
            let _lang = use_test_language(Language::Chinese);
            let mut command = localize_clap_command(crate::cli::Cli::command());
            command.build();
            collect(&command, "", &mut chinese);
        }
        let missing: Vec<_> = english
            .iter()
            .filter(|(key, text)| {
                let prose = text
                    .split_whitespace()
                    .filter(|word| word.chars().all(|c| c.is_ascii_alphabetic()))
                    .count()
                    >= 2;
                prose
                    && chinese.get(*key) == Some(*text)
                    && !(key.contains(":value:") && description(text).is_some())
            })
            .collect();
        assert!(
            missing.is_empty(),
            "Untranslated authored Clap descriptions: {missing:#?}"
        );
    }
    #[test]
    fn cli_language_parse_errors_use_structured_context_and_keep_user_values() {
        use clap::{error::ErrorKind, Arg, ArgAction};
        let cases = [
            (
                Command::new("probe"),
                vec!["probe", "--untouched-option"],
                ErrorKind::UnknownArgument,
                "无法识别的参数",
                "--untouched-option",
            ),
            (
                Command::new("probe").arg(Arg::new("required").long("required").required(true)),
                vec!["probe"],
                ErrorKind::MissingRequiredArgument,
                "缺少必填参数",
                "--required",
            ),
            (
                Command::new("probe")
                    .arg(Arg::new("mode").long("mode").value_parser(["fast", "slow"])),
                vec!["probe", "--mode", "UntouchedValue_123"],
                ErrorKind::InvalidValue,
                "值无效",
                "UntouchedValue_123",
            ),
            (
                Command::new("probe").subcommand(Command::new("status")),
                vec!["probe", "statu"],
                ErrorKind::InvalidSubcommand,
                "无法识别的子命令",
                "statu",
            ),
            (
                Command::new("probe")
                    .arg(
                        Arg::new("left")
                            .long("left")
                            .action(ArgAction::SetTrue)
                            .conflicts_with("right"),
                    )
                    .arg(Arg::new("right").long("right").action(ArgAction::SetTrue)),
                vec!["probe", "--left", "--right"],
                ErrorKind::ArgumentConflict,
                "不能与",
                "--left",
            ),
        ];
        for (command, args, kind, heading, token) in cases {
            let error = command.try_get_matches_from(args).unwrap_err();
            assert_eq!(error.kind(), kind);
            assert_eq!(error.exit_code(), 2);
            {
                let _language = use_test_language(Language::English);
                assert_eq!(render_clap_error(&error), error.to_string());
            }
            {
                let _language = use_test_language(Language::Chinese);
                let rendered = render_clap_error(&error);
                assert!(rendered.starts_with("错误："), "{rendered}");
                assert!(rendered.contains(heading), "{rendered}");
                assert!(rendered.contains(token), "{rendered}");
                assert!(!rendered.contains("error:"), "{rendered}");
            }
        }
    }

    #[test]
    fn cli_language_help_and_version_keep_success_exit_and_original_payload() {
        for language in [Language::English, Language::Chinese] {
            let _language = use_test_language(language);
            for flag in ["--help", "--version"] {
                let error = localize_clap_command(crate::cli::Cli::command())
                    .try_get_matches_from(["cc-switch-tui", flag])
                    .unwrap_err();
                assert!(is_help_or_version(&error));
                assert_eq!(error.exit_code(), 0);
                assert_eq!(render_clap_error(&error), error.to_string());
            }
        }
    }
}
