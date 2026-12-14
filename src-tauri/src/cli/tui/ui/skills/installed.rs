use super::*;

pub(super) fn render_skills_installed(
    frame: &mut Frame<'_>,
    app: &App,
    data: &UiData,
    area: Rect,
    theme: &super::theme::Theme,
) {
    let keys = crate::cli::tui::keymap::skills_installed::key_bar_items(app, data);
    let body = render_page_frame(
        frame,
        area,
        theme,
        app,
        texts::menu_manage_skills(),
        &keys,
        Some(installed_summary(app, data)),
    );

    let visible = skills_installed_filtered(app, data);

    let apps: Vec<_> = crate::SkillService::supported_skill_apps().collect();
    let header = Row::new(
        std::iter::once(Cell::from(texts::header_name()))
            .chain(apps.iter().map(|app| Cell::from(app.as_str()))),
    )
    .style(Style::default().fg(theme.dim).add_modifier(Modifier::BOLD));

    let rows = visible.iter().map(|skill| {
        let display_name = skill_display_name(&skill.name, &skill.directory);
        let display_name = if app.skill_updates.contains_key(&skill.id) {
            format!("{display_name} {}", texts::tui_skills_update_marker())
        } else {
            display_name.to_string()
        };
        Row::new(
            std::iter::once(Cell::from(display_name)).chain(
                apps.iter()
                    .map(|app| Cell::from(skill_marker(skill.apps.is_enabled_for(app)))),
            ),
        )
    });

    let widths = std::iter::once(Constraint::Min(10)).chain(
        apps.iter()
            .map(|app| Constraint::Length(app.as_str().len() as u16)),
    );
    let table = Table::new(rows, widths)
        .header(header)
        .block(Block::default().borders(Borders::NONE))
        .row_highlight_style(selection_style(theme))
        .highlight_symbol(highlight_symbol(theme));

    if data.skills.installed.is_empty() {
        render_empty_state(
            frame,
            body,
            theme,
            texts::tui_skills_empty_title(),
            texts::tui_skills_empty_subtitle(),
        );
        return;
    }

    let mut state = TableState::default();
    state.select(Some(app.skills_idx));
    frame.render_stateful_widget(table, inset_left(body, CONTENT_INSET_LEFT), &mut state);
}

fn installed_summary(app: &App, data: &UiData) -> String {
    let counts = app_counts(crate::SkillService::supported_skill_apps(), |target| {
        data.skills
            .installed
            .iter()
            .filter(|s| s.apps.is_enabled_for(target))
            .count()
    });
    if app.skill_updates.is_empty() {
        counts
    } else {
        format!(
            "{counts} · {}",
            texts::tui_skills_updates_available(app.skill_updates.len())
        )
    }
}

fn skill_marker(enabled: bool) -> &'static str {
    if enabled {
        texts::tui_marker_active()
    } else {
        texts::tui_marker_inactive()
    }
}
