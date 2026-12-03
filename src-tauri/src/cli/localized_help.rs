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
        "Manage coding assistant configurations" => "管理编程助手配置",
        "Unified management for Claude Code, Codex, Gemini, Grok Build, OpenCode, Hermes, OpenClaw, and Pi provider configurations, MCP servers, skills, prompts, local proxy routes, and environment checks.\n\nRun without arguments to enter interactive mode." => "统一管理 Claude Code、Codex、Gemini、Grok Build、OpenCode、Hermes、OpenClaw 和 Pi 的供应商配置、MCP 服务器、技能、提示词、本地代理路由及环境检查。\n\n不带参数运行即可进入交互模式。",
        "Unified management for Claude Code, Codex, Gemini, Grok Build, OpenCode, Hermes, OpenClaw, and Pi provider configurations, MCP servers, skills, prompts, local proxy routes, and environment checks.  Run without arguments to enter interactive mode." => "统一管理 Claude Code、Codex、Gemini、Grok Build、OpenCode、Hermes、OpenClaw 和 Pi 的供应商配置、MCP 服务器、技能、提示词、本地代理路由及环境检查。\n\n不带参数运行即可进入交互模式。",
        "Specify the application type" => "指定应用类型",
        "Enable verbose output" => "启用详细输出",
        "Manage ChatGPT/Codex and xAI OAuth accounts" => "管理 ChatGPT/Codex 和 xAI OAuth 账号",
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
        "Sync MCP configuration to live files" => "将 MCP 配置同步至应用文件",
        "Import MCP servers from live configuration" => "从应用配置导入 MCP 服务器",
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
        "API endpoint base URL (Claude/Codex/Gemini field mode)" => "API 基础 URL（Claude/Codex/Gemini 字段模式）",
        "API key or token (Claude/Codex/Gemini field mode)" => "API 密钥或令牌（Claude/Codex/Gemini 字段模式）",
        "Default model (Claude/Codex/Gemini field mode, optional)" => "默认模型（Claude/Codex/Gemini 字段模式，可选）",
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
        "Attach the app-level common config snippet (Claude/Codex/Gemini)" => "附加应用级公共配置片段（Claude/Codex/Gemini）",
        "Codex OAuth managed account ID (required for the codex-oauth template)" => "Codex OAuth 托管账号 ID（codex-oauth 模板必填）",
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
        "Run stream health check for a provider" => "检查供应商流式响应健康状态",
        "Provider ID to check" => "要检查的供应商 ID",
        "Fetch remote model list for a provider" => "获取供应商的远程模型列表",
        "Provider ID to query" => "要查询的供应商 ID",
        "Base URL to query without saving a provider" => "不保存供应商而直接查询的基础 URL",
        "API key for the one-off request" => "本次请求使用的 API 密钥",
        "Authentication/header strategy for the one-off request" => "本次请求的认证及请求头策略",
        "Query provider quota or usage" => "查询供应商额度或用量",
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
