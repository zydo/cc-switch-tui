//! `provider pool` and `provider dialect`: the provider pool every app draws
//! from, binding a pool provider to another app, and the dialect an
//! endpoint speaks.

use clap::Subcommand;

use crate::app_config::AppType;
use crate::cli::ui::{create_table, highlight, info, success};
use crate::domain::Dialect;
use crate::error::AppError;
use crate::services::ProviderService;
use crate::store::AppState;

#[derive(Subcommand, Debug, Clone)]
pub enum ProviderPoolCommand {
    /// List every provider in the pool and the apps that use it
    List,
    /// List pool providers the selected app can use but has not added
    Unbound,
    /// Add a pool provider to the selected app (shares its key and endpoints)
    Bind {
        /// Pool provider ID (see `provider pool unbound`)
        pool_id: String,
        /// Also switch the app to it
        #[arg(long)]
        switch: bool,
    },
}

pub(crate) fn execute(cmd: ProviderPoolCommand, app_type: AppType) -> Result<(), AppError> {
    let state = AppState::try_new()?;
    match cmd {
        ProviderPoolCommand::List => list(&state),
        ProviderPoolCommand::Unbound => unbound(&state, app_type),
        ProviderPoolCommand::Bind { pool_id, switch } => {
            let provider = ProviderService::bind(&state, app_type.clone(), &pool_id)?;
            println!(
                "{}",
                success(&crate::t!(
                    format!(
                        "Added {} to {} as {}.",
                        provider.name,
                        app_type.as_str(),
                        provider.id
                    ),
                    format!(
                        "已将 {} 添加到 {}，ID 为 {}。",
                        provider.name,
                        app_type.as_str(),
                        provider.id
                    )
                ))
            );
            if switch {
                ProviderService::switch(&state, app_type, &provider.id)?;
                println!(
                    "{}",
                    success(&crate::t!(
                        format!("Switched to {}.", provider.id),
                        format!("已切换到 {}。", provider.id)
                    ))
                );
            }
            Ok(())
        }
    }
}

fn endpoints_text(provider: &crate::domain::Provider) -> String {
    if provider.endpoints.is_empty() {
        return "-".to_string();
    }
    provider
        .endpoints
        .iter()
        .map(|endpoint| {
            format!(
                "{} {} ({})",
                endpoint.format.as_str(),
                endpoint.base_url,
                endpoint.dialect.label()
            )
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn list(state: &AppState) -> Result<(), AppError> {
    let pool = ProviderService::pool(state)?;
    if pool.is_empty() {
        println!(
            "{}",
            info(crate::t!("The pool is empty.", "供应商池为空。"))
        );
        return Ok(());
    }
    let mut table = create_table();
    table.set_header(vec![
        crate::t!("Pool ID", "池 ID"),
        crate::t!("Name", "名称"),
        crate::t!("Credential", "凭据"),
        crate::t!("Endpoints", "端点"),
        crate::t!("Apps", "应用"),
    ]);
    for entry in pool {
        let apps = entry
            .apps
            .iter()
            .map(|used| {
                let mark = if used.is_current { " ✓" } else { "" };
                if used.provider_id == entry.provider.id {
                    format!("{}{mark}", used.app_type)
                } else {
                    format!("{}:{}{mark}", used.app_type, used.provider_id)
                }
            })
            .collect::<Vec<_>>()
            .join("\n");
        table.add_row(vec![
            entry.provider.id.clone(),
            entry.provider.name.clone(),
            entry.provider.credential.describe(),
            endpoints_text(&entry.provider),
            apps,
        ]);
    }
    println!("{table}");
    println!(
        "{}",
        crate::t!(
            format!(
                "{} ✓ = current. Editing a provider in one app updates it in every app listed.",
                info("→")
            ),
            format!(
                "{} ✓ = 当前。在任一应用中编辑供应商，会同步到所列的每个应用。",
                info("→")
            )
        )
    );
    Ok(())
}

fn unbound(state: &AppState, app_type: AppType) -> Result<(), AppError> {
    let providers = ProviderService::unbound(state, app_type.clone())?;
    if providers.is_empty() {
        println!(
            "{}",
            info(&crate::t!(
                format!(
                    "Every pool provider {} can use is already added.",
                    app_type.as_str()
                ),
                format!("{} 可用的池中供应商都已添加。", app_type.as_str())
            ))
        );
        return Ok(());
    }
    let pool = ProviderService::pool(state)?;
    let mut table = create_table();
    table.set_header(vec![
        crate::t!("Pool ID", "池 ID"),
        crate::t!("Name", "名称"),
        crate::t!("Credential", "凭据"),
        crate::t!("Endpoints", "端点"),
    ]);
    for (id, provider) in providers {
        let Some(entry) = pool.iter().find(|entry| entry.provider.id == id) else {
            continue;
        };
        table.add_row(vec![
            id,
            provider.name,
            entry.provider.credential.describe(),
            endpoints_text(&entry.provider),
        ]);
    }
    println!("{table}");
    println!(
        "{}",
        crate::t!(
            format!(
                "{} Add one with: provider pool bind <pool-id> --app {}",
                info("→"),
                app_type.as_str()
            ),
            format!(
                "{} 添加：provider pool bind <池 ID> --app {}",
                info("→"),
                app_type.as_str()
            )
        )
    );
    Ok(())
}

/// `provider dialect <id> [dialect|auto]`.
pub(crate) fn dialect(app_type: AppType, id: &str, value: Option<&str>) -> Result<(), AppError> {
    let state = AppState::try_new()?;
    let provider = match value {
        None => ProviderService::get_provider(&state, app_type.clone(), id)?,
        Some(value) => {
            let chosen = if value.eq_ignore_ascii_case("auto") {
                None
            } else {
                Some(Dialect::parse(value).ok_or_else(|| {
                    AppError::InvalidInput(
                        crate::t!(
                            format!("Unknown dialect {value}. Known: auto, {}.", dialect_names()),
                            format!("未知方言 {value}。可用：auto, {}。", dialect_names())
                        )
                        .to_string(),
                    )
                })?)
            };
            ProviderService::set_dialect(&state, app_type.clone(), id, chosen)?
        }
    };
    let chosen = provider.meta.as_ref().and_then(|meta| meta.dialect);
    let (pool, _) = crate::pool::split(&app_type, &provider, None);
    if pool.endpoints.is_empty() {
        println!(
            "{}",
            info(&crate::t!(
                format!(
                    "{id} has no endpoint of its own; its credential decides how it is spoken to."
                ),
                format!("{id} 没有自己的端点，由其凭据决定通信方式。")
            ))
        );
    }
    for endpoint in &pool.endpoints {
        let how = if chosen.is_some() {
            crate::t!("chosen", "已指定")
        } else {
            crate::t!("from the host", "按主机推断")
        };
        println!(
            "{} {} → {} ({how})",
            endpoint.format.as_str(),
            endpoint.base_url,
            highlight(endpoint.dialect.label())
        );
    }
    Ok(())
}

fn dialect_names() -> String {
    Dialect::ALL
        .into_iter()
        .filter(|dialect| !matches!(dialect, Dialect::CodexOAuth | Dialect::Copilot))
        .map(Dialect::as_str)
        .collect::<Vec<_>>()
        .join(", ")
}

/// `provider add-endpoint <id> <format> <url>`.
pub(crate) fn add_endpoint(
    app_type: AppType,
    id: &str,
    format: &str,
    url: &str,
) -> Result<(), AppError> {
    let format = crate::domain::WireFormat::parse(format).ok_or_else(|| {
        AppError::InvalidInput(
            crate::t!(
                format!("Unknown format {format}. Known: anthropic, openai_chat, openai_responses, gemini."),
                format!("未知格式 {format}。可用：anthropic、openai_chat、openai_responses、gemini。")
            )
            .to_string(),
        )
    })?;
    let state = AppState::try_new()?;
    let pool = ProviderService::add_endpoint(&state, app_type, id, format, url)?;
    println!(
        "{}",
        success(&crate::t!(
            format!("{} now serves: {}.", pool.name, endpoints_text(&pool)),
            format!("{} 现在提供：{}。", pool.name, endpoints_text(&pool))
        ))
    );
    Ok(())
}
