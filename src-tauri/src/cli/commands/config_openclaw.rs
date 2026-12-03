use std::fs;
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use clap::{Args, Subcommand, ValueEnum};
use serde::de::DeserializeOwned;
use serde::Serialize;
use serde_json::Value;

use crate::app_config::AppType;
use crate::cli::openclaw_form_normalization::{normalize_tools_config, OpenClawAgentsFormLike};
use crate::cli::ui::{create_table, highlight, info, success, to_json, warning};
use crate::commands::workspace;
use crate::error::AppError;
use crate::openclaw_config::{
    get_agents_defaults, get_env_config, get_openclaw_config_path, get_openclaw_dir,
    get_tools_config, scan_openclaw_config_health, set_agents_defaults, set_env_config,
    set_tools_config, OpenClawAgentsDefaults, OpenClawEnvConfig, OpenClawHealthWarning,
    OpenClawToolsConfig, OpenClawWriteOutcome,
};

#[derive(Subcommand, Debug, Clone)]
pub enum OpenClawCommand {
    /// Show OpenClaw config paths
    #[command(about = crate::t!("Show OpenClaw config paths", "显示 OpenClaw 配置路径"), long_about = crate::t!("Show OpenClaw config paths", "显示 OpenClaw 配置路径"))]
    Path,

    /// Check OpenClaw config health
    #[command(about = crate::t!("Check OpenClaw config health", "检查 OpenClaw 配置健康状态"), long_about = crate::t!("Check OpenClaw config health", "检查 OpenClaw 配置健康状态"))]
    Health {
        /// Print machine-readable JSON
        #[arg(help = crate::t!("Print machine-readable JSON", "输出机器可读的 JSON"), long_help = crate::t!("Print machine-readable JSON", "输出机器可读的 JSON"))]
        #[arg(long)]
        json: bool,
    },

    /// Manage OpenClaw config directory override
    #[command(about = crate::t!("Manage OpenClaw config directory override", "管理 OpenClaw 配置目录覆盖设置"), long_about = crate::t!("Manage OpenClaw config directory override", "管理 OpenClaw 配置目录覆盖设置"))]
    #[command(subcommand)]
    Dir(OpenClawDirCommand),

    /// Manage OpenClaw env config
    #[command(about = crate::t!("Manage OpenClaw env config", "管理 OpenClaw 环境配置"), long_about = crate::t!("Manage OpenClaw env config", "管理 OpenClaw 环境配置"))]
    #[command(subcommand)]
    Env(OpenClawEnvCommand),

    /// Manage OpenClaw tools config
    #[command(about = crate::t!("Manage OpenClaw tools config", "管理 OpenClaw 工具配置"), long_about = crate::t!("Manage OpenClaw tools config", "管理 OpenClaw 工具配置"))]
    #[command(subcommand)]
    Tools(OpenClawToolsCommand),

    /// Manage OpenClaw agents defaults
    #[command(about = crate::t!("Manage OpenClaw agents defaults", "管理 OpenClaw 智能体默认设置"), long_about = crate::t!("Manage OpenClaw agents defaults", "管理 OpenClaw 智能体默认设置"))]
    #[command(subcommand)]
    Agents(OpenClawAgentsCommand),

    /// Manage OpenClaw workspace files
    #[command(about = crate::t!("Manage OpenClaw workspace files", "管理 OpenClaw 工作区文件"), long_about = crate::t!("Manage OpenClaw workspace files", "管理 OpenClaw 工作区文件"))]
    #[command(subcommand)]
    Workspace(OpenClawWorkspaceCommand),

    /// Manage OpenClaw daily memory files
    #[command(about = crate::t!("Manage OpenClaw daily memory files", "管理 OpenClaw 每日记忆文件"), long_about = crate::t!("Manage OpenClaw daily memory files", "管理 OpenClaw 每日记忆文件"))]
    #[command(subcommand)]
    Memory(OpenClawMemoryCommand),
}

#[derive(Subcommand, Debug, Clone)]
pub enum OpenClawDirCommand {
    /// Show current OpenClaw config directory
    #[command(about = crate::t!("Show current OpenClaw config directory", "显示当前 OpenClaw 配置目录"), long_about = crate::t!("Show current OpenClaw config directory", "显示当前 OpenClaw 配置目录"))]
    Show {
        /// Print machine-readable JSON
        #[arg(help = crate::t!("Print machine-readable JSON", "输出机器可读的 JSON"), long_help = crate::t!("Print machine-readable JSON", "输出机器可读的 JSON"))]
        #[arg(long)]
        json: bool,
    },
    /// Set OpenClaw config directory override
    #[command(about = crate::t!("Set OpenClaw config directory override", "设置 OpenClaw 配置目录覆盖值"), long_about = crate::t!("Set OpenClaw config directory override", "设置 OpenClaw 配置目录覆盖值"))]
    Set {
        /// Directory containing openclaw.json
        #[arg(help = crate::t!("Directory containing openclaw.json", "包含 openclaw.json 的目录"), long_help = crate::t!("Directory containing openclaw.json", "包含 openclaw.json 的目录"))]
        path: PathBuf,
    },
    /// Clear OpenClaw config directory override
    #[command(about = crate::t!("Clear OpenClaw config directory override", "清除 OpenClaw 配置目录覆盖值"), long_about = crate::t!("Clear OpenClaw config directory override", "清除 OpenClaw 配置目录覆盖值"))]
    Clear,
}

#[derive(Subcommand, Debug, Clone)]
pub enum OpenClawEnvCommand {
    /// Show OpenClaw env config
    #[command(about = crate::t!("Show OpenClaw env config", "显示 OpenClaw 环境配置"), long_about = crate::t!("Show OpenClaw env config", "显示 OpenClaw 环境配置"))]
    Show {
        /// Print machine-readable JSON
        #[arg(help = crate::t!("Print machine-readable JSON", "输出机器可读的 JSON"), long_help = crate::t!("Print machine-readable JSON", "输出机器可读的 JSON"))]
        #[arg(long)]
        json: bool,
    },
    /// Replace OpenClaw env config from JSON
    #[command(about = crate::t!("Replace OpenClaw env config from JSON", "使用 JSON 替换 OpenClaw 环境配置"), long_about = crate::t!("Replace OpenClaw env config from JSON", "使用 JSON 替换 OpenClaw 环境配置"))]
    Set(JsonInputArgs),
    /// Set one env key to a JSON value, or a string when parsing fails
    #[command(about = crate::t!("Set one env key to a JSON value, or a string when parsing fails", "将环境键设置为 JSON 值；解析失败时使用字符串"), long_about = crate::t!("Set one env key to a JSON value, or a string when parsing fails", "将环境键设置为 JSON 值；解析失败时使用字符串"))]
    Put { key: String, value: String },
    /// Remove one env key
    #[command(about = crate::t!("Remove one env key", "移除一个环境键"), long_about = crate::t!("Remove one env key", "移除一个环境键"))]
    Unset { key: String },
}

#[derive(Subcommand, Debug, Clone)]
pub enum OpenClawToolsCommand {
    /// Show OpenClaw tools config
    #[command(about = crate::t!("Show OpenClaw tools config", "显示 OpenClaw 工具配置"), long_about = crate::t!("Show OpenClaw tools config", "显示 OpenClaw 工具配置"))]
    Show {
        /// Print machine-readable JSON
        #[arg(help = crate::t!("Print machine-readable JSON", "输出机器可读的 JSON"), long_help = crate::t!("Print machine-readable JSON", "输出机器可读的 JSON"))]
        #[arg(long)]
        json: bool,
    },
    /// Replace OpenClaw tools config from JSON
    #[command(about = crate::t!("Replace OpenClaw tools config from JSON", "使用 JSON 替换 OpenClaw 工具配置"), long_about = crate::t!("Replace OpenClaw tools config from JSON", "使用 JSON 替换 OpenClaw 工具配置"))]
    Set(JsonInputArgs),
    /// Set or clear tools profile
    #[command(about = crate::t!("Set or clear tools profile", "设置或清除工具配置档"), long_about = crate::t!("Set or clear tools profile", "设置或清除工具配置档"))]
    Profile {
        /// Profile value supported by the TUI
        #[arg(help = crate::t!("Profile value supported by the TUI", "TUI 支持的配置档值"), long_help = crate::t!("Profile value supported by the TUI", "TUI 支持的配置档值"))]
        #[arg(value_enum, conflicts_with = "clear")]
        profile: Option<OpenClawToolsProfile>,

        /// Clear the profile field
        #[arg(help = crate::t!("Clear the profile field", "清除配置档字段"), long_help = crate::t!("Clear the profile field", "清除配置档字段"))]
        #[arg(long)]
        clear: bool,
    },
    /// Manage tools allow rules
    #[command(about = crate::t!("Manage tools allow rules", "管理工具允许规则"), long_about = crate::t!("Manage tools allow rules", "管理工具允许规则"))]
    #[command(subcommand)]
    Allow(OpenClawRuleListCommand),
    /// Manage tools deny rules
    #[command(about = crate::t!("Manage tools deny rules", "管理工具拒绝规则"), long_about = crate::t!("Manage tools deny rules", "管理工具拒绝规则"))]
    #[command(subcommand)]
    Deny(OpenClawRuleListCommand),
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum OpenClawToolsProfile {
    Minimal,
    Coding,
    Messaging,
    Full,
}

#[derive(Subcommand, Debug, Clone)]
pub enum OpenClawRuleListCommand {
    /// List rules
    #[command(about = crate::t!("List rules", "列出规则"), long_about = crate::t!("List rules", "列出规则"))]
    List {
        /// Print machine-readable JSON
        #[arg(help = crate::t!("Print machine-readable JSON", "输出机器可读的 JSON"), long_help = crate::t!("Print machine-readable JSON", "输出机器可读的 JSON"))]
        #[arg(long)]
        json: bool,
    },
    /// Add a rule
    #[command(about = crate::t!("Add a rule", "添加规则"), long_about = crate::t!("Add a rule", "添加规则"))]
    Add { rule: String },
    /// Remove a rule by exact value
    #[command(about = crate::t!("Remove a rule by exact value", "按精确值移除规则"), long_about = crate::t!("Remove a rule by exact value", "按精确值移除规则"))]
    Remove { rule: String },
    /// Set a rule by 1-based list index
    #[command(about = crate::t!("Set a rule by 1-based list index", "按从 1 开始的列表索引设置规则"), long_about = crate::t!("Set a rule by 1-based list index", "按从 1 开始的列表索引设置规则"))]
    #[command(name = "set-at")]
    SetAt { index: usize, rule: String },
    /// Insert a rule before a 1-based list index; use len+1 to append
    #[command(about = crate::t!("Insert a rule before a 1-based list index; use len+1 to append", "在从 1 开始的索引前插入规则；使用 len+1 追加"), long_about = crate::t!("Insert a rule before a 1-based list index; use len+1 to append", "在从 1 开始的索引前插入规则；使用 len+1 追加"))]
    #[command(name = "insert-at")]
    InsertAt { index: usize, rule: String },
    /// Remove one rule by 1-based list index
    #[command(about = crate::t!("Remove one rule by 1-based list index", "按从 1 开始的列表索引移除规则"), long_about = crate::t!("Remove one rule by 1-based list index", "按从 1 开始的列表索引移除规则"))]
    #[command(name = "remove-at")]
    RemoveAt { index: usize },
    /// Clear all rules
    #[command(about = crate::t!("Clear all rules", "清除所有规则"), long_about = crate::t!("Clear all rules", "清除所有规则"))]
    Clear,
}

#[derive(Subcommand, Debug, Clone)]
pub enum OpenClawAgentsCommand {
    /// Show OpenClaw agents defaults
    #[command(about = crate::t!("Show OpenClaw agents defaults", "显示 OpenClaw 智能体默认设置"), long_about = crate::t!("Show OpenClaw agents defaults", "显示 OpenClaw 智能体默认设置"))]
    Show {
        /// Print machine-readable JSON
        #[arg(help = crate::t!("Print machine-readable JSON", "输出机器可读的 JSON"), long_help = crate::t!("Print machine-readable JSON", "输出机器可读的 JSON"))]
        #[arg(long)]
        json: bool,
    },
    /// Replace OpenClaw agents defaults from JSON
    #[command(about = crate::t!("Replace OpenClaw agents defaults from JSON", "使用 JSON 替换 OpenClaw 智能体默认设置"), long_about = crate::t!("Replace OpenClaw agents defaults from JSON", "使用 JSON 替换 OpenClaw 智能体默认设置"))]
    Set(JsonInputArgs),
    /// Set or clear primary model
    #[command(about = crate::t!("Set or clear primary model", "设置或清除主模型"), long_about = crate::t!("Set or clear primary model", "设置或清除主模型"))]
    Primary {
        /// Primary model id
        #[arg(help = crate::t!("Primary model id", "主模型 ID"), long_help = crate::t!("Primary model id", "主模型 ID"))]
        #[arg(conflicts_with = "clear")]
        model: Option<String>,

        /// Clear primary model
        #[arg(help = crate::t!("Clear primary model", "清除主模型"), long_help = crate::t!("Clear primary model", "清除主模型"))]
        #[arg(long)]
        clear: bool,
    },
    /// Manage fallback model list
    #[command(about = crate::t!("Manage fallback model list", "管理备用模型列表"), long_about = crate::t!("Manage fallback model list", "管理备用模型列表"))]
    #[command(subcommand)]
    Fallback(OpenClawFallbackCommand),
    /// Manage runtime defaults
    #[command(about = crate::t!("Manage runtime defaults", "管理运行时默认设置"), long_about = crate::t!("Manage runtime defaults", "管理运行时默认设置"))]
    #[command(subcommand)]
    Runtime(OpenClawAgentsRuntimeCommand),
}

#[derive(Subcommand, Debug, Clone)]
pub enum OpenClawFallbackCommand {
    /// List fallback models
    #[command(about = crate::t!("List fallback models", "列出备用模型"), long_about = crate::t!("List fallback models", "列出备用模型"))]
    List {
        /// Print machine-readable JSON
        #[arg(help = crate::t!("Print machine-readable JSON", "输出机器可读的 JSON"), long_help = crate::t!("Print machine-readable JSON", "输出机器可读的 JSON"))]
        #[arg(long)]
        json: bool,
    },
    /// Add a fallback model
    #[command(about = crate::t!("Add a fallback model", "添加备用模型"), long_about = crate::t!("Add a fallback model", "添加备用模型"))]
    Add { model: String },
    /// Remove a fallback model by exact value
    #[command(about = crate::t!("Remove a fallback model by exact value", "按精确值移除备用模型"), long_about = crate::t!("Remove a fallback model by exact value", "按精确值移除备用模型"))]
    Remove { model: String },
    /// Set a fallback model by 1-based list index
    #[command(about = crate::t!("Set a fallback model by 1-based list index", "按从 1 开始的列表索引设置备用模型"), long_about = crate::t!("Set a fallback model by 1-based list index", "按从 1 开始的列表索引设置备用模型"))]
    #[command(name = "set-at")]
    SetAt { index: usize, model: String },
    /// Insert a fallback model before a 1-based list index; use len+1 to append
    #[command(about = crate::t!("Insert a fallback model before a 1-based list index; use len+1 to append", "在从 1 开始的索引前插入备用模型；使用 len+1 追加"), long_about = crate::t!("Insert a fallback model before a 1-based list index; use len+1 to append", "在从 1 开始的索引前插入备用模型；使用 len+1 追加"))]
    #[command(name = "insert-at")]
    InsertAt { index: usize, model: String },
    /// Remove one fallback model by 1-based list index
    #[command(about = crate::t!("Remove one fallback model by 1-based list index", "按从 1 开始的列表索引移除备用模型"), long_about = crate::t!("Remove one fallback model by 1-based list index", "按从 1 开始的列表索引移除备用模型"))]
    #[command(name = "remove-at")]
    RemoveAt { index: usize },
    /// Clear all fallback models
    #[command(about = crate::t!("Clear all fallback models", "清除所有备用模型"), long_about = crate::t!("Clear all fallback models", "清除所有备用模型"))]
    Clear,
}

#[derive(Subcommand, Debug, Clone)]
pub enum OpenClawAgentsRuntimeCommand {
    /// Set a runtime field
    #[command(about = crate::t!("Set a runtime field", "设置运行时字段"), long_about = crate::t!("Set a runtime field", "设置运行时字段"))]
    Set {
        #[arg(value_enum)]
        field: OpenClawRuntimeField,
        value: String,
    },
    /// Unset a runtime field
    #[command(about = crate::t!("Unset a runtime field", "清除运行时字段"), long_about = crate::t!("Unset a runtime field", "清除运行时字段"))]
    Unset {
        #[arg(value_enum)]
        field: OpenClawRuntimeField,
    },
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum OpenClawRuntimeField {
    Workspace,
    TimeoutSeconds,
    ContextTokens,
    MaxConcurrent,
}

#[derive(Subcommand, Debug, Clone)]
pub enum OpenClawWorkspaceCommand {
    /// List allowed OpenClaw workspace files
    #[command(about = crate::t!("List allowed OpenClaw workspace files", "列出允许的 OpenClaw 工作区文件"), long_about = crate::t!("List allowed OpenClaw workspace files", "列出允许的 OpenClaw 工作区文件"))]
    List {
        /// Print machine-readable JSON
        #[arg(help = crate::t!("Print machine-readable JSON", "输出机器可读的 JSON"), long_help = crate::t!("Print machine-readable JSON", "输出机器可读的 JSON"))]
        #[arg(long)]
        json: bool,
    },
    /// Check whether an allowed workspace file exists
    #[command(about = crate::t!("Check whether an allowed workspace file exists", "检查允许的工作区文件是否存在"), long_about = crate::t!("Check whether an allowed workspace file exists", "检查允许的工作区文件是否存在"))]
    Exists {
        filename: String,

        /// Print machine-readable JSON
        #[arg(help = crate::t!("Print machine-readable JSON", "输出机器可读的 JSON"), long_help = crate::t!("Print machine-readable JSON", "输出机器可读的 JSON"))]
        #[arg(long)]
        json: bool,
    },
    /// Show workspace file content
    #[command(about = crate::t!("Show workspace file content", "显示工作区文件内容"), long_about = crate::t!("Show workspace file content", "显示工作区文件内容"))]
    Show { filename: String },
    /// Write workspace file content, reading stdin when --content is omitted
    #[command(about = crate::t!("Write workspace file content, reading stdin when --content is omitted", "写入工作区文件内容；省略 --content 时读取标准输入"), long_about = crate::t!("Write workspace file content, reading stdin when --content is omitted", "写入工作区文件内容；省略 --content 时读取标准输入"))]
    Set {
        filename: String,

        /// Inline file content
        #[arg(help = crate::t!("Inline file content", "内联文件内容"), long_help = crate::t!("Inline file content", "内联文件内容"))]
        #[arg(long)]
        content: Option<String>,
    },
    /// Open the OpenClaw workspace directory in the system file manager
    #[command(about = crate::t!("Open the OpenClaw workspace directory in the system file manager", "在系统文件管理器中打开 OpenClaw 工作区目录"), long_about = crate::t!("Open the OpenClaw workspace directory in the system file manager", "在系统文件管理器中打开 OpenClaw 工作区目录"))]
    #[command(name = "open-dir")]
    OpenDir,
}

#[derive(Subcommand, Debug, Clone)]
pub enum OpenClawMemoryCommand {
    /// List daily memory files
    #[command(about = crate::t!("List daily memory files", "列出每日记忆文件"), long_about = crate::t!("List daily memory files", "列出每日记忆文件"))]
    List {
        /// Print machine-readable JSON
        #[arg(help = crate::t!("Print machine-readable JSON", "输出机器可读的 JSON"), long_help = crate::t!("Print machine-readable JSON", "输出机器可读的 JSON"))]
        #[arg(long)]
        json: bool,
    },
    /// Show daily memory file content
    #[command(about = crate::t!("Show daily memory file content", "显示每日记忆文件内容"), long_about = crate::t!("Show daily memory file content", "显示每日记忆文件内容"))]
    Show { filename: String },
    /// Write daily memory content, reading stdin when --content is omitted
    #[command(about = crate::t!("Write daily memory content, reading stdin when --content is omitted", "写入每日记忆内容；省略 --content 时读取标准输入"), long_about = crate::t!("Write daily memory content, reading stdin when --content is omitted", "写入每日记忆内容；省略 --content 时读取标准输入"))]
    Set {
        filename: String,

        /// Inline file content
        #[arg(help = crate::t!("Inline file content", "内联文件内容"), long_help = crate::t!("Inline file content", "内联文件内容"))]
        #[arg(long)]
        content: Option<String>,
    },
    /// Search daily memory files
    #[command(about = crate::t!("Search daily memory files", "搜索每日记忆文件"), long_about = crate::t!("Search daily memory files", "搜索每日记忆文件"))]
    Search {
        query: String,

        /// Print machine-readable JSON
        #[arg(help = crate::t!("Print machine-readable JSON", "输出机器可读的 JSON"), long_help = crate::t!("Print machine-readable JSON", "输出机器可读的 JSON"))]
        #[arg(long)]
        json: bool,
    },
    /// Delete a daily memory file
    #[command(about = crate::t!("Delete a daily memory file", "删除每日记忆文件"), long_about = crate::t!("Delete a daily memory file", "删除每日记忆文件"))]
    Delete {
        filename: String,

        /// Confirm deletion without prompting
        #[arg(help = crate::t!("Confirm deletion without prompting", "直接确认删除，不再询问"), long_help = crate::t!("Confirm deletion without prompting", "直接确认删除，不再询问"))]
        #[arg(long)]
        yes: bool,
    },
    /// Open the OpenClaw daily memory directory in the system file manager
    #[command(about = crate::t!("Open the OpenClaw daily memory directory in the system file manager", "在系统文件管理器中打开 OpenClaw 每日记忆目录"), long_about = crate::t!("Open the OpenClaw daily memory directory in the system file manager", "在系统文件管理器中打开 OpenClaw 每日记忆目录"))]
    #[command(name = "open-dir")]
    OpenDir,
}

#[derive(Args, Debug, Clone)]
pub struct JsonInputArgs {
    /// Inline JSON object
    #[arg(help = crate::t!("Inline JSON object", "内联 JSON 对象"), long_help = crate::t!("Inline JSON object", "内联 JSON 对象"))]
    #[arg(long = "json", value_name = "JSON", conflicts_with = "file")]
    json: Option<String>,

    /// Read JSON object from file
    #[arg(help = crate::t!("Read JSON object from file", "从文件读取 JSON 对象"), long_help = crate::t!("Read JSON object from file", "从文件读取 JSON 对象"))]
    #[arg(long, conflicts_with = "json")]
    file: Option<PathBuf>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct OpenClawPathSummary {
    config_dir: String,
    config_path: String,
    override_dir: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct OpenClawHealthSummary {
    config_dir: String,
    config_path: String,
    warnings: Vec<OpenClawHealthWarning>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WorkspaceFileInfo {
    filename: &'static str,
    exists: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WorkspaceExistsSummary {
    filename: String,
    exists: bool,
}

pub fn execute(cmd: OpenClawCommand) -> Result<(), AppError> {
    match cmd {
        OpenClawCommand::Path => show_path(),
        OpenClawCommand::Health { json } => show_health(json),
        OpenClawCommand::Dir(cmd) => execute_dir(cmd),
        OpenClawCommand::Env(cmd) => execute_env(cmd),
        OpenClawCommand::Tools(cmd) => execute_tools(cmd),
        OpenClawCommand::Agents(cmd) => execute_agents(cmd),
        OpenClawCommand::Workspace(cmd) => execute_workspace(cmd),
        OpenClawCommand::Memory(cmd) => execute_memory(cmd),
    }
}

fn execute_dir(cmd: OpenClawDirCommand) -> Result<(), AppError> {
    match cmd {
        OpenClawDirCommand::Show { json } => show_dir(json),
        OpenClawDirCommand::Set { path } => set_dir(Some(path.display().to_string())),
        OpenClawDirCommand::Clear => set_dir(None),
    }
}

fn execute_env(cmd: OpenClawEnvCommand) -> Result<(), AppError> {
    match cmd {
        OpenClawEnvCommand::Show { json } => show_env(json),
        OpenClawEnvCommand::Set(args) => set_env(args),
        OpenClawEnvCommand::Put { key, value } => put_env(&key, &value),
        OpenClawEnvCommand::Unset { key } => unset_env(&key),
    }
}

fn execute_tools(cmd: OpenClawToolsCommand) -> Result<(), AppError> {
    match cmd {
        OpenClawToolsCommand::Show { json } => show_tools(json),
        OpenClawToolsCommand::Set(args) => set_tools(args),
        OpenClawToolsCommand::Profile { profile, clear } => set_tools_profile(profile, clear),
        OpenClawToolsCommand::Allow(cmd) => execute_rule_list(ToolsRuleKind::Allow, cmd),
        OpenClawToolsCommand::Deny(cmd) => execute_rule_list(ToolsRuleKind::Deny, cmd),
    }
}

fn execute_agents(cmd: OpenClawAgentsCommand) -> Result<(), AppError> {
    match cmd {
        OpenClawAgentsCommand::Show { json } => show_agents(json),
        OpenClawAgentsCommand::Set(args) => set_agents(args),
        OpenClawAgentsCommand::Primary { model, clear } => set_agents_primary(model, clear),
        OpenClawAgentsCommand::Fallback(cmd) => execute_fallback(cmd),
        OpenClawAgentsCommand::Runtime(cmd) => execute_runtime(cmd),
    }
}

fn execute_workspace(cmd: OpenClawWorkspaceCommand) -> Result<(), AppError> {
    match cmd {
        OpenClawWorkspaceCommand::List { json } => list_workspace(json),
        OpenClawWorkspaceCommand::Exists { filename, json } => workspace_exists(&filename, json),
        OpenClawWorkspaceCommand::Show { filename } => show_workspace_file(&filename),
        OpenClawWorkspaceCommand::Set { filename, content } => {
            set_workspace_file(&filename, content)
        }
        OpenClawWorkspaceCommand::OpenDir => open_workspace_dir(),
    }
}

fn execute_memory(cmd: OpenClawMemoryCommand) -> Result<(), AppError> {
    match cmd {
        OpenClawMemoryCommand::List { json } => list_memory(json),
        OpenClawMemoryCommand::Show { filename } => show_memory_file(&filename),
        OpenClawMemoryCommand::Set { filename, content } => set_memory_file(&filename, content),
        OpenClawMemoryCommand::Search { query, json } => search_memory(&query, json),
        OpenClawMemoryCommand::Delete { filename, yes } => delete_memory(&filename, yes),
        OpenClawMemoryCommand::OpenDir => open_memory_dir(),
    }
}

fn path_summary() -> OpenClawPathSummary {
    OpenClawPathSummary {
        config_dir: get_openclaw_dir().display().to_string(),
        config_path: get_openclaw_config_path().display().to_string(),
        override_dir: crate::settings::get_settings().openclaw_config_dir,
    }
}

fn show_path() -> Result<(), AppError> {
    let summary = path_summary();

    println!(
        "{}",
        highlight(crate::t!(
            "OpenClaw Configuration Paths",
            "OpenClaw 配置路径"
        ))
    );
    println!("{}", "=".repeat(50));
    println!(
        "{}",
        crate::t!(
            format!("Config dir:   {}", summary.config_dir),
            format!("配置目录：    {}", summary.config_dir)
        )
    );
    println!(
        "{}",
        crate::t!(
            format!("Config file:  {}", summary.config_path),
            format!("配置文件：    {}", summary.config_path)
        )
    );
    println!(
        "{}",
        crate::t!(
            format!(
                "Override dir: {}",
                summary
                    .override_dir
                    .as_deref()
                    .unwrap_or(crate::t!("N/A", "无"))
            ),
            format!(
                "覆盖目录：    {}",
                summary
                    .override_dir
                    .as_deref()
                    .unwrap_or(crate::t!("N/A", "无"))
            )
        )
    );
    println!(
        "{}",
        crate::t!(
            format!(
                "Exists:       {}",
                if Path::new(&summary.config_path).exists() {
                    crate::t!("yes", "是")
                } else {
                    crate::t!("no", "否")
                }
            ),
            format!(
                "是否存在：    {}",
                if Path::new(&summary.config_path).exists() {
                    crate::t!("yes", "是")
                } else {
                    crate::t!("no", "否")
                }
            )
        )
    );

    Ok(())
}

fn show_health(json: bool) -> Result<(), AppError> {
    let summary = OpenClawHealthSummary {
        config_dir: get_openclaw_dir().display().to_string(),
        config_path: get_openclaw_config_path().display().to_string(),
        warnings: openclaw_health_warnings()?,
    };

    if json {
        print_json(&summary)?;
        return Ok(());
    }

    println!(
        "{}",
        highlight(crate::t!("OpenClaw Config Health", "OpenClaw 配置健康检查"))
    );
    println!("{}", "=".repeat(50));
    println!(
        "{}",
        crate::t!(
            format!("Config dir:  {}", summary.config_dir),
            format!("配置目录：   {}", summary.config_dir)
        )
    );
    println!(
        "{}",
        crate::t!(
            format!("Config file: {}", summary.config_path),
            format!("配置文件：   {}", summary.config_path)
        )
    );
    if summary.warnings.is_empty() {
        println!("{}", success(crate::t!("No warnings.", "没有警告。")));
    } else {
        print_warnings(&summary.warnings);
    }

    Ok(())
}

fn openclaw_health_warnings() -> Result<Vec<OpenClawHealthWarning>, AppError> {
    let mut warnings = scan_openclaw_config_health()?;
    collect_openclaw_slice_warning("env", get_env_config, &mut warnings)?;
    collect_openclaw_slice_warning("tools", get_tools_config, &mut warnings)?;
    collect_openclaw_slice_warning("agents.defaults", get_agents_defaults, &mut warnings)?;
    Ok(warnings)
}

fn collect_openclaw_slice_warning<T, F>(
    warning_path: &'static str,
    loader: F,
    warnings: &mut Vec<OpenClawHealthWarning>,
) -> Result<(), AppError>
where
    F: FnOnce() -> Result<T, AppError>,
{
    match loader() {
        Ok(_) => Ok(()),
        Err(AppError::Config(message)) => {
            warnings.push(OpenClawHealthWarning {
                code: "config_parse_failed".to_string(),
                message,
                path: Some(warning_path.to_string()),
            });
            Ok(())
        }
        Err(err) => Err(err),
    }
}

fn show_dir(json: bool) -> Result<(), AppError> {
    let summary = path_summary();
    if json {
        print_json(&summary)?;
        return Ok(());
    }

    println!(
        "{}",
        highlight(crate::t!("OpenClaw Config Directory", "OpenClaw 配置目录"))
    );
    println!("{}", "=".repeat(50));
    println!(
        "{}",
        crate::t!(
            format!("Effective: {}", summary.config_dir),
            format!("实际目录：{}", summary.config_dir)
        )
    );
    println!(
        "{}",
        crate::t!(
            format!(
                "Override:  {}",
                summary
                    .override_dir
                    .as_deref()
                    .unwrap_or(crate::t!("N/A", "无"))
            ),
            format!(
                "覆盖目录：{}",
                summary
                    .override_dir
                    .as_deref()
                    .unwrap_or(crate::t!("N/A", "无"))
            )
        )
    );
    Ok(())
}

fn set_dir(path: Option<String>) -> Result<(), AppError> {
    let mut settings = crate::settings::get_settings();
    settings.openclaw_config_dir = path;
    crate::settings::update_settings(settings)?;

    println!(
        "{}",
        success(crate::t!(
            "OpenClaw config directory saved.",
            "OpenClaw 配置目录已保存。"
        ))
    );

    if crate::sync_policy::should_sync_live(&AppType::OpenClaw) {
        let state = crate::store::AppState::try_new()?;
        if let Err(err) = crate::services::ProviderService::sync_openclaw_to_live(&state) {
            println!(
                "{}",
                warning(&crate::t!(
                    format!("OpenClaw live config sync failed after directory change: {err}"),
                    format!("目录更改后同步 OpenClaw 当前配置失败：{err}")
                ))
            );
        }
    } else {
        println!(
            "{}",
            warning(crate::t!(
                "OpenClaw live config sync skipped.",
                "已跳过 OpenClaw 当前配置同步。"
            ))
        );
    }

    Ok(())
}

fn show_env(json: bool) -> Result<(), AppError> {
    let env = get_env_config()?;
    if json {
        print_json(&env)?;
    } else {
        print_json(&env.vars)?;
    }
    Ok(())
}

fn set_env(args: JsonInputArgs) -> Result<(), AppError> {
    let env: OpenClawEnvConfig = read_json_arg(
        args,
        crate::t!(
            "OpenClaw env JSON is required.",
            "需要提供 OpenClaw 环境配置 JSON。"
        ),
    )?;
    let outcome = set_env_config(&env)?;
    print_write_outcome(
        crate::t!("OpenClaw env config saved.", "OpenClaw 环境配置已保存。"),
        &outcome,
    );
    Ok(())
}

fn put_env(key: &str, raw_value: &str) -> Result<(), AppError> {
    let key = non_empty("key", key)?;
    let mut env = get_env_config()?;
    env.vars
        .insert(key.to_string(), parse_json_value_or_string(raw_value));
    let outcome = set_env_config(&env)?;
    print_write_outcome(
        crate::t!("OpenClaw env config saved.", "OpenClaw 环境配置已保存。"),
        &outcome,
    );
    Ok(())
}

fn unset_env(key: &str) -> Result<(), AppError> {
    let key = non_empty("key", key)?;
    let mut env = get_env_config()?;
    env.vars.remove(key);
    let outcome = set_env_config(&env)?;
    print_write_outcome(
        crate::t!("OpenClaw env config saved.", "OpenClaw 环境配置已保存。"),
        &outcome,
    );
    Ok(())
}

fn show_tools(json: bool) -> Result<(), AppError> {
    let tools = get_tools_config()?;
    if json {
        print_json(&tools)?;
        return Ok(());
    }

    println!(
        "{}",
        highlight(crate::t!("OpenClaw Tools", "OpenClaw 工具"))
    );
    println!("{}", "=".repeat(50));
    println!(
        "{}",
        crate::t!(
            format!(
                "Profile: {}",
                tools.profile.as_deref().unwrap_or(crate::t!("N/A", "无"))
            ),
            format!(
                "配置档：{}",
                tools.profile.as_deref().unwrap_or(crate::t!("N/A", "无"))
            )
        )
    );
    print_string_list(crate::t!("Allow", "允许列表"), &tools.allow);
    print_string_list(crate::t!("Deny", "拒绝列表"), &tools.deny);
    if !tools.extra.is_empty() {
        println!();
        println!(
            "{}",
            crate::t!("Extra:".to_string(), "其他字段：".to_string())
        );
        print_json(&tools.extra)?;
    }
    Ok(())
}

fn set_tools(args: JsonInputArgs) -> Result<(), AppError> {
    let tools: OpenClawToolsConfig = read_json_arg(
        args,
        crate::t!(
            "OpenClaw tools JSON is required.",
            "需要提供 OpenClaw 工具配置 JSON。"
        ),
    )?;
    let tools = normalize_tools_config(&tools);
    let outcome = set_tools_config(&tools)?;
    print_write_outcome(
        crate::t!("OpenClaw tools config saved.", "OpenClaw 工具配置已保存。"),
        &outcome,
    );
    Ok(())
}

fn set_tools_profile(profile: Option<OpenClawToolsProfile>, clear: bool) -> Result<(), AppError> {
    if profile.is_none() && !clear {
        return Err(AppError::InvalidInput(
            crate::t!(
                "Provide a profile value or --clear.",
                "请提供配置档值或 --clear。"
            )
            .to_string(),
        ));
    }

    let mut tools = get_tools_config()?;
    tools.profile = if clear {
        None
    } else {
        profile.map(|profile| profile.as_str().to_string())
    };
    let tools = normalize_tools_config(&tools);
    let outcome = set_tools_config(&tools)?;
    print_write_outcome(
        crate::t!("OpenClaw tools config saved.", "OpenClaw 工具配置已保存。"),
        &outcome,
    );
    Ok(())
}

#[derive(Debug, Clone, Copy)]
enum ToolsRuleKind {
    Allow,
    Deny,
}

fn execute_rule_list(kind: ToolsRuleKind, cmd: OpenClawRuleListCommand) -> Result<(), AppError> {
    match cmd {
        OpenClawRuleListCommand::List { json } => list_rules(kind, json),
        OpenClawRuleListCommand::Add { rule } => add_rule(kind, &rule),
        OpenClawRuleListCommand::Remove { rule } => remove_rule(kind, &rule),
        OpenClawRuleListCommand::SetAt { index, rule } => set_rule_at(kind, index, &rule),
        OpenClawRuleListCommand::InsertAt { index, rule } => insert_rule_at(kind, index, &rule),
        OpenClawRuleListCommand::RemoveAt { index } => remove_rule_at(kind, index),
        OpenClawRuleListCommand::Clear => clear_rules(kind),
    }
}

fn list_rules(kind: ToolsRuleKind, json: bool) -> Result<(), AppError> {
    let tools = get_tools_config()?;
    let rules = rule_list(&tools, kind);
    if json {
        print_json(rules)?;
    } else {
        print_indexed_string_list(rule_label(kind), rules);
    }
    Ok(())
}

fn add_rule(kind: ToolsRuleKind, rule: &str) -> Result<(), AppError> {
    let rule = non_empty("rule", rule)?.to_string();
    let mut tools = get_tools_config()?;
    rule_list_mut(&mut tools, kind).push(rule);
    let tools = normalize_tools_config(&tools);
    let outcome = set_tools_config(&tools)?;
    print_write_outcome(
        crate::t!("OpenClaw tools config saved.", "OpenClaw 工具配置已保存。"),
        &outcome,
    );
    Ok(())
}

fn remove_rule(kind: ToolsRuleKind, rule: &str) -> Result<(), AppError> {
    let rule = non_empty("rule", rule)?;
    let mut tools = get_tools_config()?;
    rule_list_mut(&mut tools, kind).retain(|value| value != rule);
    let tools = normalize_tools_config(&tools);
    let outcome = set_tools_config(&tools)?;
    print_write_outcome(
        crate::t!("OpenClaw tools config saved.", "OpenClaw 工具配置已保存。"),
        &outcome,
    );
    Ok(())
}

fn set_rule_at(kind: ToolsRuleKind, index: usize, rule: &str) -> Result<(), AppError> {
    let rule = non_empty("rule", rule)?.to_string();
    let mut tools = get_tools_config()?;
    set_list_item_at(
        rule_list_mut(&mut tools, kind),
        index,
        rule,
        rule_label(kind),
    )?;
    let tools = normalize_tools_config(&tools);
    let outcome = set_tools_config(&tools)?;
    print_write_outcome(
        crate::t!("OpenClaw tools config saved.", "OpenClaw 工具配置已保存。"),
        &outcome,
    );
    Ok(())
}

fn insert_rule_at(kind: ToolsRuleKind, index: usize, rule: &str) -> Result<(), AppError> {
    let rule = non_empty("rule", rule)?.to_string();
    let mut tools = get_tools_config()?;
    insert_list_item_at(
        rule_list_mut(&mut tools, kind),
        index,
        rule,
        rule_label(kind),
    )?;
    let tools = normalize_tools_config(&tools);
    let outcome = set_tools_config(&tools)?;
    print_write_outcome(
        crate::t!("OpenClaw tools config saved.", "OpenClaw 工具配置已保存。"),
        &outcome,
    );
    Ok(())
}

fn remove_rule_at(kind: ToolsRuleKind, index: usize) -> Result<(), AppError> {
    let mut tools = get_tools_config()?;
    remove_list_item_at(rule_list_mut(&mut tools, kind), index, rule_label(kind))?;
    let tools = normalize_tools_config(&tools);
    let outcome = set_tools_config(&tools)?;
    print_write_outcome(
        crate::t!("OpenClaw tools config saved.", "OpenClaw 工具配置已保存。"),
        &outcome,
    );
    Ok(())
}

fn clear_rules(kind: ToolsRuleKind) -> Result<(), AppError> {
    let mut tools = get_tools_config()?;
    rule_list_mut(&mut tools, kind).clear();
    let tools = normalize_tools_config(&tools);
    let outcome = set_tools_config(&tools)?;
    print_write_outcome(
        crate::t!("OpenClaw tools config saved.", "OpenClaw 工具配置已保存。"),
        &outcome,
    );
    Ok(())
}

fn rule_list(tools: &OpenClawToolsConfig, kind: ToolsRuleKind) -> &Vec<String> {
    match kind {
        ToolsRuleKind::Allow => &tools.allow,
        ToolsRuleKind::Deny => &tools.deny,
    }
}

fn rule_list_mut(tools: &mut OpenClawToolsConfig, kind: ToolsRuleKind) -> &mut Vec<String> {
    match kind {
        ToolsRuleKind::Allow => &mut tools.allow,
        ToolsRuleKind::Deny => &mut tools.deny,
    }
}

fn rule_label(kind: ToolsRuleKind) -> &'static str {
    match kind {
        ToolsRuleKind::Allow => crate::t!("Allow", "允许列表"),
        ToolsRuleKind::Deny => crate::t!("Deny", "拒绝列表"),
    }
}

fn show_agents(json: bool) -> Result<(), AppError> {
    let defaults = get_agents_defaults()?;
    if json {
        print_json(&defaults)?;
        return Ok(());
    }

    println!(
        "{}",
        highlight(crate::t!(
            "OpenClaw Agents Defaults",
            "OpenClaw 智能体默认设置"
        ))
    );
    println!("{}", "=".repeat(50));
    let form = OpenClawAgentsFormLike::from_snapshot(defaults.as_ref());
    println!(
        "{}",
        crate::t!(
            format!("Primary model:  {}", blank_as_na(form.primary_model.trim())),
            format!("主模型：        {}", blank_as_na(form.primary_model.trim()))
        )
    );
    print_string_list(crate::t!("Fallbacks", "备用模型"), &form.fallbacks);
    println!(
        "{}",
        crate::t!(
            format!("Workspace:      {}", blank_as_na(form.workspace.trim())),
            format!("工作区：        {}", blank_as_na(form.workspace.trim()))
        )
    );
    println!(
        "{}",
        crate::t!(
            format!("Timeout:        {}", blank_as_na(form.timeout.trim())),
            format!("超时时间：      {}", blank_as_na(form.timeout.trim()))
        )
    );
    println!(
        "{}",
        crate::t!(
            format!(
                "Context tokens: {}",
                blank_as_na(form.context_tokens.trim())
            ),
            format!(
                "上下文 token：  {}",
                blank_as_na(form.context_tokens.trim())
            )
        )
    );
    println!(
        "{}",
        crate::t!(
            format!(
                "Max concurrent: {}",
                blank_as_na(form.max_concurrent.trim())
            ),
            format!(
                "最大并发数：    {}",
                blank_as_na(form.max_concurrent.trim())
            )
        )
    );
    if !form.defaults_extra.is_empty()
        || !form.model_extra.is_empty()
        || form.model_catalog.is_some()
    {
        println!();
        println!(
            "{}",
            crate::t!("Extra:".to_string(), "其他字段：".to_string())
        );
        print_json(&defaults)?;
    }
    Ok(())
}

fn set_agents(args: JsonInputArgs) -> Result<(), AppError> {
    let defaults: OpenClawAgentsDefaults = read_json_arg(
        args,
        crate::t!(
            "OpenClaw agents defaults JSON is required.",
            "需要提供 OpenClaw 智能体默认设置 JSON。"
        ),
    )?;
    let defaults = OpenClawAgentsFormLike::from_snapshot(Some(&defaults)).to_config();
    let outcome = set_agents_defaults(&defaults)?;
    print_write_outcome(
        crate::t!(
            "OpenClaw agents defaults saved.",
            "OpenClaw 智能体默认设置已保存。"
        ),
        &outcome,
    );
    Ok(())
}

fn set_agents_primary(model: Option<String>, clear: bool) -> Result<(), AppError> {
    if model.is_none() && !clear {
        return Err(AppError::InvalidInput(
            crate::t!(
                "Provide a primary model or --clear.",
                "请提供主模型或 --clear。"
            )
            .to_string(),
        ));
    }

    let defaults = get_agents_defaults()?;
    let mut form = OpenClawAgentsFormLike::from_snapshot(defaults.as_ref());
    form.primary_model = if clear {
        String::new()
    } else {
        non_empty("model", model.as_deref().unwrap_or_default())?.to_string()
    };
    save_agents_form(form)
}

fn execute_fallback(cmd: OpenClawFallbackCommand) -> Result<(), AppError> {
    match cmd {
        OpenClawFallbackCommand::List { json } => list_fallbacks(json),
        OpenClawFallbackCommand::Add { model } => add_fallback(&model),
        OpenClawFallbackCommand::Remove { model } => remove_fallback(&model),
        OpenClawFallbackCommand::SetAt { index, model } => set_fallback_at(index, &model),
        OpenClawFallbackCommand::InsertAt { index, model } => insert_fallback_at(index, &model),
        OpenClawFallbackCommand::RemoveAt { index } => remove_fallback_at(index),
        OpenClawFallbackCommand::Clear => clear_fallbacks(),
    }
}

fn list_fallbacks(json: bool) -> Result<(), AppError> {
    let defaults = get_agents_defaults()?;
    let form = OpenClawAgentsFormLike::from_snapshot(defaults.as_ref());
    if json {
        print_json(&form.fallbacks)?;
    } else {
        print_indexed_string_list(crate::t!("Fallbacks", "备用模型"), &form.fallbacks);
    }
    Ok(())
}

fn add_fallback(model: &str) -> Result<(), AppError> {
    let model = non_empty("model", model)?.to_string();
    let defaults = get_agents_defaults()?;
    let mut form = OpenClawAgentsFormLike::from_snapshot(defaults.as_ref());
    form.fallbacks.push(model);
    save_agents_form(form)
}

fn remove_fallback(model: &str) -> Result<(), AppError> {
    let model = non_empty("model", model)?;
    let defaults = get_agents_defaults()?;
    let mut form = OpenClawAgentsFormLike::from_snapshot(defaults.as_ref());
    form.fallbacks.retain(|value| value != model);
    save_agents_form(form)
}

fn set_fallback_at(index: usize, model: &str) -> Result<(), AppError> {
    let model = non_empty("model", model)?.to_string();
    let defaults = get_agents_defaults()?;
    let mut form = OpenClawAgentsFormLike::from_snapshot(defaults.as_ref());
    set_list_item_at(
        &mut form.fallbacks,
        index,
        model,
        crate::t!("Fallbacks", "备用模型"),
    )?;
    save_agents_form(form)
}

fn insert_fallback_at(index: usize, model: &str) -> Result<(), AppError> {
    let model = non_empty("model", model)?.to_string();
    let defaults = get_agents_defaults()?;
    let mut form = OpenClawAgentsFormLike::from_snapshot(defaults.as_ref());
    insert_list_item_at(
        &mut form.fallbacks,
        index,
        model,
        crate::t!("Fallbacks", "备用模型"),
    )?;
    save_agents_form(form)
}

fn remove_fallback_at(index: usize) -> Result<(), AppError> {
    let defaults = get_agents_defaults()?;
    let mut form = OpenClawAgentsFormLike::from_snapshot(defaults.as_ref());
    remove_list_item_at(
        &mut form.fallbacks,
        index,
        crate::t!("Fallbacks", "备用模型"),
    )?;
    save_agents_form(form)
}

fn clear_fallbacks() -> Result<(), AppError> {
    let defaults = get_agents_defaults()?;
    let mut form = OpenClawAgentsFormLike::from_snapshot(defaults.as_ref());
    form.fallbacks.clear();
    save_agents_form(form)
}

fn execute_runtime(cmd: OpenClawAgentsRuntimeCommand) -> Result<(), AppError> {
    match cmd {
        OpenClawAgentsRuntimeCommand::Set { field, value } => set_runtime(field, &value),
        OpenClawAgentsRuntimeCommand::Unset { field } => unset_runtime(field),
    }
}

fn set_runtime(field: OpenClawRuntimeField, value: &str) -> Result<(), AppError> {
    let value = non_empty("value", value)?.to_string();
    let defaults = get_agents_defaults()?;
    let mut form = OpenClawAgentsFormLike::from_snapshot(defaults.as_ref());
    match field {
        OpenClawRuntimeField::Workspace => form.workspace = value,
        OpenClawRuntimeField::TimeoutSeconds => form.timeout = value,
        OpenClawRuntimeField::ContextTokens => form.context_tokens = value,
        OpenClawRuntimeField::MaxConcurrent => form.max_concurrent = value,
    }
    save_agents_form_allow_legacy_timeout_migration(form)
}

fn unset_runtime(field: OpenClawRuntimeField) -> Result<(), AppError> {
    let defaults = get_agents_defaults()?;
    let mut form = OpenClawAgentsFormLike::from_snapshot(defaults.as_ref());
    match field {
        OpenClawRuntimeField::Workspace => {
            form.workspace.clear();
        }
        OpenClawRuntimeField::TimeoutSeconds => {
            form.timeout.clear();
            form.timeout_seconds_seed = None;
            form.has_legacy_timeout = false;
        }
        OpenClawRuntimeField::ContextTokens => {
            form.context_tokens.clear();
            form.context_tokens_seed = None;
        }
        OpenClawRuntimeField::MaxConcurrent => {
            form.max_concurrent.clear();
            form.max_concurrent_seed = None;
        }
    }
    save_agents_form(form)
}

fn save_agents_form(form: OpenClawAgentsFormLike) -> Result<(), AppError> {
    if form.has_unmigratable_legacy_timeout() {
        return Err(AppError::InvalidInput(
            crate::t!(
                "Legacy agents.defaults.timeout must be numeric before saving.",
                "旧版 agents.defaults.timeout 必须为数值才能保存。"
            )
            .to_string(),
        ));
    }

    save_agents_form_allow_legacy_timeout_migration(form)
}

fn save_agents_form_allow_legacy_timeout_migration(
    form: OpenClawAgentsFormLike,
) -> Result<(), AppError> {
    let defaults = form.to_config();
    let outcome = set_agents_defaults(&defaults)?;
    print_write_outcome(
        crate::t!(
            "OpenClaw agents defaults saved.",
            "OpenClaw 智能体默认设置已保存。"
        ),
        &outcome,
    );
    Ok(())
}

fn list_workspace(json: bool) -> Result<(), AppError> {
    let mut files = Vec::new();
    for filename in workspace::ALLOWED_FILES {
        let exists =
            workspace::workspace_file_exists((*filename).to_string()).map_err(AppError::Message)?;
        files.push(WorkspaceFileInfo { filename, exists });
    }

    if json {
        print_json(&files)?;
        return Ok(());
    }

    let mut table = create_table();
    table.set_header(vec![
        crate::t!("File", "文件"),
        crate::t!("Exists", "是否存在"),
    ]);
    for file in files {
        table.add_row(vec![
            file.filename.to_string(),
            if file.exists {
                crate::t!("yes", "是")
            } else {
                crate::t!("no", "否")
            }
            .to_string(),
        ]);
    }
    println!("{table}");
    Ok(())
}

fn workspace_exists(filename: &str, json: bool) -> Result<(), AppError> {
    let exists =
        workspace::workspace_file_exists(filename.to_string()).map_err(AppError::Message)?;
    if json {
        print_json(&WorkspaceExistsSummary {
            filename: filename.to_string(),
            exists,
        })?;
    } else {
        println!(
            "{}",
            if exists {
                crate::t!("yes", "是")
            } else {
                crate::t!("no", "否")
            }
        );
    }
    Ok(())
}

fn show_workspace_file(filename: &str) -> Result<(), AppError> {
    match workspace::read_workspace_file(filename.to_string()).map_err(AppError::Message)? {
        Some(content) => print!("{content}"),
        None => println!(
            "{}",
            info(crate::t!(
                "Workspace file does not exist.",
                "工作区文件不存在。"
            ))
        ),
    }
    Ok(())
}

fn set_workspace_file(filename: &str, content: Option<String>) -> Result<(), AppError> {
    let content = read_content_arg(content)?;
    workspace::write_workspace_file(filename.to_string(), content).map_err(AppError::Message)?;
    println!(
        "{}",
        success(crate::t!(
            "OpenClaw workspace file saved.",
            "OpenClaw 工作区文件已保存。"
        ))
    );
    Ok(())
}

fn open_workspace_dir() -> Result<(), AppError> {
    workspace::open_workspace_directory((), String::new()).map_err(AppError::Message)?;
    println!(
        "{}",
        success(crate::t!(
            "Opened OpenClaw workspace directory.",
            "已打开 OpenClaw 工作区目录。"
        ))
    );
    Ok(())
}

fn list_memory(json: bool) -> Result<(), AppError> {
    let files = workspace::list_daily_memory_files().map_err(AppError::Message)?;
    if json {
        print_json(&files)?;
        return Ok(());
    }

    if files.is_empty() {
        println!(
            "{}",
            info(crate::t!(
                "No daily memory files found.",
                "未找到每日记忆文件。"
            ))
        );
        return Ok(());
    }

    let mut table = create_table();
    table.set_header(vec![
        crate::t!("File", "文件"),
        crate::t!("Date", "日期"),
        crate::t!("Size", "大小"),
        crate::t!("Preview", "预览"),
    ]);
    for file in files {
        table.add_row(vec![
            file.filename,
            file.date,
            file.size_bytes.to_string(),
            file.preview,
        ]);
    }
    println!("{table}");
    Ok(())
}

fn show_memory_file(filename: &str) -> Result<(), AppError> {
    match workspace::read_daily_memory_file(filename.to_string()).map_err(AppError::Message)? {
        Some(content) => print!("{content}"),
        None => println!(
            "{}",
            info(crate::t!(
                "Daily memory file does not exist.",
                "每日记忆文件不存在。"
            ))
        ),
    }
    Ok(())
}

fn set_memory_file(filename: &str, content: Option<String>) -> Result<(), AppError> {
    let content = read_content_arg(content)?;
    workspace::write_daily_memory_file(filename.to_string(), content).map_err(AppError::Message)?;
    println!(
        "{}",
        success(crate::t!(
            "OpenClaw daily memory file saved.",
            "OpenClaw 每日记忆文件已保存。"
        ))
    );
    Ok(())
}

fn search_memory(query: &str, json: bool) -> Result<(), AppError> {
    let results =
        workspace::search_daily_memory_files(query.to_string()).map_err(AppError::Message)?;
    if json {
        print_json(&results)?;
        return Ok(());
    }

    if results.is_empty() {
        println!(
            "{}",
            info(crate::t!(
                "No daily memory matches found.",
                "未找到匹配的每日记忆。"
            ))
        );
        return Ok(());
    }

    let mut table = create_table();
    table.set_header(vec![
        crate::t!("File", "文件"),
        crate::t!("Matches", "匹配数"),
        crate::t!("Snippet", "片段"),
    ]);
    for result in results {
        table.add_row(vec![
            result.filename,
            result.match_count.to_string(),
            result.snippet,
        ]);
    }
    println!("{table}");
    Ok(())
}

fn delete_memory(filename: &str, yes: bool) -> Result<(), AppError> {
    if !yes {
        let confirm = inquire::Confirm::new(&crate::t!(
            format!("Delete daily memory file '{filename}'?"),
            format!("是否删除每日记忆文件“{filename}”？")
        ))
        .with_default(false)
        .prompt()
        .map_err(|e| {
            AppError::Message(crate::t!(
                format!("Prompt failed: {e}"),
                format!("交互提示失败：{e}")
            ))
        })?;
        if !confirm {
            println!("{}", info(crate::t!("Cancelled.", "已取消。")));
            return Ok(());
        }
    }

    workspace::delete_daily_memory_file(filename.to_string()).map_err(AppError::Message)?;
    println!(
        "{}",
        success(crate::t!(
            "OpenClaw daily memory file deleted.",
            "OpenClaw 每日记忆文件已删除。"
        ))
    );
    Ok(())
}

fn open_memory_dir() -> Result<(), AppError> {
    workspace::open_workspace_directory((), "memory".to_string()).map_err(AppError::Message)?;
    println!(
        "{}",
        success(crate::t!(
            "Opened OpenClaw daily memory directory.",
            "已打开 OpenClaw 每日记忆目录。"
        ))
    );
    Ok(())
}

fn read_json_arg<T: DeserializeOwned>(args: JsonInputArgs, missing: &str) -> Result<T, AppError> {
    let raw = match (args.json, args.file) {
        (Some(json), None) => json,
        (None, Some(path)) => fs::read_to_string(&path).map_err(|e| AppError::io(&path, e))?,
        (None, None) => return Err(AppError::InvalidInput(missing.to_string())),
        (Some(_), Some(_)) => {
            return Err(AppError::InvalidInput(
                crate::t!(
                    "Use either --json or --file, not both.",
                    "请使用 --json 或 --file，不能同时使用。"
                )
                .to_string(),
            ))
        }
    };

    serde_json::from_str(&raw).map_err(|e| {
        AppError::InvalidInput(crate::t!(
            format!("Invalid JSON: {e}"),
            format!("JSON 无效：{e}")
        ))
    })
}

fn read_content_arg(content: Option<String>) -> Result<String, AppError> {
    if let Some(content) = content {
        return Ok(content);
    }

    let mut content = String::new();
    io::stdin()
        .read_to_string(&mut content)
        .map_err(|e| AppError::IoContext {
            context: crate::t!("failed to read stdin", "读取标准输入失败").to_string(),
            source: e,
        })?;
    Ok(content)
}

fn parse_json_value_or_string(raw: &str) -> Value {
    serde_json::from_str(raw).unwrap_or_else(|_| Value::String(raw.to_string()))
}

fn non_empty<'a>(label: &str, value: &'a str) -> Result<&'a str, AppError> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        Err(AppError::InvalidInput(crate::t!(
            format!("{label} cannot be empty."),
            format!("{label} 不能为空。")
        )))
    } else {
        Ok(trimmed)
    }
}

fn set_list_item_at(
    values: &mut [String],
    index: usize,
    value: String,
    label: &str,
) -> Result<(), AppError> {
    let offset = existing_list_offset(values.len(), index, label)?;
    values[offset] = value;
    Ok(())
}

fn insert_list_item_at(
    values: &mut Vec<String>,
    index: usize,
    value: String,
    label: &str,
) -> Result<(), AppError> {
    let offset = insert_list_offset(values.len(), index, label)?;
    values.insert(offset, value);
    Ok(())
}

fn remove_list_item_at(
    values: &mut Vec<String>,
    index: usize,
    label: &str,
) -> Result<(), AppError> {
    let offset = existing_list_offset(values.len(), index, label)?;
    values.remove(offset);
    Ok(())
}

fn existing_list_offset(len: usize, index: usize, label: &str) -> Result<usize, AppError> {
    if index == 0 || index > len {
        return Err(list_index_error(label, index, len, false));
    }
    Ok(index - 1)
}

fn insert_list_offset(len: usize, index: usize, label: &str) -> Result<usize, AppError> {
    if index == 0 || index > len + 1 {
        return Err(list_index_error(label, index, len, true));
    }
    Ok(index - 1)
}

fn list_index_error(label: &str, index: usize, len: usize, insert: bool) -> AppError {
    let max = if insert { len + 1 } else { len };
    if max == 0 {
        AppError::InvalidInput(crate::t!(
            format!("{label} index {index} is out of range; list is empty."),
            format!("{label} 索引 {index} 越界；列表为空。")
        ))
    } else {
        AppError::InvalidInput(crate::t!(
            format!("{label} index {index} is out of range; expected 1..={max}."),
            format!("{label} 索引 {index} 越界；有效范围为 1..={max}。")
        ))
    }
}

fn print_json<T: Serialize>(value: &T) -> Result<(), AppError> {
    println!(
        "{}",
        to_json(value).map_err(|source| AppError::JsonSerialize { source })?
    );
    Ok(())
}

fn print_string_list(label: &str, values: &[String]) {
    if values.is_empty() {
        println!(
            "{}",
            crate::t!(format!("{label}: N/A"), format!("{label}：无"))
        );
        return;
    }

    println!("{label}:");
    for value in values {
        println!("  - {value}");
    }
}

fn print_indexed_string_list(label: &str, values: &[String]) {
    if values.is_empty() {
        println!(
            "{}",
            crate::t!(format!("{label}: N/A"), format!("{label}：无"))
        );
        return;
    }

    println!("{label}:");
    for (index, value) in values.iter().enumerate() {
        println!("  {}. {value}", index + 1);
    }
}

fn print_write_outcome(message: &str, outcome: &OpenClawWriteOutcome) {
    println!("{}", success(message));
    if let Some(path) = outcome.backup_path.as_deref() {
        println!(
            "{}",
            info(&crate::t!(
                format!("Backup: {path}"),
                format!("备份：{path}")
            ))
        );
    }
    if !outcome.warnings.is_empty() {
        print_warnings(&outcome.warnings);
    }
}

fn print_warnings(warnings: &[OpenClawHealthWarning]) {
    for item in warnings {
        let path = item
            .path
            .as_deref()
            .map(|path| format!(" [{path}]"))
            .unwrap_or_default();
        println!(
            "{}",
            warning(&format!("{}{}: {}", item.code, path, item.message))
        );
    }
}

fn blank_as_na(value: &str) -> &str {
    if value.trim().is_empty() {
        crate::t!("N/A", "无")
    } else {
        value
    }
}

impl OpenClawToolsProfile {
    fn as_str(self) -> &'static str {
        match self {
            Self::Minimal => "minimal",
            Self::Coding => "coding",
            Self::Messaging => "messaging",
            Self::Full => "full",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::{
        lock_test_home_and_settings, set_test_home_override, TestHomeSettingsLock,
    };
    use serde_json::json;
    use std::ffi::OsString;
    use tempfile::{tempdir, TempDir};

    struct EnvGuard {
        _lock: TestHomeSettingsLock,
        old_home: Option<OsString>,
        old_userprofile: Option<OsString>,
        old_config_dir: Option<OsString>,
        old_disable_open: Option<OsString>,
        _home: TempDir,
    }

    impl EnvGuard {
        fn new() -> Self {
            let lock = lock_test_home_and_settings();
            let home = tempdir().expect("create temp home");
            let old_home = std::env::var_os("HOME");
            let old_userprofile = std::env::var_os("USERPROFILE");
            let old_config_dir = std::env::var_os("CC_SWITCH_TUI_CONFIG_DIR");
            let old_disable_open = std::env::var_os("CC_SWITCH_TUI_TEST_DISABLE_OPEN");
            std::env::set_var("HOME", home.path());
            std::env::set_var("USERPROFILE", home.path());
            std::env::set_var(
                "CC_SWITCH_TUI_CONFIG_DIR",
                home.path().join(".cc-switch-tui"),
            );
            std::env::set_var("CC_SWITCH_TUI_TEST_DISABLE_OPEN", "1");
            set_test_home_override(Some(home.path()));
            crate::settings::reload_test_settings();
            Self {
                _lock: lock,
                old_home,
                old_userprofile,
                old_config_dir,
                old_disable_open,
                _home: home,
            }
        }

        fn workspace_dir(&self) -> std::path::PathBuf {
            self._home.path().join(".openclaw").join("workspace")
        }

        fn memory_dir(&self) -> std::path::PathBuf {
            self.workspace_dir().join("memory")
        }
    }

    impl Drop for EnvGuard {
        fn drop(&mut self) {
            match &self.old_home {
                Some(value) => std::env::set_var("HOME", value),
                None => std::env::remove_var("HOME"),
            }
            match &self.old_userprofile {
                Some(value) => std::env::set_var("USERPROFILE", value),
                None => std::env::remove_var("USERPROFILE"),
            }
            match &self.old_config_dir {
                Some(value) => std::env::set_var("CC_SWITCH_TUI_CONFIG_DIR", value),
                None => std::env::remove_var("CC_SWITCH_TUI_CONFIG_DIR"),
            }
            match &self.old_disable_open {
                Some(value) => std::env::set_var("CC_SWITCH_TUI_TEST_DISABLE_OPEN", value),
                None => std::env::remove_var("CC_SWITCH_TUI_TEST_DISABLE_OPEN"),
            }
            set_test_home_override(self.old_home.as_deref().map(Path::new));
            crate::settings::reload_test_settings();
        }
    }

    #[test]
    fn openclaw_validation_errors_follow_language() {
        for (language, expected) in [
            (crate::i18n::Language::English, "index 0 is out of range"),
            (crate::i18n::Language::Chinese, "索引 0 越界"),
        ] {
            let _lang = crate::i18n::use_test_language(language);
            let AppError::InvalidInput(message) = list_index_error("Fallbacks", 0, 2, false) else {
                panic!("invalid input");
            };
            assert!(message.contains(expected));
            assert!(message.contains("1..=2"));
        }
    }

    #[test]
    fn config_openclaw_env_put_stores_json_values() {
        let _env = EnvGuard::new();

        put_env("OPENCLAW_DEBUG", "true").expect("put env");

        let env = get_env_config().expect("load env");
        assert_eq!(env.vars.get("OPENCLAW_DEBUG"), Some(&json!(true)));
    }

    #[test]
    fn config_openclaw_tools_set_normalizes_rules() {
        let _env = EnvGuard::new();

        set_tools(JsonInputArgs {
            json: Some(
                r#"{"profile":"coding","allow":[" Read ",""],"deny":[" Bash(rm*) "]}"#.to_string(),
            ),
            file: None,
        })
        .expect("set tools");

        let tools = get_tools_config().expect("load tools");
        assert_eq!(tools.profile.as_deref(), Some("coding"));
        assert_eq!(tools.allow, vec!["Read"]);
        assert_eq!(tools.deny, vec!["Bash(rm*)"]);
    }

    #[test]
    fn config_openclaw_tools_rule_position_commands_edit_one_row() {
        let _env = EnvGuard::new();

        set_tools(JsonInputArgs {
            json: Some(r#"{"allow":[" Read ","Read","Write"],"deny":[" Bash(rm*) "]}"#.to_string()),
            file: None,
        })
        .expect("seed tools");

        remove_rule_at(ToolsRuleKind::Allow, 2).expect("remove one duplicate by index");
        insert_rule_at(ToolsRuleKind::Allow, 2, " Edit ").expect("insert by index");
        set_rule_at(ToolsRuleKind::Deny, 1, " Bash(ls*) ").expect("set deny by index");

        let tools = get_tools_config().expect("load tools");
        assert_eq!(tools.allow, vec!["Read", "Edit", "Write"]);
        assert_eq!(tools.deny, vec!["Bash(ls*)"]);
    }

    #[test]
    fn config_openclaw_list_position_commands_reject_out_of_range_indexes() {
        let _env = EnvGuard::new();

        set_tools(JsonInputArgs {
            json: Some(r#"{"allow":["Read"]}"#.to_string()),
            file: None,
        })
        .expect("seed tools");

        let zero = remove_rule_at(ToolsRuleKind::Allow, 0).expect_err("index is 1-based");
        assert!(zero.to_string().contains("expected 1..=1"));

        let too_large = insert_rule_at(ToolsRuleKind::Allow, 3, "Write")
            .expect_err("insert index only allows len+1");
        assert!(too_large.to_string().contains("expected 1..=2"));
    }

    #[test]
    fn config_openclaw_health_reports_typed_slice_parse_warnings() {
        let _env = EnvGuard::new();
        crate::openclaw_config::write_openclaw_config_source(
            r#"{
  models: {
    mode: 'merge',
    providers: {},
  },
  tools: 'not-an-object',
}
"#,
        )
        .expect("seed malformed tools config");

        let warnings = openclaw_health_warnings().expect("scan health");

        assert!(warnings.iter().any(|warning| {
            warning.code == "config_parse_failed" && warning.path.as_deref() == Some("tools")
        }));
    }

    #[test]
    fn config_openclaw_agents_runtime_migrates_legacy_timeout() {
        let _env = EnvGuard::new();
        crate::openclaw_config::write_openclaw_config_source(
            r#"{
  models: {
    mode: 'merge',
    providers: {},
  },
  agents: {
    defaults: {
      timeout: 30,
    },
  },
}
"#,
        )
        .expect("seed legacy agents defaults");

        set_runtime(OpenClawRuntimeField::ContextTokens, "4096").expect("set runtime");

        let defaults = get_agents_defaults()
            .expect("load agents defaults")
            .expect("agents defaults should exist");
        assert!(!defaults.extra.contains_key("timeout"));
        assert_eq!(defaults.extra.get("timeoutSeconds"), Some(&json!(30)));
        assert_eq!(defaults.extra.get("contextTokens"), Some(&json!(4096)));
    }

    #[test]
    fn config_openclaw_agents_runtime_set_allows_unrelated_legacy_timeout_strings() {
        let _env = EnvGuard::new();
        crate::openclaw_config::write_openclaw_config_source(
            r#"{
  models: {
    mode: 'merge',
    providers: {},
  },
  agents: {
    defaults: {
      workspace: 'existing-workspace',
      timeout: 'manual-value',
    },
  },
}
"#,
        )
        .expect("seed string legacy timeout");

        set_runtime(OpenClawRuntimeField::Workspace, "next-workspace").expect("set runtime");

        let defaults = get_agents_defaults()
            .expect("load agents defaults")
            .expect("agents defaults should exist");
        assert_eq!(
            defaults.extra.get("workspace"),
            Some(&json!("next-workspace"))
        );
        assert_eq!(
            defaults.extra.get("timeoutSeconds"),
            Some(&json!("manual-value"))
        );
        assert!(!defaults.extra.contains_key("timeout"));
    }

    #[test]
    fn config_openclaw_agents_fallback_position_commands_edit_one_row() {
        let _env = EnvGuard::new();

        set_agents(JsonInputArgs {
            json: Some(
                r#"{"model":{"primary":"demo/primary","fallbacks":["demo/a","demo/a","demo/c"]}}"#
                    .to_string(),
            ),
            file: None,
        })
        .expect("seed agents");

        remove_fallback_at(2).expect("remove one duplicate by index");
        insert_fallback_at(2, " demo/b ").expect("insert by index");
        set_fallback_at(3, " demo/d ").expect("set by index");

        let defaults = get_agents_defaults()
            .expect("load agents defaults")
            .expect("agents defaults should exist");
        let model = defaults.model.expect("model defaults should exist");
        assert_eq!(model.primary, "demo/primary");
        assert_eq!(model.fallbacks, vec!["demo/a", "demo/b", "demo/d"]);
    }

    #[test]
    fn config_openclaw_workspace_rejects_unlisted_file() {
        let _env = EnvGuard::new();

        let err = workspace_exists("NOT_ALLOWED.md", false).expect_err("reject invalid file");

        assert!(err.to_string().contains("Invalid workspace filename"));
    }

    #[test]
    fn config_openclaw_memory_rejects_invalid_filename() {
        let _env = EnvGuard::new();

        let err = show_memory_file("today.md").expect_err("reject invalid file");

        assert!(err.to_string().contains("Invalid daily memory filename"));
    }

    #[test]
    fn config_openclaw_workspace_open_dir_creates_workspace_directory() {
        let env = EnvGuard::new();

        open_workspace_dir().expect("open workspace dir");

        assert!(env.workspace_dir().is_dir());
        assert!(!env.memory_dir().exists());
    }

    #[test]
    fn config_openclaw_memory_open_dir_creates_daily_memory_directory() {
        let env = EnvGuard::new();

        open_memory_dir().expect("open memory dir");

        assert!(env.memory_dir().is_dir());
    }
}
