use clap::{ArgAction, Subcommand, ValueEnum};

use crate::app_config::AppType;
use crate::cli::ui::{create_table, highlight, info, success};
use crate::error::AppError;
use crate::services::pi_prompt_files::{
    PiPromptFileKind, PiPromptFileService, PiPromptTemplateService,
};
use crate::services::PromptService;
use crate::store::AppState;

#[derive(Subcommand)]
pub enum PromptsCommand {
    /// List all prompt presets
    List,
    /// Show current active prompt
    Current,
    /// Show the current live prompt file content
    Live,
    /// Import the current live prompt file as an inactive preset
    Import,
    /// Activate a prompt preset
    Activate {
        /// Prompt preset ID
        id: String,
    },
    /// Deactivate the current active prompt
    Deactivate,
    /// Create a new prompt preset
    Create {
        /// Prompt preset ID
        #[arg(long)]
        id: Option<String>,
        /// Prompt preset name
        #[arg(long = "name", value_name = "NAME")]
        named: Option<String>,
        /// Prompt preset name (legacy positional form)
        name: Option<String>,
        /// Prompt preset description
        #[arg(long)]
        description: Option<String>,
    },
    /// Edit a prompt preset
    Edit {
        /// Prompt preset ID
        id: String,
    },
    /// Rename a prompt preset
    Rename {
        /// Existing prompt preset ID
        id: String,
        /// New prompt preset ID
        #[arg(long = "id")]
        new_id: Option<String>,
        /// New prompt name
        #[arg(long = "name", value_name = "NAME")]
        named: Option<String>,
        /// New prompt description
        #[arg(long, action = ArgAction::Set)]
        description: Option<String>,
        /// New prompt name (legacy positional form)
        name: Option<String>,
    },
    /// Delete a prompt preset
    Delete {
        /// Prompt preset ID
        id: String,
    },
    /// Show prompt content
    Show {
        /// Prompt preset ID
        id: String,
    },
    /// Manage Pi's native SYSTEM.md or APPEND_SYSTEM.md
    System {
        #[command(subcommand)]
        command: PiSystemPromptCommand,
    },
    /// Manage Pi's native slash-command prompt templates
    Templates {
        #[command(subcommand)]
        command: PiPromptTemplatesCommand,
    },
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum PiSystemPromptKind {
    /// APPEND_SYSTEM.md (recommended)
    #[value(help = crate::t!("APPEND_SYSTEM.md (recommended)", "APPEND_SYSTEM.md（推荐）"))]
    Append,
    /// SYSTEM.md (replaces Pi's built-in system prompt)
    #[value(help = crate::t!("SYSTEM.md (replaces Pi's built-in system prompt)", "SYSTEM.md（替换 Pi 内置系统提示词）"))]
    Override,
}

impl From<PiSystemPromptKind> for PiPromptFileKind {
    fn from(value: PiSystemPromptKind) -> Self {
        match value {
            PiSystemPromptKind::Append => Self::SystemAppend,
            PiSystemPromptKind::Override => Self::SystemOverride,
        }
    }
}

#[derive(Subcommand)]
pub enum PiSystemPromptCommand {
    /// Show a native Pi system prompt file
    Show { kind: PiSystemPromptKind },
    /// Edit a native Pi system prompt file
    Edit { kind: PiSystemPromptKind },
    /// Delete a native Pi system prompt file
    Delete { kind: PiSystemPromptKind },
}

#[derive(Subcommand)]
pub enum PiPromptTemplatesCommand {
    /// List Pi prompt templates
    List,
    /// Show a Pi prompt template
    Show { slug: String },
    /// Create a Pi prompt template
    Create { slug: String },
    /// Edit or rename a Pi prompt template
    Edit {
        slug: String,
        #[arg(long)]
        new_slug: Option<String>,
    },
    /// Delete a Pi prompt template
    Delete { slug: String },
}

pub fn execute(cmd: PromptsCommand, app: Option<AppType>) -> Result<(), AppError> {
    let app_type = app.unwrap_or(AppType::Claude);

    match cmd {
        PromptsCommand::List => list_prompts(app_type),
        PromptsCommand::Current => show_current(app_type),
        PromptsCommand::Live => show_live_prompt(app_type),
        PromptsCommand::Import => import_prompt(app_type),
        PromptsCommand::Activate { id } => activate_prompt(app_type, &id),
        PromptsCommand::Deactivate => deactivate_prompt(app_type),
        PromptsCommand::Create {
            id,
            named,
            name,
            description,
        } => create_prompt(app_type, id, named.or(name), description),
        PromptsCommand::Edit { id } => edit_prompt(app_type, &id),
        PromptsCommand::Rename {
            id,
            new_id,
            named,
            description,
            name,
        } => rename_prompt(app_type, &id, new_id, named.or(name), description),
        PromptsCommand::Delete { id } => delete_prompt(app_type, &id),
        PromptsCommand::Show { id } => show_prompt(app_type, &id),
        PromptsCommand::System { command } => manage_pi_system_prompt(app_type, command),
        PromptsCommand::Templates { command } => manage_pi_prompt_templates(app_type, command),
    }
}

fn require_pi(app_type: &AppType, resource: &str) -> Result<(), AppError> {
    if matches!(app_type, AppType::Pi) {
        Ok(())
    } else {
        Err(AppError::InvalidInput(crate::t!(
            format!("{resource} is only available with --app pi"),
            format!("{resource} 仅可用于 --app pi")
        )))
    }
}

fn manage_pi_system_prompt(
    app_type: AppType,
    command: PiSystemPromptCommand,
) -> Result<(), AppError> {
    require_pi(
        &app_type,
        crate::t!("Pi native system prompts", "Pi 原生系统提示词"),
    )?;
    let (kind, action) = match command {
        PiSystemPromptCommand::Show { kind } => (kind, "show"),
        PiSystemPromptCommand::Edit { kind } => (kind, "edit"),
        PiSystemPromptCommand::Delete { kind } => (kind, "delete"),
    };
    let filename = match kind {
        PiSystemPromptKind::Append => "APPEND_SYSTEM.md",
        PiSystemPromptKind::Override => "SYSTEM.md",
    };
    let native_kind = kind.into();

    match action {
        "show" => {
            let snapshot = PiPromptFileService::read(native_kind)?;
            if snapshot.exists {
                println!("{}", highlight(filename));
                println!("{}", snapshot.content);
            } else {
                println!(
                    "{}",
                    info(&crate::t!(
                        format!("{filename} does not exist."),
                        format!("{filename} 不存在。")
                    ))
                );
            }
        }
        "edit" => {
            let snapshot = PiPromptFileService::read(native_kind)?;
            if matches!(kind, PiSystemPromptKind::Override) && !snapshot.exists {
                println!(
                    "{}",
                    info(crate::t!("SYSTEM.md replaces Pi's built-in system prompt; APPEND_SYSTEM.md is recommended for normal additions.", "SYSTEM.md 会替换 Pi 的内置系统提示词；通常建议使用 APPEND_SYSTEM.md 追加内容。"))
                );
                let confirmed =
                    inquire::Confirm::new(crate::t!("Create SYSTEM.md?", "创建 SYSTEM.md 吗？"))
                        .with_default(false)
                        .prompt()
                        .map_err(|error| {
                            AppError::Message(crate::t!(
                                format!("Prompt failed: {error}"),
                                format!("交互提示失败：{error}")
                            ))
                        })?;
                if !confirmed {
                    println!("{}", info(crate::t!("Cancelled.", "已取消。")));
                    return Ok(());
                }
            }
            let initial = if snapshot.exists {
                snapshot.content.as_str()
            } else {
                crate::t!(
                    "# Write the Pi system prompt here\n",
                    "# 在此编写 Pi 系统提示词\n"
                )
            };
            let edited = crate::cli::editor::open_external_editor(initial)?;
            if snapshot.exists && edited == snapshot.content {
                println!(
                    "{}",
                    info(crate::t!("No changes detected.", "未检测到更改。"))
                );
                return Ok(());
            }
            PiPromptFileService::replace(native_kind, &snapshot.revision, &edited)?;
            println!(
                "{}",
                success(&crate::t!(
                    format!("✓ Saved {filename}"),
                    format!("✓ 已保存 {filename}")
                ))
            );
        }
        "delete" => {
            let snapshot = PiPromptFileService::read(native_kind)?;
            if !snapshot.exists {
                println!(
                    "{}",
                    info(&crate::t!(
                        format!("{filename} does not exist."),
                        format!("{filename} 不存在。")
                    ))
                );
                return Ok(());
            }
            let confirmed = inquire::Confirm::new(&crate::t!(
                format!("Delete {filename}?"),
                format!("删除 {filename} 吗？")
            ))
            .with_default(false)
            .prompt()
            .map_err(|error| {
                AppError::Message(crate::t!(
                    format!("Prompt failed: {error}"),
                    format!("交互提示失败：{error}")
                ))
            })?;
            if !confirmed {
                println!("{}", info(crate::t!("Cancelled.", "已取消。")));
                return Ok(());
            }
            PiPromptFileService::delete(native_kind, &snapshot.revision)?;
            println!(
                "{}",
                success(&crate::t!(
                    format!("✓ Deleted {filename}"),
                    format!("✓ 已删除 {filename}")
                ))
            );
        }
        _ => unreachable!(),
    }
    Ok(())
}

fn manage_pi_prompt_templates(
    app_type: AppType,
    command: PiPromptTemplatesCommand,
) -> Result<(), AppError> {
    require_pi(&app_type, crate::t!("Pi prompt templates", "Pi 提示词模板"))?;
    let templates = PiPromptTemplateService::list()?;
    match command {
        PiPromptTemplatesCommand::List => {
            if templates.is_empty() {
                println!(
                    "{}",
                    info(crate::t!(
                        "No Pi prompt templates found.",
                        "未找到 Pi 提示词模板。"
                    ))
                );
            } else {
                let mut table = create_table();
                table.set_header(vec![
                    crate::t!("Slug", "标识"),
                    crate::t!("Lines", "行数"),
                    crate::t!("Size", "大小"),
                ]);
                for template in templates {
                    table.add_row(vec![
                        template.slug,
                        template.content.lines().count().to_string(),
                        crate::t!(
                            format!("{} bytes", template.content.len()),
                            format!("{} 字节", template.content.len())
                        ),
                    ]);
                }
                println!("{table}");
            }
        }
        PiPromptTemplatesCommand::Show { slug } => {
            let template = templates
                .into_iter()
                .find(|template| template.slug == slug)
                .ok_or_else(|| {
                    AppError::InvalidInput(crate::t!(
                        format!("Pi prompt template '{slug}' not found"),
                        format!("未找到 Pi 提示词模板 '{slug}'")
                    ))
                })?;
            println!("{}", highlight(&template.slug));
            println!("{}", template.content);
        }
        PiPromptTemplatesCommand::Create { slug } => {
            if templates.iter().any(|template| template.slug == slug) {
                return Err(AppError::InvalidInput(crate::t!(
                    format!("Pi prompt template '{slug}' already exists"),
                    format!("Pi 提示词模板 '{slug}' 已存在")
                )));
            }
            let edited = crate::cli::editor::open_external_editor(crate::t!(
                "# Write the Pi prompt template here\n",
                "# 在此编写 Pi 提示词模板\n"
            ))?;
            PiPromptTemplateService::upsert(&slug, None, "missing", &edited)?;
            println!(
                "{}",
                success(&crate::t!(
                    format!("✓ Created Pi prompt template '{slug}'"),
                    format!("✓ 已创建 Pi 提示词模板 '{slug}'")
                ))
            );
        }
        PiPromptTemplatesCommand::Edit { slug, new_slug } => {
            let template = templates
                .into_iter()
                .find(|template| template.slug == slug)
                .ok_or_else(|| {
                    AppError::InvalidInput(crate::t!(
                        format!("Pi prompt template '{slug}' not found"),
                        format!("未找到 Pi 提示词模板 '{slug}'")
                    ))
                })?;
            let target_slug = new_slug.as_deref().unwrap_or(&slug);
            let edited = crate::cli::editor::open_external_editor(&template.content)?;
            if target_slug == slug && edited == template.content {
                println!(
                    "{}",
                    info(crate::t!("No changes detected.", "未检测到更改。"))
                );
                return Ok(());
            }
            PiPromptTemplateService::upsert(target_slug, Some(&slug), &template.revision, &edited)?;
            println!(
                "{}",
                success(&crate::t!(
                    format!("✓ Saved Pi prompt template '{target_slug}'"),
                    format!("✓ 已保存 Pi 提示词模板 '{target_slug}'")
                ))
            );
        }
        PiPromptTemplatesCommand::Delete { slug } => {
            let template = templates
                .into_iter()
                .find(|template| template.slug == slug)
                .ok_or_else(|| {
                    AppError::InvalidInput(crate::t!(
                        format!("Pi prompt template '{slug}' not found"),
                        format!("未找到 Pi 提示词模板 '{slug}'")
                    ))
                })?;
            let confirmed = inquire::Confirm::new(&crate::t!(
                format!("Delete Pi prompt template '{slug}'?"),
                format!("删除 Pi 提示词模板 '{slug}' 吗？")
            ))
            .with_default(false)
            .prompt()
            .map_err(|error| {
                AppError::Message(crate::t!(
                    format!("Prompt failed: {error}"),
                    format!("交互提示失败：{error}")
                ))
            })?;
            if !confirmed {
                println!("{}", info(crate::t!("Cancelled.", "已取消。")));
                return Ok(());
            }
            PiPromptTemplateService::delete(&slug, &template.revision)?;
            println!(
                "{}",
                success(&crate::t!(
                    format!("✓ Deleted Pi prompt template '{slug}'"),
                    format!("✓ 已删除 Pi 提示词模板 '{slug}'")
                ))
            );
        }
    }
    Ok(())
}

fn get_state() -> Result<AppState, AppError> {
    AppState::try_new()
}

fn list_prompts(app_type: AppType) -> Result<(), AppError> {
    let state = get_state()?;
    let prompts = PromptService::get_prompts(&state, app_type.clone())?;

    if prompts.is_empty() {
        println!(
            "{}",
            info(crate::t!("No prompt presets found.", "未找到提示词预设。"))
        );
        println!(
            "{}",
            crate::t!(
                format!("Use 'cc-switch-tui prompts create' to create a new prompt preset."),
                format!("请使用 'cc-switch-tui prompts create' 创建提示词预设。")
            )
        );
        return Ok(());
    }

    // 创建表格
    let mut table = create_table();
    table.set_header(vec![
        "",
        "ID",
        crate::t!("Name", "名称"),
        crate::t!("Description", "说明"),
        crate::t!("Updated", "更新时间"),
    ]);

    // 按更新时间排序
    let mut prompt_list: Vec<_> = prompts.into_iter().collect();
    prompt_list.sort_by(|(_, a), (_, b)| b.updated_at.unwrap_or(0).cmp(&a.updated_at.unwrap_or(0)));

    for (id, prompt) in prompt_list {
        let enabled_marker = if prompt.enabled { "✓" } else { " " };
        let updated = prompt
            .updated_at
            .map(|ts| {
                use chrono::{DateTime, Utc};
                DateTime::<Utc>::from_timestamp(ts, 0)
                    .map(|dt| dt.format("%Y-%m-%d %H:%M").to_string())
                    .unwrap_or_else(|| crate::t!("Unknown", "未知").to_string())
            })
            .unwrap_or_else(|| crate::t!("Unknown", "未知").to_string());

        let description = prompt
            .description
            .as_deref()
            .unwrap_or("")
            .chars()
            .take(40)
            .collect::<String>();
        let description = if prompt.description.as_ref().map(|d| d.len()).unwrap_or(0) > 40 {
            format!("{}...", description)
        } else {
            description
        };

        let row = vec![
            enabled_marker.to_string(),
            id.clone(),
            prompt.name.clone(),
            description,
            updated,
        ];

        table.add_row(row);
    }

    println!("{}", table);
    println!(
        "{}",
        crate::t!(
            format!("\n{} Application: {}", info("ℹ"), app_type.as_str()),
            format!("\n{} 应用：{}", info("ℹ"), app_type.as_str())
        )
    );
    println!(
        "{}",
        crate::t!(
            format!("{} ✓ = Currently active", info("→")),
            format!("{} ✓ = 当前已激活", info("→"))
        )
    );

    Ok(())
}

fn show_current(app_type: AppType) -> Result<(), AppError> {
    let state = get_state()?;
    let prompts = PromptService::get_prompts(&state, app_type.clone())?;

    // 找到当前激活的 prompt
    let active = prompts
        .iter()
        .find(|(_, p)| p.enabled)
        .map(|(id, p)| (id.clone(), p.clone()));

    match active {
        Some((id, prompt)) => {
            let updated = prompt
                .updated_at
                .and_then(|ts| {
                    use chrono::{DateTime, Utc};
                    DateTime::<Utc>::from_timestamp(ts, 0)
                        .map(|dt| dt.format("%Y-%m-%d %H:%M:%S").to_string())
                })
                .unwrap_or_else(|| crate::t!("Unknown", "未知").to_string());

            println!(
                "{}",
                highlight(crate::t!("Current Active Prompt", "当前激活的提示词"))
            );
            println!("{}", "=".repeat(50));
            println!("ID:          {}", id);
            println!(
                "{}",
                crate::t!(
                    format!("Name:        {}", prompt.name),
                    format!("名称：       {}", prompt.name)
                )
            );
            if let Some(desc) = &prompt.description {
                println!(
                    "{}",
                    crate::t!(
                        format!("Description: {}", desc),
                        format!("说明：       {}", desc)
                    )
                );
            }
            println!(
                "{}",
                crate::t!(
                    format!("Updated:     {}", updated),
                    format!("更新时间：   {}", updated)
                )
            );
            println!(
                "{}",
                crate::t!(
                    format!("App:         {}", app_type.as_str()),
                    format!("应用：       {}", app_type.as_str())
                )
            );
            println!();
            println!("{}", highlight(crate::t!("Content Preview:", "内容预览：")));
            println!("{}", "-".repeat(50));

            // 显示内容预览（前 10 行）
            let lines: Vec<&str> = prompt.content.lines().collect();
            let preview_lines = lines.iter().take(10);
            for line in preview_lines {
                println!("{}", line);
            }

            if lines.len() > 10 {
                println!("...");
                println!(
                    "{}",
                    info(&crate::t!(
                        format!("({} more lines)", lines.len() - 10),
                        format!("（还有 {} 行）", lines.len() - 10)
                    ))
                );
            }
        }
        None => {
            println!(
                "{}",
                info(crate::t!(
                    "No active prompt preset.",
                    "没有已激活的提示词预设。"
                ))
            );
            println!(
                "{}",
                crate::t!(
                    format!("Use 'cc-switch-tui prompts activate <id>' to activate a prompt."),
                    format!("请使用 'cc-switch-tui prompts activate <id>' 激活提示词。")
                )
            );
        }
    }

    Ok(())
}

fn show_live_prompt(app_type: AppType) -> Result<(), AppError> {
    let content = PromptService::get_current_file_content(app_type.clone())?;

    match content {
        Some(content) => {
            println!(
                "{}",
                highlight(&crate::t!(
                    format!("Live Prompt File: {}", app_type.as_str()),
                    format!("应用提示词文件：{}", app_type.as_str())
                ))
            );
            println!("{}", "=".repeat(50));
            if content.is_empty() {
                println!(
                    "{}",
                    info(crate::t!(
                        "The live prompt file is empty.",
                        "应用提示词文件为空。"
                    ))
                );
            } else {
                println!("{}", content);
            }
        }
        None => {
            println!(
                "{}",
                info(&crate::t!(
                    format!("No live prompt file found for {}.", app_type.as_str()),
                    format!("未找到 {} 的应用提示词文件。", app_type.as_str())
                ))
            );
        }
    }

    Ok(())
}

fn import_prompt(app_type: AppType) -> Result<(), AppError> {
    let state = get_state()?;
    let id = PromptService::import_from_file(&state, app_type.clone())?;
    let prompts = PromptService::get_prompts(&state, app_type.clone())?;
    let name = prompts
        .get(&id)
        .map(|prompt| prompt.name.as_str())
        .unwrap_or(id.as_str());

    println!(
        "{}",
        success(&crate::t!(
            format!("✓ Imported live prompt file as preset '{}'", id),
            format!("✓ 已将应用提示词文件导入为预设 '{}'", id)
        ))
    );
    println!(
        "{}",
        info(&crate::t!(
            format!("  Name: {}", name),
            format!("  名称：{}", name)
        ))
    );
    println!(
        "{}",
        info(&crate::t!(
            format!("  Application: {}", app_type.as_str()),
            format!("  应用：{}", app_type.as_str())
        ))
    );
    println!(
        "{}",
        info(&crate::t!(
            format!(
                "Tip: Use 'cc-switch-tui prompts activate {}' to activate it.",
                id
            ),
            format!(
                "提示：使用 'cc-switch-tui prompts activate {}' 激活它。",
                id
            )
        ))
    );

    Ok(())
}

fn activate_prompt(app_type: AppType, id: &str) -> Result<(), AppError> {
    let state = get_state()?;
    let app_str = app_type.as_str().to_string();

    // 检查 prompt 是否存在
    let prompts = PromptService::get_prompts(&state, app_type.clone())?;
    if !prompts.contains_key(id) {
        return Err(AppError::Message(crate::t!(
            format!("Prompt preset '{}' not found", id),
            format!("未找到提示词预设 '{}'", id)
        )));
    }

    // 执行激活
    PromptService::enable_prompt(&state, app_type, id)?;

    println!(
        "{}",
        success(&crate::t!(
            format!("✓ Activated prompt preset '{}'", id),
            format!("✓ 已激活提示词预设 '{}'", id)
        ))
    );
    println!(
        "{}",
        info(&crate::t!(
            format!("  Application: {}", app_str),
            format!("  应用：{}", app_str)
        ))
    );
    println!();
    println!(
        "{}",
        info(crate::t!(
            "Note: The prompt has been synced to the live configuration file.",
            "说明：提示词已同步到应用配置文件。"
        ))
    );

    Ok(())
}

fn delete_prompt(app_type: AppType, id: &str) -> Result<(), AppError> {
    let state = get_state()?;

    // 检查 prompt 是否存在
    let prompts = PromptService::get_prompts(&state, app_type.clone())?;
    let prompt = prompts.get(id).ok_or_else(|| {
        AppError::Message(crate::t!(
            format!("Prompt preset '{}' not found", id),
            format!("未找到提示词预设 '{}'", id)
        ))
    })?;

    // 检查是否是当前激活的 prompt
    if prompt.enabled {
        return Err(AppError::Message(
            crate::t!(
                "Cannot delete the currently active prompt. Please activate another prompt first.",
                "无法删除当前激活的提示词，请先激活其他提示词。"
            )
            .to_string(),
        ));
    }

    // 显示将要删除的 prompt 信息
    println!(
        "{}",
        highlight(crate::t!("Prompt to be deleted:", "将删除以下提示词："))
    );
    println!("ID:   {}", id);
    println!(
        "{}",
        crate::t!(
            format!("Name: {}", prompt.name),
            format!("名称：{}", prompt.name)
        )
    );
    if let Some(desc) = &prompt.description {
        println!(
            "{}",
            crate::t!(format!("Desc: {}", desc), format!("说明：{}", desc))
        );
    }
    println!();

    // 确认删除
    let confirm = inquire::Confirm::new(&crate::t!(
        format!("Are you sure you want to delete prompt preset '{}'?", id),
        format!("确定要删除提示词预设 '{}' 吗？", id)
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

    // 执行删除
    PromptService::delete_prompt(&state, app_type, id)?;

    println!(
        "{}",
        success(&crate::t!(
            format!("✓ Deleted prompt preset '{}'", id),
            format!("✓ 已删除提示词预设 '{}'", id)
        ))
    );

    Ok(())
}

fn show_prompt(app_type: AppType, id: &str) -> Result<(), AppError> {
    let state = get_state()?;
    let prompts = PromptService::get_prompts(&state, app_type)?;

    let prompt = prompts.get(id).ok_or_else(|| {
        AppError::Message(crate::t!(
            format!("Prompt preset '{}' not found", id),
            format!("未找到提示词预设 '{}'", id)
        ))
    })?;

    let updated = prompt
        .updated_at
        .and_then(|ts| {
            use chrono::{DateTime, Utc};
            DateTime::<Utc>::from_timestamp(ts, 0)
                .map(|dt| dt.format("%Y-%m-%d %H:%M:%S").to_string())
        })
        .unwrap_or_else(|| crate::t!("Unknown", "未知").to_string());

    println!(
        "{}",
        highlight(&crate::t!(
            format!("Prompt Preset: {}", prompt.name),
            format!("提示词预设：{}", prompt.name)
        ))
    );
    println!("{}", "=".repeat(50));
    println!("ID:          {}", id);
    println!(
        "{}",
        crate::t!(
            format!("Name:        {}", prompt.name),
            format!("名称：       {}", prompt.name)
        )
    );
    if let Some(desc) = &prompt.description {
        println!(
            "{}",
            crate::t!(
                format!("Description: {}", desc),
                format!("说明：       {}", desc)
            )
        );
    }
    println!(
        "{}",
        crate::t!(
            format!(
                "Status:      {}",
                if prompt.enabled {
                    highlight("Active")
                } else {
                    "Inactive".to_string()
                }
            ),
            format!(
                "状态：       {}",
                if prompt.enabled {
                    highlight("Active")
                } else {
                    "Inactive".to_string()
                }
            )
        )
    );
    println!(
        "{}",
        crate::t!(
            format!("Updated:     {}", updated),
            format!("更新时间：   {}", updated)
        )
    );
    println!();
    println!("{}", highlight(crate::t!("Content:", "内容：")));
    println!("{}", "-".repeat(50));
    println!("{}", prompt.content);
    println!("{}", "-".repeat(50));
    println!(
        "{}",
        crate::t!(
            format!("Lines: {}", prompt.content.lines().count()),
            format!("行数：{}", prompt.content.lines().count())
        )
    );
    println!(
        "{}",
        crate::t!(
            format!("Size:  {} bytes", prompt.content.len()),
            format!("大小：{} 字节", prompt.content.len())
        )
    );

    Ok(())
}

fn create_prompt(
    app_type: AppType,
    id: Option<String>,
    name: Option<String>,
    description: Option<String>,
) -> Result<(), AppError> {
    let state = get_state()?;
    let default_name = crate::t!(
        format!("Prompt {}", chrono::Local::now().format("%Y-%m-%d %H:%M")),
        format!("提示词 {}", chrono::Local::now().format("%Y-%m-%d %H:%M"))
    );
    let name = match name {
        Some(name) => name,
        None => inquire::Text::new(crate::t!("Prompt name:", "提示词名称："))
            .with_initial_value(&default_name)
            .prompt()
            .map_err(|e| {
                AppError::Message(crate::t!(
                    format!("Prompt failed: {}", e),
                    format!("交互提示失败：{}", e)
                ))
            })?,
    };
    let trimmed_name = name.trim();
    if trimmed_name.is_empty() {
        return Err(AppError::InvalidInput(
            crate::t!(
                "Prompt preset name cannot be empty",
                "提示词预设名称不能为空"
            )
            .to_string(),
        ));
    }

    let initial = crate::t!("# Write your prompt here\n", "# 在此编写提示词\n");

    println!(
        "{}",
        highlight(crate::t!("Create New Prompt Preset", "创建提示词预设"))
    );
    println!(
        "{}",
        info(crate::t!(
            "Opening external editor...",
            "正在打开外部编辑器…"
        ))
    );

    let edited = crate::cli::editor::open_external_editor(initial)?;
    let prompt = PromptService::create_prompt_with_id(
        &state,
        app_type.clone(),
        id.as_deref(),
        trimmed_name,
        description.as_deref(),
        &edited,
    )?;

    println!(
        "{}",
        success(&crate::t!(
            format!("✓ Created prompt preset '{}'", prompt.id),
            format!("✓ 已创建提示词预设 '{}'", prompt.id)
        ))
    );
    println!(
        "{}",
        info(&crate::t!(
            format!("  Name: {}", prompt.name),
            format!("  名称：{}", prompt.name)
        ))
    );
    println!(
        "{}",
        info(&crate::t!(
            format!("  Application: {}", app_type.as_str()),
            format!("  应用：{}", app_type.as_str())
        ))
    );
    println!(
        "{}",
        info(crate::t!(
            "Tip: Use 'cc-switch-tui prompts list' to view all presets.",
            "提示：使用 'cc-switch-tui prompts list' 查看所有预设。"
        ))
    );
    Ok(())
}

fn deactivate_prompt(app_type: AppType) -> Result<(), AppError> {
    let state = get_state()?;
    let prompts = PromptService::get_prompts(&state, app_type.clone())?;

    // Find currently enabled prompt
    let active = prompts
        .iter()
        .find(|(_, p)| p.enabled)
        .map(|(id, _)| id.clone());

    match active {
        Some(id) => {
            // Deactivate the current prompt
            PromptService::disable_prompt(&state, app_type.clone(), &id)?;

            println!(
                "{}",
                success(&crate::t!(
                    format!("✓ Deactivated prompt preset '{}'", id),
                    format!("✓ 已停用提示词预设 '{}'", id)
                ))
            );
            println!(
                "{}",
                info(&crate::t!(
                    format!("  Application: {}", app_type.as_str()),
                    format!("  应用：{}", app_type.as_str())
                ))
            );
            println!();
            println!(
                "{}",
                info(crate::t!(
                    "Note: The live configuration file has been cleared.",
                    "说明：应用配置文件已清空。"
                ))
            );
        }
        None => {
            println!(
                "{}",
                info(crate::t!(
                    "No active prompt to deactivate.",
                    "没有可停用的已激活提示词。"
                ))
            );
            println!(
                "{}",
                crate::t!(
                    format!(
                        "Use 'cc-switch-tui prompts activate <id>' to activate a prompt preset."
                    ),
                    format!("请使用 'cc-switch-tui prompts activate <id>' 激活提示词预设。")
                )
            );
        }
    }

    Ok(())
}

fn edit_prompt(_app_type: AppType, id: &str) -> Result<(), AppError> {
    let state = get_state()?;
    let prompts = PromptService::get_prompts(&state, _app_type.clone())?;
    let Some(mut prompt) = prompts.get(id).cloned() else {
        return Err(AppError::InvalidInput(crate::t!(
            format!("Prompt preset '{id}' not found"),
            format!("未找到提示词预设 '{id}'")
        )));
    };

    println!(
        "{}",
        info(&crate::t!(
            format!("Editing prompt preset '{}'...", id),
            format!("正在编辑提示词预设 '{}'…", id)
        ))
    );
    println!(
        "{}",
        info(crate::t!(
            "Opening external editor...",
            "正在打开外部编辑器…"
        ))
    );

    let edited = crate::cli::editor::open_external_editor(&prompt.content)?;

    if edited.trim_end() == prompt.content.trim_end() {
        println!(
            "{}",
            info(crate::t!("No changes detected.", "未检测到更改。"))
        );
        return Ok(());
    }

    let timestamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs() as i64;
    prompt.content = edited.trim_end().to_string();
    prompt.updated_at = Some(timestamp);

    PromptService::upsert_prompt(&state, _app_type.clone(), id, prompt)?;

    println!(
        "{}",
        success(&crate::t!(
            format!("✓ Updated prompt preset '{id}'"),
            format!("✓ 已更新提示词预设 '{id}'")
        ))
    );
    Ok(())
}

fn rename_prompt(
    app_type: AppType,
    id: &str,
    new_id: Option<String>,
    name: Option<String>,
    description: Option<String>,
) -> Result<(), AppError> {
    let state = get_state()?;
    let prompts = PromptService::get_prompts(&state, app_type.clone())?;
    let Some(prompt) = prompts.get(id) else {
        return Err(AppError::InvalidInput(crate::t!(
            format!("Prompt preset '{id}' not found"),
            format!("未找到提示词预设 '{id}'")
        )));
    };

    let should_prompt_name = name.is_none() && new_id.is_none() && description.is_none();
    let new_name = match name {
        Some(name) => name,
        None if should_prompt_name => {
            inquire::Text::new(crate::t!("New prompt name:", "新的提示词名称："))
                .with_initial_value(&prompt.name)
                .prompt()
                .map_err(|e| {
                    AppError::Message(crate::t!(
                        format!("Prompt failed: {}", e),
                        format!("交互提示失败：{}", e)
                    ))
                })?
        }
        None => prompt.name.clone(),
    };

    let trimmed = new_name.trim();
    if trimmed.is_empty() {
        return Err(AppError::InvalidInput(
            crate::t!(
                "Prompt preset name cannot be empty",
                "提示词预设名称不能为空"
            )
            .to_string(),
        ));
    }

    let new_id = new_id.unwrap_or_else(|| id.to_string());
    let next_description = description.or_else(|| prompt.description.clone());

    if new_id == id && trimmed == prompt.name && next_description == prompt.description {
        println!(
            "{}",
            info(crate::t!("No changes detected.", "未检测到更改。"))
        );
        return Ok(());
    }

    let prompt = PromptService::update_prompt_metadata(
        &state,
        app_type.clone(),
        id,
        &new_id,
        trimmed,
        next_description,
    )?;

    println!(
        "{}",
        success(&crate::t!(
            format!("✓ Updated prompt preset '{}'", prompt.id),
            format!("✓ 已更新提示词预设 '{}'", prompt.id)
        ))
    );
    println!(
        "{}",
        info(&crate::t!(
            format!("  Name: {}", prompt.name),
            format!("  名称：{}", prompt.name)
        ))
    );
    println!(
        "{}",
        info(&crate::t!(
            format!("  Application: {}", app_type.as_str()),
            format!("  应用：{}", app_type.as_str())
        ))
    );
    Ok(())
}

#[cfg(test)]
mod language_tests {
    use super::*;
    #[test]
    fn cli_language_pi_prompt_error_is_localized_without_touching_files() {
        use crate::i18n::{use_test_language, Language};
        for (language, expected) in [
            (Language::English, "only available with --app pi"),
            (Language::Chinese, "仅可用于 --app pi"),
        ] {
            let _language = use_test_language(language);
            let error = require_pi(&AppType::Claude, "SYSTEM.md")
                .unwrap_err()
                .to_string();
            assert!(error.contains(expected), "{error}");
            assert!(error.contains("SYSTEM.md"));
        }
    }
}
