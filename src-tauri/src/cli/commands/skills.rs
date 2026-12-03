use clap::Subcommand;
use std::future::Future;

use crate::app_config::{AppType, SkillApps};
use crate::cli::commands::app_targets::{
    app_target_names, app_targets_or_default, parse_app_targets, supported_app_target_labels,
};
use crate::cli::i18n::texts;
use crate::cli::ui::{create_table, highlight, info, success};
use crate::error::AppError;
use crate::services::skill::{ImportSkillSelection, SkillRepo, SkillStorageLocation, SyncMethod};
use crate::services::SkillService;

#[derive(Subcommand)]
pub enum SkillsCommand {
    /// List installed skills (from SSOT + database state)
    List,
    /// Discover available skills (from enabled repos)
    #[command(alias = "search")]
    Discover {
        /// Optional query filter (matches name/directory)
        query: Option<String>,
    },
    /// Search the public skills.sh marketplace
    #[command(alias = "marketplace")]
    Market {
        /// Search query
        query: String,
        /// Maximum number of results to show
        #[arg(long, default_value_t = 20)]
        limit: usize,
        /// Result offset for pagination
        #[arg(long, default_value_t = 0)]
        offset: usize,
    },
    /// Install a skill (SSOT -> app skills dir)
    Install {
        /// Skill directory name or full key (owner/name:directory)
        spec: String,
    },
    /// Manually check installed repository-backed skills for updates
    CheckUpdates,
    /// Manually update one repository-backed skill or every detected update
    Update {
        /// Installed skill directory or id
        #[arg(
            value_name = "SPEC",
            required_unless_present = "all",
            conflicts_with = "all"
        )]
        spec: Option<String>,
        /// Update every skill reported by a fresh manual check
        #[arg(long)]
        all: bool,
    },
    /// Uninstall a skill (remove from SSOT and app dirs)
    Uninstall {
        /// Skill directory or id
        spec: String,
    },
    /// Enable a skill for the selected app
    Enable {
        /// Skill directory or id
        spec: String,
        /// Target apps. Accepts repeated values or comma-separated backend ids.
        #[arg(long, value_name = "APP[,APP]", value_delimiter = ',', num_args = 1)]
        apps: Vec<String>,
    },
    /// Disable a skill for the selected app
    Disable {
        /// Skill directory or id
        spec: String,
        /// Target apps. Accepts repeated values or comma-separated backend ids.
        #[arg(long, value_name = "APP[,APP]", value_delimiter = ',', num_args = 1)]
        apps: Vec<String>,
    },
    /// Replace the app matrix for a skill
    SetApps {
        /// Skill directory or id
        spec: String,
        /// Complete enabled app list for this skill
        #[arg(
            long,
            value_name = "APP[,APP]",
            required = true,
            value_delimiter = ',',
            num_args = 1
        )]
        apps: Vec<String>,
    },
    /// Sync enabled skills to app skills dirs
    Sync,
    /// Scan unmanaged skills in app skills dirs
    ScanUnmanaged,
    /// Import unmanaged skills from app skills dirs into SSOT
    ImportFromApps {
        /// Enabled apps for every imported skill. Defaults to the apps where each skill was found.
        #[arg(long, value_name = "APP[,APP]", value_delimiter = ',', num_args = 1)]
        apps: Vec<String>,
        /// One or more skill directories to import
        directories: Vec<String>,
    },
    /// Show skill information
    Info {
        /// Skill directory or id
        spec: String,
    },
    /// Get or set the skills sync method (auto|symlink|copy)
    SyncMethod {
        /// Optional method to set (omit to show current)
        #[arg(value_enum)]
        method: Option<SyncMethod>,
    },
    /// Get or change the managed Skills storage location
    StorageLocation {
        /// Optional location to set (omit to show current)
        #[arg(value_enum)]
        location: Option<SkillStorageLocation>,
    },
    /// Manage skill repositories
    #[command(subcommand)]
    Repos(SkillReposCommand),
}

#[derive(Subcommand)]
pub enum SkillReposCommand {
    /// List all repositories
    List,
    /// Add a repository
    Add {
        /// Repository (GitHub URL or owner/name[@branch])
        url: String,
    },
    /// Remove a repository
    Remove {
        /// Repository (GitHub URL or owner/name)
        url: String,
    },
    /// Enable a repository without changing its branch
    Enable {
        /// Repository (GitHub URL or owner/name)
        url: String,
    },
    /// Disable a repository without changing its branch
    Disable {
        /// Repository (GitHub URL or owner/name)
        url: String,
    },
}

pub fn execute(cmd: SkillsCommand, app: Option<AppType>) -> Result<(), AppError> {
    let app_type = app.clone().unwrap_or(AppType::Claude);

    match cmd {
        SkillsCommand::List => list_installed(),
        SkillsCommand::Discover { query } => discover_skills(query.as_deref()),
        SkillsCommand::Market {
            query,
            limit,
            offset,
        } => search_market(&query, limit, offset),
        SkillsCommand::Install { spec } => install_skill(&app_type, &spec),
        SkillsCommand::CheckUpdates => check_skill_updates(),
        SkillsCommand::Update { spec, all } => update_skills(spec.as_deref(), all),
        SkillsCommand::Uninstall { spec } => uninstall_skill(&spec),
        SkillsCommand::Enable { spec, apps } => toggle_skill(&app_type, &spec, &apps, true),
        SkillsCommand::Disable { spec, apps } => toggle_skill(&app_type, &spec, &apps, false),
        SkillsCommand::SetApps { spec, apps } => set_skill_apps(&spec, &apps),
        SkillsCommand::Sync => sync_skills(app.as_ref()),
        SkillsCommand::ScanUnmanaged => scan_unmanaged(),
        SkillsCommand::ImportFromApps { apps, directories } => import_from_apps(apps, directories),
        SkillsCommand::Info { spec } => show_skill_info(&spec),
        SkillsCommand::SyncMethod { method } => sync_method(method),
        SkillsCommand::StorageLocation { location } => storage_location(location),
        SkillsCommand::Repos(repos_cmd) => execute_repos(repos_cmd),
    }
}

fn run_async<T>(fut: impl Future<Output = Result<T, AppError>>) -> Result<T, AppError> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| {
            AppError::Message(crate::t!(
                format!("Failed to create runtime: {e}"),
                format!("创建运行时失败：{e}")
            ))
        })?
        .block_on(fut)
}

fn search_market(query: &str, limit: usize, offset: usize) -> Result<(), AppError> {
    let query = query.trim();
    if query.is_empty() {
        return Err(AppError::Message(
            crate::t!("Search query cannot be empty", "搜索内容不能为空").to_string(),
        ));
    }

    let service = SkillService::new()?;
    let result = run_async(service.search_skills_sh(query, limit, offset))?;

    if result.skills.is_empty() {
        println!(
            "{}",
            info(crate::t!(
                "No skills found on skills.sh.",
                "skills.sh 上未找到技能。"
            ))
        );
        return Ok(());
    }

    let mut table = create_table();
    table.set_header(vec![
        crate::t!("Key", "标识"),
        crate::t!("Directory", "目录"),
        crate::t!("Name", "名称"),
        crate::t!("Installs", "安装量"),
        crate::t!("Repo", "仓库"),
    ]);
    for skill in result.skills {
        table.add_row(vec![
            skill.key,
            skill.directory,
            skill.name,
            skill.installs.to_string(),
            format!("{}/{}", skill.repo_owner, skill.repo_name),
        ]);
    }

    println!("{}", table);
    println!(
        "{}",
        info(&crate::t!(format!(
            "Showing skills.sh results {}-{} of {}. Install with: cc-switch-tui skills install <key>",
            offset + 1,
            offset + limit.min(result.total_count.saturating_sub(offset)),
            result.total_count
        ), format!(
            "正在显示 skills.sh 结果 {}–{}，共 {} 项。安装命令：cc-switch-tui skills install <key>",
            offset + 1,
            offset + limit.min(result.total_count.saturating_sub(offset)),
            result.total_count
        )))
    );
    Ok(())
}

fn list_installed() -> Result<(), AppError> {
    let skills = SkillService::list_installed()?;

    if skills.is_empty() {
        println!(
            "{}",
            info(crate::t!(
                "No installed skills found.",
                "未找到已安装的技能。"
            ))
        );
        return Ok(());
    }

    let mut table = create_table();
    table.set_header(vec![
        crate::t!("Directory", "目录"),
        crate::t!("Name", "名称"),
        "Claude",
        "Codex",
        "Gemini",
        "Grok",
        "OpenCode",
        "Hermes",
        "Pi",
    ]);
    for skill in skills {
        table.add_row(vec![
            skill.directory,
            skill.name,
            if skill.apps.claude { "✓" } else { " " }.to_string(),
            if skill.apps.codex { "✓" } else { " " }.to_string(),
            if skill.apps.gemini { "✓" } else { " " }.to_string(),
            if skill.apps.grokbuild { "✓" } else { " " }.to_string(),
            if skill.apps.opencode { "✓" } else { " " }.to_string(),
            if skill.apps.hermes { "✓" } else { " " }.to_string(),
            if skill.apps.pi { "✓" } else { " " }.to_string(),
        ]);
    }

    println!("{}", table);
    Ok(())
}

fn discover_skills(query: Option<&str>) -> Result<(), AppError> {
    let service = SkillService::new()?;
    let mut skills = run_async(service.list_skills())?;

    if let Some(query) = query.map(str::trim).filter(|q| !q.is_empty()) {
        let q = query.to_lowercase();
        skills.retain(|s| {
            s.name.to_lowercase().contains(&q) || s.directory.to_lowercase().contains(&q)
        });
    }

    if skills.is_empty() {
        println!("{}", info(crate::t!("No skills found.", "未找到技能。")));
        return Ok(());
    }

    let mut table = create_table();
    table.set_header(vec![
        "",
        crate::t!("Directory", "目录"),
        crate::t!("Name", "名称"),
    ]);
    for skill in skills {
        table.add_row(vec![
            if skill.installed { "✓" } else { " " }.to_string(),
            skill.directory,
            skill.name,
        ]);
    }
    println!("{}", table);
    Ok(())
}

fn install_skill(app_type: &AppType, spec: &str) -> Result<(), AppError> {
    ensure_supported_skills_app(app_type, "install")?;
    let service = SkillService::new()?;
    let installed = run_async(service.install(spec, app_type))?;
    println!(
        "{}",
        success(&crate::t!(
            format!(
                "✓ Installed skill '{}' (enabled for {})",
                installed.directory,
                app_type.as_str()
            ),
            format!(
                "✓ 已安装技能 '{}'（已为 {} 启用）",
                installed.directory,
                app_type.as_str()
            )
        ))
    );
    Ok(())
}

fn check_skill_updates() -> Result<(), AppError> {
    let service = SkillService::new()?;
    let result = run_async(service.check_updates())?;

    if result.updates.is_empty() {
        if result.failures.is_empty() {
            println!(
                "{}",
                info(crate::t!(
                    "All repository-backed skills are up to date.",
                    "所有来自仓库的技能均为最新。"
                ))
            );
        }
    } else {
        let mut table = create_table();
        table.set_header(vec![
            crate::t!("Directory", "目录"),
            crate::t!("Name", "名称"),
        ]);
        for update in &result.updates {
            table.add_row(vec![update.directory.clone(), update.name.clone()]);
        }
        println!("{table}");
    }

    if result.failures.is_empty() {
        Ok(())
    } else {
        Err(AppError::Message(crate::t!(
            format!("Update check incomplete:\n{}", result.failures.join("\n")),
            format!("更新检查未完成：\n{}", result.failures.join("\n"))
        )))
    }
}

fn update_skills(spec: Option<&str>, all: bool) -> Result<(), AppError> {
    let service = SkillService::new()?;
    let mut check_failures = Vec::new();
    let ids = if all {
        let check = run_async(service.check_updates())?;
        check_failures = check.failures;
        check
            .updates
            .into_iter()
            .map(|update| update.id)
            .collect::<Vec<_>>()
    } else {
        let spec = spec.ok_or_else(|| {
            AppError::InvalidInput(
                crate::t!("Provide a skill or use --all", "请指定技能或使用 --all").to_string(),
            )
        })?;
        let index = SkillService::load_index()?;
        let skill = index
            .skills
            .values()
            .find(|skill| {
                skill.directory.eq_ignore_ascii_case(spec) || skill.id.eq_ignore_ascii_case(spec)
            })
            .ok_or_else(|| {
                AppError::Message(crate::t!(
                    format!("Skill not found: {spec}"),
                    format!("未找到技能：{spec}")
                ))
            })?;
        vec![skill.id.clone()]
    };

    if ids.is_empty() {
        if check_failures.is_empty() {
            println!(
                "{}",
                info(crate::t!(
                    "All repository-backed skills are up to date.",
                    "所有来自仓库的技能均为最新。"
                ))
            );
            return Ok(());
        }
        return Err(AppError::Message(crate::t!(
            format!(
                "No updates were applied because the update check was incomplete:\n{}",
                check_failures.join("\n")
            ),
            format!(
                "更新检查未完成，未应用任何更新：\n{}",
                check_failures.join("\n")
            )
        )));
    }

    let batch = run_async(async { Ok(service.update_skills(&ids).await) })?;
    if !batch.updated.is_empty() {
        println!(
            "{}",
            success(&crate::t!(
                format!("✓ Updated {} skill(s)", batch.updated.len()),
                format!("✓ 已更新 {} 个技能", batch.updated.len())
            ))
        );
    }

    let mut failures = check_failures;
    failures.extend(
        batch
            .failures
            .into_iter()
            .map(|failure| format!("{}: {}", failure.id, failure.error)),
    );
    if failures.is_empty() {
        Ok(())
    } else {
        Err(AppError::Message(crate::t!(
            format!(
                "Some skill updates need attention:\n{}",
                failures.join("\n")
            ),
            format!("部分技能更新需要处理：\n{}", failures.join("\n"))
        )))
    }
}

fn uninstall_skill(spec: &str) -> Result<(), AppError> {
    SkillService::uninstall(spec)?;
    println!(
        "{}",
        success(&crate::t!(
            format!("✓ Uninstalled skill '{spec}'"),
            format!("✓ 已卸载技能 '{spec}'")
        ))
    );
    Ok(())
}

fn toggle_skill(
    app_type: &AppType,
    spec: &str,
    raw_apps: &[String],
    enabled: bool,
) -> Result<(), AppError> {
    let apps = app_targets_or_default(raw_apps, app_type.clone(), crate::t!("Skills", "技能"))?;
    for app in &apps {
        SkillService::toggle_app(spec, app, enabled)?;
    }
    println!(
        "{}",
        success(&crate::t!(
            format!(
                "✓ {} '{}' for {}",
                if enabled {
                    crate::t!("Enabled", "启用")
                } else {
                    crate::t!("Disabled", "禁用")
                },
                spec,
                app_target_names(&apps)
            ),
            format!(
                "✓ 已{} '{}'，应用：{}",
                if enabled {
                    crate::t!("Enabled", "启用")
                } else {
                    crate::t!("Disabled", "禁用")
                },
                spec,
                app_target_names(&apps)
            )
        ))
    );
    Ok(())
}

fn sync_skills(app: Option<&AppType>) -> Result<(), AppError> {
    if let Some(app) = app {
        ensure_supported_skills_app(app, "sync")?;
    }
    SkillService::sync_all_enabled(app)?;
    println!(
        "{}",
        success(crate::t!("✓ Skills synced successfully", "✓ 技能同步成功"))
    );
    Ok(())
}

fn set_skill_apps(spec: &str, raw_apps: &[String]) -> Result<(), AppError> {
    let targets = parse_app_targets(raw_apps, crate::t!("Skills", "技能"))?;
    let apps = skill_apps_from_targets(&targets);
    SkillService::set_apps(spec, apps)?;
    println!(
        "{}",
        success(&crate::t!(
            format!(
                "✓ Set skill '{}' apps to {}",
                spec,
                app_target_names(&targets)
            ),
            format!(
                "✓ 已将技能 '{}' 的应用设置为 {}",
                spec,
                app_target_names(&targets)
            )
        ))
    );
    Ok(())
}

fn scan_unmanaged() -> Result<(), AppError> {
    let skills = SkillService::scan_unmanaged()?;
    if skills.is_empty() {
        println!(
            "{}",
            info(crate::t!(
                "No unmanaged skills found.",
                "未找到未托管的技能。"
            ))
        );
        return Ok(());
    }

    let mut table = create_table();
    table.set_header(vec![
        crate::t!("Directory", "目录"),
        crate::t!("Found In", "发现位置"),
        crate::t!("Name", "名称"),
    ]);
    for s in skills {
        table.add_row(vec![s.directory, s.found_in.join(", "), s.name]);
    }
    println!("{}", table);
    Ok(())
}

fn import_from_apps(raw_apps: Vec<String>, directories: Vec<String>) -> Result<(), AppError> {
    if directories.is_empty() {
        return Err(AppError::InvalidInput(
            crate::t!(
                "Please provide at least one directory",
                "请至少提供一个目录"
            )
            .to_string(),
        ));
    }

    let imported = if raw_apps.is_empty() {
        SkillService::import_from_app_dirs(directories)?
    } else {
        let targets = parse_app_targets(&raw_apps, crate::t!("Skills", "技能"))?;
        let apps = skill_apps_from_targets(&targets);
        let imports = directories
            .into_iter()
            .map(|directory| ImportSkillSelection {
                directory,
                apps: apps.clone(),
            })
            .collect();
        SkillService::import_from_apps(imports)?
    };
    println!(
        "{}",
        success(&crate::t!(
            format!("✓ Imported {} skill(s) into SSOT", imported.len()),
            format!("✓ 已将 {} 个技能导入统一技能源", imported.len())
        ))
    );
    Ok(())
}

fn skill_apps_from_targets(targets: &[AppType]) -> SkillApps {
    let mut apps = SkillApps::default();
    for app in targets {
        apps.set_enabled_for(app, true);
    }
    apps
}

fn ensure_supported_skills_app(app: &AppType, action: &str) -> Result<(), AppError> {
    if matches!(app, AppType::OpenClaw) {
        return Err(AppError::InvalidInput(crate::t!(
            format!(
                "Skills {action} does not support openclaw yet. Supported apps: {}",
                supported_app_target_labels()
            ),
            format!(
                "技能 {action} 尚不支持 openclaw。支持的应用：{}",
                supported_app_target_labels()
            )
        )));
    }
    Ok(())
}

fn show_skill_info(spec: &str) -> Result<(), AppError> {
    let index = SkillService::load_index()?;

    let record = index
        .skills
        .values()
        .find(|s| s.directory.eq_ignore_ascii_case(spec) || s.id.eq_ignore_ascii_case(spec))
        .ok_or_else(|| {
            AppError::Message(crate::t!(
                format!("Skill not found: {spec}"),
                format!("未找到技能：{spec}")
            ))
        })?;

    println!("{}", highlight(crate::t!("Skill", "技能")));
    println!(
        "{}",
        crate::t!(
            format!("Directory: {}", record.directory),
            format!("目录：{}", record.directory)
        )
    );
    println!(
        "{}",
        crate::t!(
            format!("Name:      {}", record.name),
            format!("名称：    {}", record.name)
        )
    );
    if let Some(desc) = record
        .description
        .as_deref()
        .filter(|s| !s.trim().is_empty())
    {
        println!(
            "{}",
            crate::t!(
                format!("Desc:      {}", desc),
                format!("说明：    {}", desc)
            )
        );
    }
    println!(
        "{}",
        crate::t!(
            format!(
                "Enabled:   claude={} codex={} gemini={} opencode={} hermes={} pi={}",
                enabled_label(record.apps.claude),
                enabled_label(record.apps.codex),
                enabled_label(record.apps.gemini),
                enabled_label(record.apps.opencode),
                enabled_label(record.apps.hermes),
                record.apps.pi
            ),
            format!(
                "启用状态：claude={} codex={} gemini={} opencode={} hermes={} pi={}",
                enabled_label(record.apps.claude),
                enabled_label(record.apps.codex),
                enabled_label(record.apps.gemini),
                enabled_label(record.apps.opencode),
                enabled_label(record.apps.hermes),
                record.apps.pi
            )
        )
    );

    Ok(())
}

fn execute_repos(cmd: SkillReposCommand) -> Result<(), AppError> {
    match cmd {
        SkillReposCommand::List => list_repos(),
        SkillReposCommand::Add { url } => add_repo(&url),
        SkillReposCommand::Remove { url } => remove_repo(&url),
        SkillReposCommand::Enable { url } => set_repo_enabled(&url, true),
        SkillReposCommand::Disable { url } => set_repo_enabled(&url, false),
    }
}

fn list_repos() -> Result<(), AppError> {
    let repos = SkillService::list_repos()?;

    if repos.is_empty() {
        println!(
            "{}",
            info(crate::t!(
                "No skill repos configured.",
                "尚未配置技能仓库。"
            ))
        );
        return Ok(());
    }

    let mut table = create_table();
    table.set_header(vec![
        crate::t!("Enabled", "启用"),
        crate::t!("Repo", "仓库"),
        crate::t!("Branch", "分支"),
    ]);
    for repo in repos {
        table.add_row(vec![
            if repo.enabled { "✓" } else { " " }.to_string(),
            format!("{}/{}", repo.owner, repo.name),
            repo.branch,
        ]);
    }
    println!("{}", table);
    Ok(())
}

fn add_repo(_url: &str) -> Result<(), AppError> {
    let repo = parse_repo_spec(_url)?;
    SkillService::upsert_repo(repo)?;
    println!(
        "{}",
        success(crate::t!("✓ Repository added.", "✓ 已添加仓库。"))
    );
    Ok(())
}

fn remove_repo(_url: &str) -> Result<(), AppError> {
    let repo = parse_repo_spec(_url)?;
    SkillService::remove_repo(&repo.owner, &repo.name)?;
    println!(
        "{}",
        success(crate::t!("✓ Repository removed.", "✓ 已移除仓库。"))
    );
    Ok(())
}

fn set_repo_enabled(url: &str, enabled: bool) -> Result<(), AppError> {
    let repo = parse_repo_spec(url)?;
    if !SkillService::set_repo_enabled(&repo.owner, &repo.name, enabled)? {
        return Err(AppError::Message(crate::t!(
            format!("Repository not found: {}/{}", repo.owner, repo.name),
            format!("未找到仓库：{}/{}", repo.owner, repo.name)
        )));
    }
    println!(
        "{}",
        success(&crate::t!(
            format!(
                "✓ Repository {}.",
                if enabled {
                    crate::t!("enabled", "启用")
                } else {
                    crate::t!("disabled", "禁用")
                }
            ),
            format!(
                "✓ 仓库已{}。",
                if enabled {
                    crate::t!("enabled", "启用")
                } else {
                    crate::t!("disabled", "禁用")
                }
            )
        ))
    );
    Ok(())
}

fn sync_method(method: Option<SyncMethod>) -> Result<(), AppError> {
    match method {
        Some(method) => {
            SkillService::set_sync_method(method)?;
            println!(
                "{}",
                success(&crate::t!(
                    format!("✓ Skill sync method set to {}", sync_method_label(method)),
                    format!("✓ 技能同步方式已设置为 {}", sync_method_label(method))
                ))
            );
        }
        None => {
            let method = SkillService::get_sync_method()?;
            println!(
                "{}",
                highlight(crate::t!("Skill Sync Method", "技能同步方式"))
            );
            println!("{}", sync_method_label(method));
        }
    }
    Ok(())
}

fn enabled_label(enabled: bool) -> &'static str {
    if enabled {
        crate::t!("true", "是")
    } else {
        crate::t!("false", "否")
    }
}

fn sync_method_label(method: crate::services::skill::SyncMethod) -> &'static str {
    match method {
        crate::services::skill::SyncMethod::Auto => crate::t!("Auto", "自动"),
        crate::services::skill::SyncMethod::Symlink => crate::t!("Symlink", "符号链接"),
        crate::services::skill::SyncMethod::Copy => crate::t!("Copy", "复制"),
    }
}

fn storage_location(location: Option<SkillStorageLocation>) -> Result<(), AppError> {
    let Some(target) = location else {
        println!(
            "{}",
            match crate::settings::get_skill_storage_location() {
                SkillStorageLocation::CcSwitch => "cc-switch-tui",
                SkillStorageLocation::Unified => "unified",
            }
        );
        return Ok(());
    };

    let result = SkillService::migrate_storage(target)?;
    let location = texts::tui_skills_storage_location_name(target);
    let summary = if result.errors.is_empty() {
        texts::tui_toast_skills_storage_location_set(
            location,
            result.migrated_count,
            result.skipped_count,
        )
    } else {
        texts::tui_toast_skills_storage_location_partial(
            location,
            result.migrated_count,
            result.skipped_count,
            result.errors.len(),
        )
    };

    if result.errors.is_empty() {
        println!("{}", success(&summary));
        Ok(())
    } else {
        Err(AppError::Message(format!(
            "{summary}\n{}",
            result.errors.join("\n")
        )))
    }
}

fn parse_repo_spec(raw: &str) -> Result<SkillRepo, AppError> {
    let raw = raw.trim().trim_end_matches('/');
    if raw.is_empty() {
        return Err(AppError::InvalidInput(
            crate::t!("Repository cannot be empty", "仓库不能为空").to_string(),
        ));
    }

    // Allow: https://github.com/owner/name or owner/name[@branch]
    let without_prefix = raw
        .strip_prefix("https://github.com/")
        .or_else(|| raw.strip_prefix("http://github.com/"))
        .unwrap_or(raw);

    let without_git = without_prefix.trim_end_matches(".git");

    let (path, branch) = if let Some((left, right)) = without_git.rsplit_once('@') {
        (left, Some(right))
    } else {
        (without_git, None)
    };

    let Some((owner, name)) = path.split_once('/') else {
        return Err(AppError::InvalidInput(
            crate::t!(
                "Invalid repo format. Use owner/name or https://github.com/owner/name",
                "仓库格式无效。请使用 owner/name 或 https://github.com/owner/name"
            )
            .to_string(),
        ));
    };

    Ok(SkillRepo {
        owner: owner.to_string(),
        name: name.to_string(),
        branch: branch.unwrap_or("main").to_string(),
        enabled: true,
    })
}

#[cfg(test)]
mod tests {
    use super::parse_repo_spec;
    #[test]
    fn cli_language_skill_repository_validation_preserves_identifiers() {
        use crate::i18n::{use_test_language, Language};
        for (language, empty, invalid) in [
            (
                Language::English,
                "Repository cannot be empty",
                "Invalid repo format",
            ),
            (Language::Chinese, "仓库不能为空", "仓库格式无效"),
        ] {
            let _language = use_test_language(language);
            assert!(parse_repo_spec("").unwrap_err().to_string().contains(empty));
            let error = parse_repo_spec("owner-only").unwrap_err().to_string();
            assert!(error.contains(invalid), "{error}");
            assert!(error.contains("owner/name"));
        }
    }

    #[test]
    fn parse_repo_spec_supports_plain_owner_repo() {
        let repo = parse_repo_spec("foo/bar").expect("plain owner/repo should parse");

        assert_eq!(repo.owner, "foo");
        assert_eq!(repo.name, "bar");
        assert_eq!(repo.branch, "main");
        assert!(repo.enabled);
    }

    #[test]
    fn parse_repo_spec_supports_branch_suffix() {
        let repo = parse_repo_spec("foo/bar@dev").expect("branch suffix should parse");

        assert_eq!(repo.owner, "foo");
        assert_eq!(repo.name, "bar");
        assert_eq!(repo.branch, "dev");
        assert!(repo.enabled);
    }
}
