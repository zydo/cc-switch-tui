use super::*;

pub(super) fn mcp_rows_filtered<'a>(app: &App, data: &'a UiData) -> Vec<&'a McpRow> {
    let query = app.filter.query_lower();
    data.mcp
        .rows
        .iter()
        .filter(|row| match &query {
            None => true,
            Some(q) => {
                row.server.name.to_lowercase().contains(q) || row.id.to_lowercase().contains(q)
            }
        })
        .collect()
}

pub(super) fn render_mcp(
    frame: &mut Frame<'_>,
    app: &App,
    data: &UiData,
    area: Rect,
    theme: &super::theme::Theme,
) {
    let visible = mcp_rows_filtered(app, data);

    let apps: Vec<_> = crate::McpService::supported_mcp_apps().collect();
    let header = Row::new(
        std::iter::once(Cell::from(texts::header_name()))
            .chain(apps.iter().map(|app| Cell::from(app.as_str()))),
    )
    .style(Style::default().fg(theme.dim).add_modifier(Modifier::BOLD));

    let rows = visible.iter().map(|row| {
        Row::new(
            std::iter::once(Cell::from(row.server.name.clone())).chain(apps.iter().map(|app| {
                Cell::from(if row.server.apps.is_enabled_for(app) {
                    texts::tui_marker_active()
                } else {
                    texts::tui_marker_inactive()
                })
            })),
        )
    });

    let keys = crate::cli::tui::keymap::mcp::key_bar_items(app, data);
    let counts = app_counts(crate::McpService::supported_mcp_apps(), |target| {
        data.mcp
            .rows
            .iter()
            .filter(|row| row.server.apps.is_enabled_for(target))
            .count()
    });
    let summary = format!("{} · {counts}", crate::t!("Installed", "已安装"));
    let body = render_page_frame(
        frame,
        area,
        theme,
        app,
        texts::menu_manage_mcp(),
        &keys,
        Some(summary),
    );

    let widths = std::iter::once(Constraint::Min(10)).chain(
        apps.iter()
            .map(|app| Constraint::Length(app.as_str().len() as u16)),
    );
    let table = Table::new(rows, widths)
        .header(header)
        .block(Block::default().borders(Borders::NONE))
        .row_highlight_style(selection_style(theme))
        .highlight_symbol(highlight_symbol(theme));

    if data.mcp.rows.is_empty() {
        render_empty_state(
            frame,
            body,
            theme,
            texts::tui_mcp_empty_title(),
            texts::tui_mcp_empty_subtitle(),
        );
        return;
    }

    let mut state = TableState::default();
    state.select(Some(app.mcp_idx));

    frame.render_stateful_widget(table, inset_left(body, CONTENT_INSET_LEFT), &mut state);
}
