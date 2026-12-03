use clap::Subcommand;
use std::fs;
use std::path::{Path, PathBuf};

use crate::app_config::AppType;
use crate::cli::commands::config_common;
use crate::cli::commands::config_openclaw;
use crate::cli::commands::config_s3;
use crate::cli::commands::config_webdav;
use crate::cli::i18n::texts;
use crate::cli::ui::{error, highlight, info, success, to_json, warning};
use crate::error::AppError;
use crate::services::ConfigService;
use crate::store::AppState;

#[derive(Subcommand)]
pub enum ConfigCommand {
    /// Show current configuration
    #[command(about = crate::t!("Show current configuration", "显示当前配置"), long_about = crate::t!("Show current configuration", "显示当前配置"))]
    Show,
    /// Show configuration file path
    #[command(about = crate::t!("Show configuration file path", "显示配置文件路径"), long_about = crate::t!("Show configuration file path", "显示配置文件路径"))]
    Path,
    /// Export configuration to file
    #[command(about = crate::t!("Export configuration to file", "将配置导出到文件"), long_about = crate::t!("Export configuration to file", "将配置导出到文件"))]
    Export {
        /// Output file path
        #[arg(help = crate::t!("Output file path", "输出文件路径"), long_help = crate::t!("Output file path", "输出文件路径"))]
        file: PathBuf,
    },
    /// Import configuration from file
    #[command(about = crate::t!("Import configuration from file", "从文件导入配置"), long_about = crate::t!("Import configuration from file", "从文件导入配置"))]
    Import {
        /// Input file path
        #[arg(help = crate::t!("Input file path", "输入文件路径"), long_help = crate::t!("Input file path", "输入文件路径"))]
        file: PathBuf,
    },
    /// Create a backup of current configuration
    #[command(about = crate::t!("Create a backup of current configuration", "创建当前配置的备份"), long_about = crate::t!("Create a backup of current configuration", "创建当前配置的备份"))]
    Backup {
        /// Optional custom name for the backup
        #[arg(help = crate::t!("Optional custom name for the backup", "可选的备份自定义名称"), long_help = crate::t!("Optional custom name for the backup", "可选的备份自定义名称"))]
        #[arg(long)]
        name: Option<String>,
    },
    /// Restore from a backup
    #[command(about = crate::t!("Restore from a backup", "从备份恢复"), long_about = crate::t!("Restore from a backup", "从备份恢复"))]
    Restore {
        /// Backup ID to restore (from list)
        #[arg(help = crate::t!("Backup ID to restore (from list)", "要恢复的备份 ID（来自备份列表）"), long_help = crate::t!("Backup ID to restore (from list)", "要恢复的备份 ID（来自备份列表）"))]
        #[arg(long, conflicts_with = "file")]
        backup: Option<String>,

        /// External file path to restore from
        #[arg(help = crate::t!("External file path to restore from", "用于恢复的外部文件路径"), long_help = crate::t!("External file path to restore from", "用于恢复的外部文件路径"))]
        #[arg(long, conflicts_with = "backup")]
        file: Option<PathBuf>,
    },
    /// Validate configuration file
    #[command(about = crate::t!("Validate configuration file", "验证配置文件"), long_about = crate::t!("Validate configuration file", "验证配置文件"))]
    Validate,
    /// Reset to default configuration
    #[command(about = crate::t!("Reset to default configuration", "重置为默认配置"), long_about = crate::t!("Reset to default configuration", "重置为默认配置"))]
    Reset,

    /// Manage common configuration snippet (per app)
    #[command(about = crate::t!("Manage common configuration snippet (per app)", "按应用管理通用配置片段"), long_about = crate::t!("Manage common configuration snippet (per app)", "按应用管理通用配置片段"))]
    #[command(subcommand)]
    Common(config_common::CommonConfigCommand),

    /// Manage OpenClaw config, workspace, and daily memory
    #[command(about = crate::t!("Manage OpenClaw config, workspace, and daily memory", "管理 OpenClaw 配置、工作区和每日记忆"), long_about = crate::t!("Manage OpenClaw config, workspace, and daily memory", "管理 OpenClaw 配置、工作区和每日记忆"))]
    #[command(name = "openclaw", subcommand)]
    OpenClaw(config_openclaw::OpenClawCommand),

    /// Manage WebDAV sync settings and operations
    #[command(about = crate::t!("Manage WebDAV sync settings and operations", "管理 WebDAV 同步设置和操作"), long_about = crate::t!("Manage WebDAV sync settings and operations", "管理 WebDAV 同步设置和操作"))]
    #[command(name = "webdav", subcommand)]
    WebDav(config_webdav::WebDavCommand),

    /// Manage S3-compatible sync settings and operations
    #[command(about = crate::t!("Manage S3-compatible sync settings and operations", "管理 S3 兼容同步设置和操作"), long_about = crate::t!("Manage S3-compatible sync settings and operations", "管理 S3 兼容同步设置和操作"))]
    #[command(name = "s3", subcommand)]
    S3(config_s3::S3Command),
}

pub fn execute(cmd: ConfigCommand, app: Option<AppType>) -> Result<(), AppError> {
    match cmd {
        ConfigCommand::Show => show_config(),
        ConfigCommand::Path => show_path(),
        ConfigCommand::Export { file } => export_config(&file),
        ConfigCommand::Import { file } => import_config(&file),
        ConfigCommand::Backup { name } => backup_config(name.as_deref()),
        ConfigCommand::Restore { backup, file } => {
            restore_config(backup.as_deref(), file.as_deref())
        }
        ConfigCommand::Validate => validate_config(),
        ConfigCommand::Reset => reset_config(),
        ConfigCommand::Common(cmd) => config_common::execute(cmd, app.unwrap_or(AppType::Claude)),
        ConfigCommand::OpenClaw(cmd) => config_openclaw::execute(cmd),
        ConfigCommand::WebDav(cmd) => config_webdav::execute(cmd),
        ConfigCommand::S3(cmd) => config_s3::execute(cmd),
    }
}

fn get_state() -> Result<AppState, AppError> {
    AppState::try_new()
}

fn show_config() -> Result<(), AppError> {
    let state = get_state()?;
    let config = state.config.read()?;

    println!(
        "{}",
        highlight(crate::t!("Current Configuration", "当前配置"))
    );
    println!("{}", "=".repeat(50));
    println!();

    // Display in pretty JSON format
    let json = to_json(&*config).map_err(|e| AppError::Message(e.to_string()))?;
    println!("{}", json);

    Ok(())
}

fn show_path() -> Result<(), AppError> {
    let config_dir = crate::config::get_app_config_dir();
    let db_path = config_dir.join("cc-switch-tui.db");
    let legacy_config_path = config_dir.join("config.json");

    println!(
        "{}",
        highlight(crate::t!("Configuration Paths", "配置路径"))
    );
    println!("{}", "=".repeat(50));
    println!(
        "{}",
        crate::t!(
            format!("DB file:      {}", db_path.display()),
            format!("数据库文件：  {}", db_path.display())
        )
    );
    println!(
        "{}",
        crate::t!(
            format!("Legacy JSON:  {}", legacy_config_path.display()),
            format!("旧版 JSON：   {}", legacy_config_path.display())
        )
    );
    println!(
        "{}",
        crate::t!(
            format!("Config dir:   {}", config_dir.display()),
            format!("配置目录：    {}", config_dir.display())
        )
    );

    // Check if DB file exists
    if db_path.exists() {
        println!(
            "{}",
            crate::t!(
                format!("\n{} Database exists", success("✓")),
                format!("\n{} 数据库已存在", success("✓"))
            )
        );

        // Show file size
        if let Ok(metadata) = fs::metadata(&db_path) {
            println!(
                "{}",
                crate::t!(
                    format!("File size:    {} bytes", metadata.len()),
                    format!("文件大小：    {} 字节", metadata.len())
                )
            );
        }
    } else {
        println!(
            "{}",
            crate::t!(
                format!("\n{} Database file does not exist", error("✗")),
                format!("\n{} 数据库文件不存在", error("✗"))
            )
        );
        println!(
            "{}",
            info(crate::t!(
                "Run cc-switch-tui once to create the database.",
                "请运行一次 cc-switch-tui 来创建数据库。"
            ))
        );
    }

    // Show backup directory
    let backup_dir = config_dir.join("backups");
    if backup_dir.exists() {
        if let Ok(entries) = fs::read_dir(&backup_dir) {
            let count = entries.filter_map(|e| e.ok()).count();
            println!(
                "{}",
                crate::t!(
                    format!("\nBackups dir:  {}", backup_dir.display()),
                    format!("\n备份目录：    {}", backup_dir.display())
                )
            );
            println!(
                "{}",
                crate::t!(
                    format!("Backups:      {} backup(s) found", count),
                    format!("备份：        找到 {} 个备份", count)
                )
            );
        }
    }

    Ok(())
}

fn export_config(file: &Path) -> Result<(), AppError> {
    println!(
        "{}",
        info(&crate::t!(
            format!("Exporting configuration to {}...", file.display()),
            format!("正在导出配置到 {}…", file.display())
        ))
    );

    // Check if target file already exists
    if file.exists() {
        let confirm = inquire::Confirm::new(&crate::t!(
            format!("File '{}' already exists. Overwrite?", file.display()),
            format!("文件“{}”已存在。是否覆盖？", file.display())
        ))
        .with_default(false)
        .prompt()
        .map_err(|e| {
            AppError::Message(crate::t!(
                format!("Prompt failed: {}", e),
                format!("交互提示失败：{}", e)
            ))
        })?;

        if !confirm {
            println!("{}", info(crate::t!("Cancelled.", "已取消。")));
            return Ok(());
        }
    }

    // Ensure parent directory exists
    if let Some(parent) = file.parent() {
        fs::create_dir_all(parent).map_err(|e| AppError::io(parent, e))?;
    }

    // Export configuration
    ConfigService::export_config_to_path(file)?;

    println!(
        "{}",
        success(&crate::t!(
            format!("✓ Configuration exported to {}", file.display()),
            format!("✓ 配置已导出到 {}", file.display())
        ))
    );

    Ok(())
}

fn import_config(file: &Path) -> Result<(), AppError> {
    println!(
        "{}",
        info(&crate::t!(
            format!("Importing configuration from {}...", file.display()),
            format!("正在从 {} 导入配置…", file.display())
        ))
    );

    // Check if source file exists
    if !file.exists() {
        return Err(AppError::Message(crate::t!(
            format!("File '{}' not found", file.display()),
            format!("未找到文件“{}”", file.display())
        )));
    }

    // Confirm import
    println!();
    println!("{}", highlight(crate::t!("Warning:", "警告：")));
    println!(
        "{}",
        crate::t!(
            "This will replace your current database with the imported SQL backup.".to_string(),
            "这将使用导入的 SQL 备份替换当前数据库。".to_string()
        )
    );
    println!(
        "{}",
        crate::t!(
            "A backup will be created automatically.".to_string(),
            "系统将自动创建备份。".to_string()
        )
    );
    println!();

    let confirm = inquire::Confirm::new(crate::t!("Continue with import?", "是否继续导入？"))
        .with_default(false)
        .prompt()
        .map_err(|e| {
            AppError::Message(crate::t!(
                format!("Prompt failed: {}", e),
                format!("交互提示失败：{}", e)
            ))
        })?;

    if !confirm {
        println!("{}", info(crate::t!("Cancelled.", "已取消。")));
        return Ok(());
    }

    // Perform import
    let state = get_state()?;
    let (backup_id, post_sync_warning) =
        ConfigService::import_config_from_path_with_warning(file, &state)?;
    print_post_restore_warning(post_sync_warning.as_deref());

    println!(
        "{}",
        success(&crate::t!(
            format!("✓ Configuration imported from {}", file.display()),
            format!("✓ 已从 {} 导入配置", file.display())
        ))
    );
    if !backup_id.is_empty() {
        println!(
            "{}",
            info(&crate::t!(
                format!("  Backup created: {}", backup_id),
                format!("  已创建备份：{}", backup_id)
            ))
        );
    }
    println!();
    println!(
        "{}",
        info(crate::t!(
            "Note: Restart your CLI clients to apply the changes.",
            "提示：请重启 CLI 客户端以应用更改。"
        ))
    );

    Ok(())
}

fn backup_config(custom_name: Option<&str>) -> Result<(), AppError> {
    let config_path = crate::config::get_app_config_path();

    if let Some(name) = custom_name {
        println!(
            "{}",
            info(&crate::t!(
                format!("Creating backup with name '{}'...", name),
                format!("正在创建名为“{}”的备份…", name)
            ))
        );
    } else {
        println!(
            "{}",
            info(crate::t!(
                "Creating backup of current configuration...",
                "正在备份当前配置…"
            ))
        );
    }

    let backup_id = ConfigService::create_backup(&config_path, custom_name.map(|s| s.to_string()))?;

    if backup_id.is_empty() {
        println!(
            "{}",
            error(crate::t!("Failed to create backup.", "创建备份失败。"))
        );
    } else {
        let backup_dir = config_path.parent().unwrap().join("backups");
        let backup_file = backup_dir.join(format!("{}.sql", backup_id));

        println!(
            "{}",
            success(&crate::t!(
                format!("✓ Backup created: {}", backup_id),
                format!("✓ 已创建备份：{}", backup_id)
            ))
        );
        println!(
            "{}",
            crate::t!(
                format!("Location: {}", backup_file.display()),
                format!("位置：{}", backup_file.display())
            )
        );
    }

    Ok(())
}

fn restore_config(backup_id: Option<&str>, file_path: Option<&Path>) -> Result<(), AppError> {
    let config_path = crate::config::get_app_config_path();

    // 情况1：指定了备份 ID
    if let Some(id) = backup_id {
        println!(
            "{}",
            info(&crate::t!(
                format!("Restoring from backup '{}'...", id),
                format!("正在从备份“{}”恢复…", id)
            ))
        );

        let confirm = inquire::Confirm::new(crate::t!(
            "This will replace your current configuration. Continue?",
            "这将替换当前配置。是否继续？"
        ))
        .with_default(false)
        .prompt()
        .map_err(|e| {
            AppError::Message(crate::t!(
                format!("Prompt failed: {}", e),
                format!("交互提示失败：{}", e)
            ))
        })?;

        if !confirm {
            println!("{}", info(crate::t!("Cancelled.", "已取消。")));
            return Ok(());
        }

        let state = get_state()?;
        let (pre_restore_backup, post_sync_warning) =
            ConfigService::restore_from_backup_id_with_warning(id, &state)?;
        print_post_restore_warning(post_sync_warning.as_deref());

        println!(
            "{}",
            success(&crate::t!(
                format!("✓ Configuration restored from backup '{}'", id),
                format!("✓ 已从备份“{}”恢复配置", id)
            ))
        );
        if !pre_restore_backup.is_empty() {
            println!(
                "{}",
                info(&crate::t!(
                    format!("  Pre-restore backup: {}", pre_restore_backup),
                    format!("  恢复前的备份：{}", pre_restore_backup)
                ))
            );
        }
        println!();
        println!(
            "{}",
            info(crate::t!(
                "Note: Restart your CLI clients to apply the changes.",
                "提示：请重启 CLI 客户端以应用更改。"
            ))
        );

        return Ok(());
    }

    // 情况2：指定了文件路径
    if let Some(file) = file_path {
        println!(
            "{}",
            info(&crate::t!(
                format!("Restoring configuration from {}...", file.display()),
                format!("正在从 {} 恢复配置…", file.display())
            ))
        );

        if !file.exists() {
            return Err(AppError::Message(crate::t!(
                format!("File '{}' not found", file.display()),
                format!("未找到文件“{}”", file.display())
            )));
        }

        println!();
        println!("{}", highlight(crate::t!("Warning:", "警告：")));
        println!(
            "{}",
            crate::t!(
                "This will replace your current database with the SQL backup file.".to_string(),
                "这将使用 SQL 备份文件替换当前数据库。".to_string()
            )
        );
        println!(
            "{}",
            crate::t!(
                "A backup of the current state will be created first.".to_string(),
                "系统会先备份当前状态。".to_string()
            )
        );
        println!();

        let confirm = inquire::Confirm::new(texts::config_restore_confirm_prompt())
            .with_default(false)
            .prompt()
            .map_err(|e| {
                AppError::Message(crate::t!(
                    format!("Prompt failed: {}", e),
                    format!("交互提示失败：{}", e)
                ))
            })?;

        if !confirm {
            println!("{}", info(crate::t!("Cancelled.", "已取消。")));
            return Ok(());
        }

        let state = get_state()?;
        let (pre_restore_backup, post_sync_warning) =
            ConfigService::import_config_from_path_with_warning(file, &state)?;
        print_post_restore_warning(post_sync_warning.as_deref());

        println!(
            "{}",
            success(&crate::t!(
                format!("✓ Configuration restored from {}", file.display()),
                format!("✓ 已从 {} 恢复配置", file.display())
            ))
        );
        if !pre_restore_backup.is_empty() {
            println!(
                "{}",
                info(&crate::t!(
                    format!("  Pre-restore backup: {}", pre_restore_backup),
                    format!("  恢复前的备份：{}", pre_restore_backup)
                ))
            );
        }
        println!();
        println!(
            "{}",
            info(crate::t!(
                "Note: Restart your CLI clients to apply the changes.",
                "提示：请重启 CLI 客户端以应用更改。"
            ))
        );

        return Ok(());
    }

    // 情况3：无参数，显示交互式列表
    println!("{}", highlight(texts::available_backups()));
    println!("{}", "=".repeat(50));

    let backups = ConfigService::list_backups(&config_path)?;

    if backups.is_empty() {
        println!();
        println!("{}", info(texts::no_backups_found()));
        println!("{}", info(texts::create_backup_first_hint()));
        return Ok(());
    }

    println!();
    println!("{}", texts::found_backups(backups.len()));
    println!();

    let choices: Vec<String> = backups
        .iter()
        .map(|b| format!("{} - {}", b.display_name, b.id))
        .collect();

    let selection = inquire::Select::new(texts::select_backup_to_restore(), choices)
        .prompt()
        .map_err(|_| AppError::Message(texts::selection_cancelled().to_string()))?;

    let selected_backup = backups
        .iter()
        .find(|b| selection.contains(&b.id))
        .ok_or_else(|| AppError::Message(texts::invalid_selection().to_string()))?;

    println!();
    println!("{}", highlight(texts::warning_title()));
    println!("{}", texts::config_restore_warning_replace());
    println!("{}", texts::config_restore_warning_pre_backup());
    println!();

    let confirm = inquire::Confirm::new(texts::config_restore_confirm_prompt())
        .with_default(false)
        .prompt()
        .map_err(|e| {
            AppError::Message(crate::t!(
                format!("Prompt failed: {}", e),
                format!("交互提示失败：{}", e)
            ))
        })?;

    if !confirm {
        println!("{}", info(texts::cancelled()));
        return Ok(());
    }

    let state = get_state()?;
    let (pre_restore_backup, post_sync_warning) =
        ConfigService::restore_from_backup_id_with_warning(&selected_backup.id, &state)?;
    print_post_restore_warning(post_sync_warning.as_deref());

    println!(
        "{}",
        success(&crate::t!(
            format!(
                "✓ Configuration restored from: {}",
                selected_backup.display_name
            ),
            format!("✓ 已从以下备份恢复配置：{}", selected_backup.display_name)
        ))
    );
    if !pre_restore_backup.is_empty() {
        println!(
            "{}",
            info(&crate::t!(
                format!("  Pre-restore backup: {}", pre_restore_backup),
                format!("  恢复前的备份：{}", pre_restore_backup)
            ))
        );
    }
    println!();
    println!(
        "{}",
        info(crate::t!(
            "Note: Restart your CLI clients to apply the changes.",
            "提示：请重启 CLI 客户端以应用更改。"
        ))
    );

    Ok(())
}

fn print_post_restore_warning(error: Option<&str>) {
    let Some(error) = error else { return };
    let en = format!("Live config sync after restore failed: {error}");
    let zh = format!("恢复后同步 live 配置失败: {error}");
    println!("{}", warning(crate::t!(&en, &zh)));
}

fn validate_config() -> Result<(), AppError> {
    let config_dir = crate::config::get_app_config_dir();
    let db_path = config_dir.join("cc-switch-tui.db");

    println!(
        "{}",
        info(crate::t!("Validating database...", "正在验证数据库…"))
    );
    println!();

    if !db_path.exists() {
        println!(
            "{}",
            error(crate::t!(
                "✗ Database file does not exist",
                "✗ 数据库文件不存在"
            ))
        );
        println!(
            "{}",
            crate::t!(
                format!("Path: {}", db_path.display()),
                format!("路径：{}", db_path.display())
            )
        );
        return Ok(());
    }

    println!(
        "{}",
        crate::t!(
            format!("{} Database file exists", success("✓")),
            format!("{} 数据库文件已存在", success("✓"))
        )
    );
    println!(
        "{}",
        crate::t!(
            format!("Path: {}", db_path.display()),
            format!("路径：{}", db_path.display())
        )
    );

    let db = crate::Database::init()?;
    println!(
        "{}",
        crate::t!(
            format!("{} Database schema is readable", success("✓")),
            format!("{} 数据库结构可读取", success("✓"))
        )
    );

    // Show some stats
    let claude_count = db.get_all_providers("claude")?.len();
    let codex_count = db.get_all_providers("codex")?.len();
    let gemini_count = db.get_all_providers("gemini")?.len();
    let mcp_count = db.get_all_mcp_servers()?.len();
    let skills_count = db.get_all_installed_skills()?.len();

    println!();
    println!(
        "{}",
        highlight(crate::t!("Database Summary:", "数据库摘要："))
    );
    println!(
        "{}",
        crate::t!(
            format!("Claude providers:  {}", claude_count),
            format!("Claude 供应商：   {}", claude_count)
        )
    );
    println!(
        "{}",
        crate::t!(
            format!("Codex providers:   {}", codex_count),
            format!("Codex 供应商：    {}", codex_count)
        )
    );
    println!(
        "{}",
        crate::t!(
            format!("Gemini providers:  {}", gemini_count),
            format!("Gemini 供应商：   {}", gemini_count)
        )
    );
    println!(
        "{}",
        crate::t!(
            format!("MCP servers:       {}", mcp_count),
            format!("MCP 服务器：      {}", mcp_count)
        )
    );
    println!(
        "{}",
        crate::t!(
            format!("Skills installed:  {}", skills_count),
            format!("已安装技能：      {}", skills_count)
        )
    );

    println!();
    println!(
        "{}",
        success(crate::t!(
            "✓ Database validation passed",
            "✓ 数据库验证通过"
        ))
    );

    Ok(())
}

fn reset_config() -> Result<(), AppError> {
    println!(
        "{}",
        highlight(crate::t!("Reset Configuration", "重置配置"))
    );
    println!("{}", "=".repeat(50));
    println!();
    println!("{}", highlight(crate::t!("Warning:", "警告：")));
    println!(
        "{}",
        crate::t!(
            "This will delete your current configuration and create a fresh default one."
                .to_string(),
            "这将删除当前配置并创建全新的默认配置。".to_string()
        )
    );
    println!(
        "{}",
        crate::t!(
            "All your providers, MCP servers, and settings will be lost.".to_string(),
            "所有供应商、MCP 服务器和设置都将丢失。".to_string()
        )
    );
    println!();
    println!(
        "{}",
        info(crate::t!(
            "Consider creating a backup first:",
            "建议先创建备份："
        ))
    );
    println!("  cc-switch-tui config backup");
    println!();

    let confirm = inquire::Confirm::new(crate::t!(
        "Are you sure you want to reset to default configuration?",
        "确定要重置为默认配置吗？"
    ))
    .with_default(false)
    .prompt()
    .map_err(|e| {
        AppError::Message(crate::t!(
            format!("Prompt failed: {}", e),
            format!("交互提示失败：{}", e)
        ))
    })?;

    if !confirm {
        println!("{}", info(crate::t!("Cancelled.", "已取消。")));
        return Ok(());
    }

    // Create a backup before reset (SQL)
    let config_path = crate::config::get_app_config_path();
    let backup_id = ConfigService::create_backup(&config_path, None)?;

    // Delete the database file
    let db_path = crate::config::get_app_config_dir().join("cc-switch-tui.db");
    if db_path.exists() {
        fs::remove_file(&db_path).map_err(|e| AppError::io(&db_path, e))?;
    }

    // Recreate empty DB
    let _ = crate::Database::init()?;

    println!(
        "{}",
        success(crate::t!(
            "✓ Configuration reset to defaults",
            "✓ 配置已重置为默认值"
        ))
    );
    if !backup_id.is_empty() {
        println!(
            "{}",
            info(&crate::t!(
                format!("  Backup created: {}", backup_id),
                format!("  已创建备份：{}", backup_id)
            ))
        );
        println!(
            "{}",
            info(crate::t!(
                "  You can restore it later using: cc-switch-tui config restore",
                "  之后可使用以下命令恢复：cc-switch-tui config restore"
            ))
        );
    }

    Ok(())
}

#[cfg(test)]
mod localization_tests {
    use crate::cli::commands::{
        auth, completions, config_common, config_openclaw, config_s3, config_webdav, deeplink,
        failover, hermes, proxy,
    };
    use crate::i18n::{use_test_language, Language};
    use clap::{Args, Command, Subcommand};

    fn assert_language(command: &Command, language: Language) {
        // Framework-generated help is localized by the shared Command wrapper.
        if command.get_name() == "help" {
            return;
        }
        let check = |text: &clap::builder::StyledStr| {
            let text = text.to_string();
            let has_chinese = text.chars().any(|c| ('\u{4e00}'..='\u{9fff}').contains(&c));
            assert_eq!(
                has_chinese,
                language == Language::Chinese,
                "{}: {text}",
                command.get_name()
            );
        };
        for text in [
            command.get_about(),
            command.get_long_about(),
            command.get_after_long_help(),
        ]
        .into_iter()
        .flatten()
        {
            check(text);
        }
        for arg in command.get_arguments() {
            if matches!(arg.get_id().as_str(), "help" | "version") {
                continue;
            }
            for text in [arg.get_help(), arg.get_long_help()].into_iter().flatten() {
                check(text);
            }
        }
        for child in command.get_subcommands() {
            assert_language(child, language);
        }
    }

    #[test]
    fn config_auth_and_operations_help_follow_language_without_changing_commands() {
        for language in [Language::English, Language::Chinese] {
            let _lang = use_test_language(language);
            let mut commands = vec![
                super::ConfigCommand::augment_subcommands(Command::new("config")),
                config_common::CommonConfigCommand::augment_subcommands(Command::new("common")),
                config_openclaw::OpenClawCommand::augment_subcommands(Command::new("openclaw")),
                config_s3::S3Command::augment_subcommands(Command::new("s3")),
                config_webdav::WebDavCommand::augment_subcommands(Command::new("webdav")),
                auth::AuthCommand::augment_subcommands(Command::new("auth")),
                failover::FailoverCommand::augment_subcommands(Command::new("failover")),
                hermes::HermesCommand::augment_subcommands(Command::new("hermes")),
                proxy::ProxyCommand::augment_subcommands(Command::new("proxy")),
                completions::CompletionsCommand::augment_args(Command::new("completions")),
                deeplink::DeeplinkCommand::augment_args(Command::new("deeplink")),
            ];
            #[cfg(unix)]
            commands.push(
                crate::cli::commands::daemon::DaemonCommand::augment_subcommands(Command::new(
                    "daemon",
                )),
            );
            for command in &mut commands {
                command.build();
                assert_language(command, language);
                assert!(!command.render_long_help().to_string().is_empty());
            }
            let command = super::ConfigCommand::augment_subcommands(Command::new("config"));
            assert!(command
                .try_get_matches_from(["config", "common", "set", "--json", "{}"])
                .is_ok());
        }
    }
}
