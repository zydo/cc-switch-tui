use crate::app_config::McpApps;
use crate::cli::i18n::texts;
use crate::error::AppError;
use crate::services::McpService;

use super::super::app::ToastKind;
use super::super::data::{load_state, UiData};
use super::helpers::import_mcp_from_supported_apps;
use super::RuntimeActionContext;

pub(super) fn toggle(
    ctx: &mut RuntimeActionContext<'_>,
    id: String,
    enabled: bool,
) -> Result<(), AppError> {
    let state = load_state()?;
    McpService::toggle_app(&state, &id, ctx.app.app_type.clone(), enabled)?;
    if !crate::sync_policy::should_sync_live(&ctx.app.app_type) {
        let mut message = texts::tui_toast_mcp_updated().to_string();
        message.push(' ');
        message.push_str(&texts::tui_toast_live_sync_skipped_uninitialized(
            ctx.app.app_type.as_str(),
        ));
        ctx.app.push_toast(message, ToastKind::Warning);
    } else {
        ctx.app
            .push_toast(texts::tui_toast_mcp_updated(), ToastKind::Success);
    }
    *ctx.data = UiData::load(&ctx.app.app_type)?;
    Ok(())
}

pub(super) fn set_apps(
    ctx: &mut RuntimeActionContext<'_>,
    id: String,
    apps: McpApps,
) -> Result<(), AppError> {
    let Some(before) = ctx
        .data
        .mcp
        .rows
        .iter()
        .find(|row| row.id == id)
        .map(|row| row.server.apps.clone())
    else {
        ctx.app
            .push_toast(texts::tui_toast_mcp_server_not_found(), ToastKind::Warning);
        return Ok(());
    };

    let state = load_state()?;
    let Some(mut latest) = McpService::get_all_servers(&state)?
        .remove(&id)
        .map(|server| server.apps)
    else {
        ctx.app
            .push_toast(texts::tui_toast_mcp_server_not_found(), ToastKind::Warning);
        *ctx.data = UiData::load(&ctx.app.app_type)?;
        return Ok(());
    };
    let skipped: Vec<_> = McpService::supported_mcp_apps()
        .filter(|app| {
            if before.is_enabled_for(app) == apps.is_enabled_for(app) {
                return false;
            }
            latest.set_enabled_for(app, apps.is_enabled_for(app));
            !crate::sync_policy::should_sync_live(app)
        })
        .map(|app| app.as_str())
        .collect();
    if !McpService::set_apps(&state, &id, latest)? {
        ctx.app
            .push_toast(texts::tui_toast_mcp_server_not_found(), ToastKind::Warning);
    } else if skipped.is_empty() {
        ctx.app
            .push_toast(texts::tui_toast_mcp_updated(), ToastKind::Success);
    } else {
        ctx.app.push_toast(
            texts::tui_toast_mcp_updated_live_sync_skipped(&skipped),
            ToastKind::Warning,
        );
    }

    *ctx.data = UiData::load(&ctx.app.app_type)?;
    Ok(())
}

pub(super) fn delete(ctx: &mut RuntimeActionContext<'_>, id: String) -> Result<(), AppError> {
    let state = load_state()?;
    let deleted = McpService::delete_server(&state, &id)?;
    if deleted {
        ctx.app
            .push_toast(texts::tui_toast_mcp_server_deleted(), ToastKind::Success);
    } else {
        ctx.app
            .push_toast(texts::tui_toast_mcp_server_not_found(), ToastKind::Warning);
    }
    *ctx.data = UiData::load(&ctx.app.app_type)?;
    Ok(())
}

pub(super) fn import_supported_apps(ctx: &mut RuntimeActionContext<'_>) -> Result<(), AppError> {
    import_mcp_from_supported_apps(ctx.app, ctx.data)
}
