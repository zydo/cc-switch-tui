use crate::cli::tui::app::failover_queue_position;
use crate::cli::tui::data;

use super::*;

fn failover_queue_label(data: &UiData, provider_id: &str) -> String {
    failover_queue_position(data, provider_id)
        .map(|position| format!("#{position}"))
        .unwrap_or_default()
}

pub(super) fn provider_rows_filtered<'a>(app: &App, data: &'a UiData) -> Vec<&'a ProviderRow> {
    let query = app.filter.query_lower();
    data.providers
        .rows
        .iter()
        .filter(|row| match &query {
            None => true,
            Some(q) => {
                data::provider_display_name(&app.app_type, row)
                    .to_lowercase()
                    .contains(q)
                    || row.provider.name.to_lowercase().contains(q)
                    || row.id.to_lowercase().contains(q)
            }
        })
        .collect()
}

fn provider_name_with_quota_line(
    app: &App,
    data: &UiData,
    row: &ProviderRow,
    show_quota: bool,
    theme: &super::theme::Theme,
) -> Line<'static> {
    let mut spans = vec![Span::raw(data::provider_display_name(&app.app_type, row))];
    let badge =
        if crate::cli::provider_routing::provider_requires_routing(&app.app_type, &row.provider) {
            Some((
                texts::tui_provider_needs_proxy_label(),
                if theme.no_color {
                    Style::default().add_modifier(Modifier::BOLD)
                } else {
                    Style::default()
                        .fg(theme.accent)
                        .add_modifier(Modifier::BOLD)
                },
            ))
        } else if matches!(app.app_type, AppType::Claude | AppType::Codex)
            && row
                .provider
                .category
                .as_deref()
                .is_some_and(|category| category.eq_ignore_ascii_case("official"))
        {
            Some((
                crate::t!("No Proxy Support", "不支持代理"),
                if theme.no_color {
                    Style::default()
                } else {
                    Style::default().fg(theme.comment)
                },
            ))
        } else {
            None
        };
    if let Some((label, style)) = badge {
        spans.push(Span::raw("  "));
        spans.push(Span::styled(format!("[{label}]"), style));
    }
    if show_quota {
        if let Some(quota) = quota_compact_line(data.quota.state_for(&row.id), theme, true) {
            spans.push(Span::styled("  (", Style::default().fg(theme.comment)));
            spans.extend(quota.spans);
            spans.push(Span::styled(")", Style::default().fg(theme.comment)));
        }
    }
    Line::from(spans)
}

fn render_provider_empty_state(frame: &mut Frame<'_>, area: Rect, theme: &super::theme::Theme) {
    render_empty_state(
        frame,
        area,
        theme,
        texts::tui_provider_empty_title(),
        texts::tui_provider_empty_subtitle(),
    );
}

/// Shown for a cold-switched app whose real data hasn't arrived yet. Distinct
/// from the empty state so a freshly switched-to app reads as "loading", never
/// as "no providers / import config".
fn render_provider_loading_state(frame: &mut Frame<'_>, area: Rect, theme: &super::theme::Theme) {
    let content_lines = vec![Line::styled(
        texts::tui_provider_loading(),
        Style::default().fg(theme.comment),
    )];
    let top_padding = area.height.saturating_sub(content_lines.len() as u16) / 2;
    let mut lines = Vec::with_capacity(top_padding as usize + content_lines.len());
    for _ in 0..top_padding {
        lines.push(Line::raw(""));
    }
    lines.extend(content_lines);
    frame.render_widget(
        Paragraph::new(lines)
            .alignment(Alignment::Center)
            .wrap(Wrap { trim: false }),
        area,
    );
}

pub(super) fn render_providers(
    frame: &mut Frame<'_>,
    app: &App,
    data: &UiData,
    area: Rect,
    theme: &super::theme::Theme,
) {
    let header_style = Style::default().fg(theme.dim).add_modifier(Modifier::BOLD);
    let table_style = Style::default();

    let visible = provider_rows_filtered(app, data);
    let keys = crate::cli::tui::keymap::providers::key_bar_items(app, data);
    let body = render_page_frame(
        frame,
        area,
        theme,
        app,
        texts::menu_manage_providers(),
        &keys,
        None,
    );

    if data.providers.rows.is_empty() {
        if data.providers.loading {
            render_provider_loading_state(frame, body, theme);
        } else {
            render_provider_empty_state(frame, body, theme);
        }
        return;
    }

    let failover_supported = crate::cli::tui::app::supports_failover_controls(&app.app_type);
    let header_cells = vec![
        Cell::from(""),
        Cell::from(texts::header_name()),
        Cell::from(texts::tui_header_api_url()),
    ];
    let header = Row::new(header_cells).style(header_style);

    let rows = visible.iter().enumerate().map(|(idx, row)| {
        let marker = if failover_supported && data.proxy.auto_failover_enabled {
            failover_queue_label(data, &row.id)
        } else if matches!(app.app_type, AppType::OpenClaw | AppType::Hermes) {
            if row.is_default_model {
                "*".to_string()
            } else if row.is_in_config {
                "+".to_string()
            } else {
                String::new()
            }
        } else if matches!(app.app_type, AppType::OpenCode | AppType::Pi) {
            if row.is_in_config {
                "+".to_string()
            } else {
                String::new()
            }
        } else if row.is_current {
            texts::tui_marker_active().to_string()
        } else {
            texts::tui_marker_inactive().to_string()
        };
        let api = row.api_url.as_deref().unwrap_or(texts::tui_na());
        let show_quota = row.is_current || idx == app.provider_idx;
        let agy_lines = show_quota
            .then(|| agy_quota_lines(data.quota.state_for(&row.id), theme))
            .flatten();
        let mut name_lines = vec![provider_name_with_quota_line(
            app,
            data,
            row,
            show_quota && agy_lines.is_none(),
            theme,
        )];
        if let Some(lines) = agy_lines {
            name_lines.extend(lines);
        }
        let height = name_lines.len() as u16;
        let cells = vec![
            Cell::from(marker),
            Cell::from(ratatui::text::Text::from(name_lines)),
            Cell::from(api),
        ];
        Row::new(cells).height(height)
    });

    let constraints = if app.app_type == AppType::Agy {
        vec![
            Constraint::Length(3),
            Constraint::Percentage(75),
            Constraint::Percentage(15),
        ]
    } else {
        vec![
            Constraint::Length(3),
            Constraint::Percentage(44),
            Constraint::Percentage(46),
        ]
    };

    let table = Table::new(rows, constraints)
        .header(header)
        .style(table_style)
        .block(Block::default().borders(Borders::NONE))
        .row_highlight_style(selection_style(theme))
        .highlight_symbol(highlight_symbol(theme));

    let mut state = TableState::default();
    state.select(Some(app.provider_idx));

    frame.render_stateful_widget(table, inset_left(body, CONTENT_INSET_LEFT), &mut state);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app_config::AppType;
    use crate::cli::tui::data::ProviderUsageQuota;
    use crate::provider::{Provider, ProviderMeta, UsageData, UsageResult, UsageScript};
    use crate::services::{CredentialStatus, QuotaTier, SubscriptionQuota};
    use ratatui::buffer::Buffer;
    use serde_json::json;

    fn all_text(buf: &Buffer) -> String {
        let mut all = String::new();
        for y in 0..buf.area.height {
            for x in 0..buf.area.width {
                all.push_str(buf[(x, y)].symbol());
            }
            all.push('\n');
        }
        all
    }

    fn current_official_claude_data() -> UiData {
        let mut data = super::super::tests::minimal_data(&AppType::Claude);
        let mut provider = Provider::with_id(
            "official".to_string(),
            "Claude Official".to_string(),
            json!({"env": {}}),
            None,
        );
        provider.category = Some("official".to_string());
        provider.meta = Some(ProviderMeta {
            usage_script: Some(UsageScript {
                enabled: true,
                language: "javascript".to_string(),
                code: String::new(),
                timeout: Some(10),
                api_key: None,
                base_url: None,
                access_token: None,
                user_id: None,
                template_type: Some("official_subscription".to_string()),
                auto_query_interval: Some(5),
                coding_plan_provider: None,
            }),
            ..Default::default()
        });
        data.providers.current_id = "official".to_string();
        data.providers.rows = vec![ProviderRow {
            id: "official".to_string(),
            provider,
            api_url: None,
            is_current: true,
            is_in_config: true,
            is_saved: true,
            is_default_model: false,
            primary_model_id: None,
            default_model_id: None,
        }];

        let target =
            data::quota_target_for_provider(&AppType::Claude, &data.providers.rows[0]).unwrap();
        data.quota.finish(
            target,
            ProviderUsageQuota::Subscription(SubscriptionQuota {
                tool: "claude".to_string(),
                credential_status: CredentialStatus::Valid,
                credential_message: None,
                success: true,
                tiers: vec![
                    QuotaTier {
                        name: "five_hour".to_string(),
                        utilization: 42.0,
                        resets_at: None,
                    },
                    QuotaTier {
                        name: "seven_day".to_string(),
                        utilization: 70.0,
                        resets_at: None,
                    },
                ],
                extra_usage: None,
                error: None,
                queried_at: Some(chrono::Utc::now().timestamp_millis()),
                reset_credits: None,
            }),
        );
        data
    }

    fn usage_script_data() -> UiData {
        let mut data = super::super::tests::minimal_data(&AppType::Claude);
        let mut provider = Provider::with_id(
            "usage-provider".to_string(),
            "Usage Provider".to_string(),
            json!({"env": {"ANTHROPIC_BASE_URL": "https://api.example.com"}}),
            None,
        );
        provider.meta = Some(ProviderMeta {
            usage_script: Some(UsageScript {
                enabled: true,
                language: "javascript".to_string(),
                code: "return { planName: 'default', remaining: 12, unit: 'USD' }".to_string(),
                timeout: Some(10),
                api_key: None,
                base_url: None,
                access_token: None,
                user_id: None,
                template_type: Some("general".to_string()),
                auto_query_interval: Some(5),
                coding_plan_provider: None,
            }),
            ..Default::default()
        });
        data.providers.current_id = "usage-provider".to_string();
        data.providers.rows = vec![ProviderRow {
            id: "usage-provider".to_string(),
            provider,
            api_url: Some("https://api.example.com".to_string()),
            is_current: true,
            is_in_config: true,
            is_saved: true,
            is_default_model: false,
            primary_model_id: None,
            default_model_id: None,
        }];

        let target =
            data::quota_target_for_provider(&AppType::Claude, &data.providers.rows[0]).unwrap();
        data.quota.finish(
            target,
            ProviderUsageQuota::Script(UsageResult {
                success: true,
                data: Some(vec![UsageData {
                    plan_name: Some("default".to_string()),
                    extra: None,
                    is_valid: Some(true),
                    invalid_message: None,
                    total: None,
                    used: None,
                    remaining: Some(12.0),
                    unit: Some("USD".to_string()),
                }]),
                error: None,
            }),
        );
        data
    }

    fn coding_plan_usage_data() -> UiData {
        let mut data = usage_script_data();
        let target =
            data::quota_target_for_provider(&AppType::Claude, &data.providers.rows[0]).unwrap();
        data.quota.finish(
            target,
            ProviderUsageQuota::Script(UsageResult {
                success: true,
                data: Some(vec![
                    UsageData {
                        plan_name: Some("five_hour".to_string()),
                        extra: None,
                        is_valid: Some(true),
                        invalid_message: None,
                        total: Some(100.0),
                        used: Some(0.0),
                        remaining: Some(100.0),
                        unit: Some("%".to_string()),
                    },
                    UsageData {
                        plan_name: Some("weekly_limit".to_string()),
                        extra: None,
                        is_valid: Some(true),
                        invalid_message: None,
                        total: Some(100.0),
                        used: Some(100.0),
                        remaining: Some(0.0),
                        unit: Some("%".to_string()),
                    },
                ]),
                error: None,
            }),
        );
        data
    }

    fn claude_openai_chat_data() -> UiData {
        let mut data = super::super::tests::minimal_data(&AppType::Claude);
        data.providers.rows[0].provider = Provider::with_id(
            "p1".to_string(),
            "OpenAI Format Provider".to_string(),
            json!({"env": {"ANTHROPIC_BASE_URL": "https://api.example.com"}}),
            None,
        );
        data.providers.rows[0].provider.meta = Some(ProviderMeta {
            api_format: Some("openai_chat".to_string()),
            ..Default::default()
        });
        data
    }

    fn codex_chat_wire_api_data() -> UiData {
        let mut data = super::super::tests::minimal_data(&AppType::Codex);
        data.providers.rows[0].provider = Provider::with_id(
            "p1".to_string(),
            "Chat Wire Provider".to_string(),
            json!({
                "config": "model_provider = \"custom\"\nmodel = \"model\"\n\n[model_providers.custom]\nbase_url = \"https://api.example.com/v1\"\nwire_api = \"chat\"\nrequires_openai_auth = true\n"
            }),
            None,
        );
        data
    }

    fn codex_anthropic_data() -> UiData {
        let mut data = super::super::tests::minimal_data(&AppType::Codex);
        data.providers.rows[0].provider = Provider::with_id(
            "p1".to_string(),
            "Anthropic Gateway".to_string(),
            json!({
                "config": "model_provider = \"custom\"\nmodel = \"claude-sonnet-4-6\"\n\n[model_providers.custom]\nbase_url = \"https://api.example.com/v1\"\nwire_api = \"responses\"\nrequires_openai_auth = true\n"
            }),
            None,
        );
        data.providers.rows[0].provider.meta = Some(ProviderMeta {
            api_format: Some("anthropic".to_string()),
            ..Default::default()
        });
        data
    }

    #[test]
    fn agy_provider_badge_uses_the_shared_english_and_chinese_labels() {
        let _lock = super::super::tests::lock_env();
        for language in [
            crate::i18n::Language::English,
            crate::i18n::Language::Chinese,
        ] {
            let _lang = crate::i18n::use_test_language(language);
            let mut app = App::new(Some(AppType::Agy));
            app.route = Route::Providers;
            app.focus = Focus::Content;
            let mut data = current_official_claude_data();
            data.providers.rows[0].provider = Provider::with_id(
                "official".into(),
                "Messages API".into(),
                json!({"env":{"GEMINI_API_KEY":"fixture","GOOGLE_GEMINI_BASE_URL":"https://example.test/anthropic"},"gateway":{"wireProtocol":"anthropic"}}),
                None,
            );
            let all = all_text(&super::super::tests::render_with_size(&app, &data, 180, 40));
            let compact: String = all.chars().filter(|c| !c.is_whitespace()).collect();
            let label: String = texts::tui_provider_needs_proxy_label()
                .chars()
                .filter(|c| !c.is_whitespace())
                .collect();
            assert!(compact.contains(&format!("[{label}]")), "{all}");
        }
    }

    #[test]
    fn agy_quota_renders_all_model_groups_and_windows() {
        let _lock = super::super::tests::lock_env();
        for language in [
            crate::i18n::Language::English,
            crate::i18n::Language::Chinese,
        ] {
            let _lang = crate::i18n::use_test_language(language);
            let mut app = App::new(Some(AppType::Agy));
            app.focus = Focus::Content;
            let mut data = current_official_claude_data();
            data.providers.rows[0].provider.meta = None;
            let target =
                data::quota_target_for_provider(&AppType::Agy, &data.providers.rows[0]).unwrap();
            let tiers = [
                ("agy_gemini_five_hour", 11.0),
                ("agy_gemini_weekly", 22.0),
                ("agy_gemini_argon_weekly", 33.0),
                ("agy_third_party_five_hour", 100.0),
                ("agy_third_party_weekly", 99.0),
            ];
            data.quota.finish(
                target,
                ProviderUsageQuota::Subscription(SubscriptionQuota {
                    tool: "agy".into(),
                    credential_status: CredentialStatus::Valid,
                    credential_message: None,
                    success: true,
                    tiers: tiers
                        .iter()
                        .map(|(name, utilization)| QuotaTier {
                            name: (*name).into(),
                            utilization: *utilization,
                            resets_at: None,
                        })
                        .collect(),
                    extra_usage: None,
                    reset_credits: None,
                    error: None,
                    queried_at: Some(chrono::Utc::now().timestamp_millis()),
                }),
            );
            let target =
                data::quota_target_for_provider(&AppType::Agy, &data.providers.rows[0]).unwrap();
            data.quota.mark_loading(target, true);
            for (route, width, height) in [
                (Route::Main, 80, 24),
                (Route::Providers, 80, 24),
                (Route::Main, 120, 40),
                (Route::Providers, 120, 40),
            ] {
                app.route = route;
                let all = all_text(&super::super::tests::render_with_size(
                    &app, &data, width, height,
                ));
                let compact: String = all.chars().filter(|c| !c.is_whitespace()).collect();
                let loading: String = texts::tui_quota_loading()
                    .chars()
                    .filter(|c| !c.is_whitespace())
                    .collect();
                assert!(compact.contains(&loading), "{all}");
                for (name, utilization) in tiers {
                    let label = agy_quota_short_label(name);
                    let compact: String = all.chars().filter(|c| !c.is_whitespace()).collect();
                    let expected: String = format!("{label} {utilization:.0}%")
                        .chars()
                        .filter(|c| !c.is_whitespace())
                        .collect();
                    assert!(compact.contains(&expected), "{all}");
                }
            }
        }
    }

    #[test]
    fn routing_dialog_shows_three_actions_and_global_launch_consequence_in_both_languages() {
        let _lock = super::super::tests::lock_env();
        for language in [
            crate::i18n::Language::English,
            crate::i18n::Language::Chinese,
        ] {
            let _lang = crate::cli::i18n::use_test_language(language);
            let mut app = App::new(Some(AppType::Claude));
            app.overlay = Overlay::Confirm(crate::cli::tui::app::ConfirmOverlay {
                title: "Routing".into(),
                message: "This action changes the global provider.".into(),
                action: ConfirmAction::ProviderRoutingChoice {
                    app_type: AppType::Claude,
                    provider_id: "p1".into(),
                    temporary: true,
                },
            });
            let data = super::super::tests::minimal_data(&AppType::Claude);
            let text = all_text(&super::super::tests::render_with_size(&app, &data, 180, 40));
            let compact = text.split_whitespace().collect::<Vec<_>>().join(" ");
            if language == crate::i18n::Language::English {
                for label in [
                    "Cancel",
                    "Launch directly anyway",
                    "Enable proxy, switch globally, and launch",
                ] {
                    assert!(compact.contains(label), "{compact}");
                }
            } else {
                let compact = compact.replace(' ', "");
                for label in ["取消", "仍然直连启动", "开启Proxy、全局切换并启动"]
                {
                    assert!(compact.contains(label), "{compact}");
                }
            }
        }
    }

    #[test]
    fn routing_dialog_for_a_global_switch_omits_the_direct_action() {
        let _lock = super::super::tests::lock_env();
        for language in [
            crate::i18n::Language::English,
            crate::i18n::Language::Chinese,
        ] {
            let _lang = crate::cli::i18n::use_test_language(language);
            let mut app = App::new(Some(AppType::Claude));
            app.overlay = Overlay::Confirm(crate::cli::tui::app::ConfirmOverlay {
                title: "Routing".into(),
                message: "This action changes the global provider.".into(),
                action: ConfirmAction::ProviderRoutingChoice {
                    app_type: AppType::Claude,
                    provider_id: "p1".into(),
                    temporary: false,
                },
            });
            let data = super::super::tests::minimal_data(&AppType::Claude);
            let text = all_text(&super::super::tests::render_with_size(&app, &data, 180, 40));
            let compact = text.split_whitespace().collect::<Vec<_>>().join(" ");
            if language == crate::i18n::Language::English {
                assert!(compact.contains("Start routing and use this provider"));
                assert!(!compact.contains("Switch directly anyway"), "{compact}");
            } else {
                let compact = compact.replace(' ', "");
                assert!(compact.contains("开始路由并使用它"));
                assert!(!compact.contains("仍然直连切换"), "{compact}");
            }
        }
    }

    #[test]
    fn routing_badge_matches_managed_requirements_and_stays_visible_when_routed() {
        let _lock = super::super::tests::lock_env();
        let _lang = crate::cli::i18n::use_test_language(crate::cli::i18n::Language::English);
        for (app_type, typ, official, expected) in [
            (AppType::Claude, "codex_oauth", true, true),
            (AppType::Claude, "xai_oauth", true, true),
            (AppType::Codex, "xai_oauth", false, true),
            (AppType::Codex, "codex_oauth", true, false),
            (AppType::Claude, "", true, false),
            (AppType::Claude, "", false, false),
            (AppType::GrokBuild, "xai_oauth", true, false),
        ] {
            let app = App::new(Some(app_type.clone()));
            let mut data = super::super::tests::minimal_data(&app_type);
            let mut provider = Provider::with_id("p1".into(), "Provider".into(), json!({}), None);
            provider.meta = Some(ProviderMeta {
                provider_type: Some(typ.into()),
                ..Default::default()
            });
            provider.category = official.then(|| "official".into());
            data.providers.rows[0].provider = provider;
            let theme = super::super::theme::theme_for(&app_type);
            for running in [false, true] {
                data.proxy.running = running;
                data.proxy.claude_takeover = running;
                data.proxy.codex_takeover = running;
                let line = provider_name_with_quota_line(
                    &app,
                    &data,
                    &data.providers.rows[0],
                    false,
                    &theme,
                );
                let text = line
                    .spans
                    .iter()
                    .map(|span| span.content.as_ref())
                    .collect::<String>();
                assert_eq!(
                    text.contains("[Needs Proxy]"),
                    expected,
                    "{app_type:?} {typ}: {text}"
                );
                assert_eq!(
                    text.contains("No Proxy Support"),
                    !expected && official && matches!(app_type, AppType::Claude | AppType::Codex)
                );
            }
        }
    }

    #[test]
    fn claude_provider_list_marks_openai_format_as_needing_proxy() {
        let _lock = super::super::tests::lock_env();
        let _no_color = super::super::tests::EnvGuard::remove("NO_COLOR");
        let _lang = crate::cli::i18n::use_test_language(crate::cli::i18n::Language::English);

        let mut app = App::new(Some(AppType::Claude));
        app.route = Route::Providers;
        app.focus = Focus::Content;
        let data = claude_openai_chat_data();
        let all = all_text(&super::super::tests::render_with_size(&app, &data, 180, 40));

        assert!(all.contains("OpenAI Format Provider"), "{all}");
        assert!(all.contains("[Needs Proxy]"), "{all}");
        assert!(!all.contains("No Proxy Support"), "{all}");
    }

    #[test]
    fn codex_provider_list_marks_chat_wire_api_as_needing_proxy() {
        let _lock = super::super::tests::lock_env();
        let _no_color = super::super::tests::EnvGuard::remove("NO_COLOR");
        let _lang = crate::cli::i18n::use_test_language(crate::cli::i18n::Language::English);

        let mut app = App::new(Some(AppType::Codex));
        app.route = Route::Providers;
        app.focus = Focus::Content;
        let data = codex_chat_wire_api_data();
        let all = all_text(&super::super::tests::render_with_size(&app, &data, 180, 40));

        assert!(all.contains("Chat Wire Provider"), "{all}");
        assert!(all.contains("[Needs Proxy]"), "{all}");
    }

    #[test]
    fn codex_provider_list_marks_anthropic_as_needing_proxy() {
        let _lock = super::super::tests::lock_env();
        let _no_color = super::super::tests::EnvGuard::remove("NO_COLOR");
        let _lang = crate::cli::i18n::use_test_language(crate::cli::i18n::Language::English);

        let mut app = App::new(Some(AppType::Codex));
        app.route = Route::Providers;
        app.focus = Focus::Content;
        let data = codex_anthropic_data();
        let all = all_text(&super::super::tests::render_with_size(&app, &data, 180, 40));

        assert!(all.contains("Anthropic Gateway"), "{all}");
        assert!(all.contains("[Needs Proxy]"), "{all}");
    }

    #[test]
    fn provider_proxy_badge_uses_chinese_text() {
        let _lock = super::super::tests::lock_env();
        let _no_color = super::super::tests::EnvGuard::remove("NO_COLOR");
        let _lang = crate::cli::i18n::use_test_language(crate::cli::i18n::Language::Chinese);

        let mut app = App::new(Some(AppType::Claude));
        app.route = Route::Providers;
        app.focus = Focus::Content;
        let data = claude_openai_chat_data();
        let all = all_text(&super::super::tests::render_with_size(&app, &data, 180, 40));
        let compact = all.replace(' ', "");

        assert!(compact.contains("[需要代理]"), "{all}");
        assert!(!all.contains("Needs Proxy"), "{all}");
    }

    #[test]
    fn claude_provider_list_key_bar_shows_launch_temp_hint() {
        let _lock = super::super::tests::lock_env();
        let _no_color = super::super::tests::EnvGuard::remove("NO_COLOR");

        let mut app = App::new(Some(AppType::Claude));
        app.route = Route::Providers;
        app.focus = Focus::Content;

        let data = super::super::tests::minimal_data(&app.app_type);
        let all = all_text(&super::super::tests::render(&app, &data));

        assert!(
            all.contains(&format!("o {}", texts::tui_key_launch_temp())),
            "{all}"
        );
    }

    #[test]
    fn codex_provider_list_key_bar_shows_launch_temp_hint() {
        let _lock = super::super::tests::lock_env();
        let _no_color = super::super::tests::EnvGuard::remove("NO_COLOR");

        let mut app = App::new(Some(AppType::Codex));
        app.route = Route::Providers;
        app.focus = Focus::Content;

        let data = super::super::tests::minimal_data(&app.app_type);
        let all = all_text(&super::super::tests::render(&app, &data));

        assert!(
            all.contains(&format!("o {}", texts::tui_key_launch_temp())),
            "{all}"
        );
    }

    #[test]
    fn official_provider_list_shows_compact_reset_countdown() {
        let _lock = super::super::tests::lock_env();
        let _lang = crate::cli::i18n::use_test_language(crate::cli::i18n::Language::English);
        let mut app = App::new(Some(AppType::Claude));
        app.route = Route::Providers;
        app.focus = Focus::Content;
        let mut data = current_official_claude_data();
        let Some(ProviderUsageQuota::Subscription(mut quota)) =
            data.quota.state_for("official").unwrap().quota.clone()
        else {
            panic!("expected subscription quota");
        };
        quota.tiers[0].resets_at =
            Some((chrono::Utc::now() + chrono::Duration::seconds(12_630)).to_rfc3339());
        quota.tiers[1].resets_at = Some("invalid".to_string());
        let target =
            data::quota_target_for_provider(&AppType::Claude, &data.providers.rows[0]).unwrap();
        data.quota
            .finish(target, ProviderUsageQuota::Subscription(quota));

        let all = all_text(&super::super::tests::render_with_size(&app, &data, 220, 40));
        assert!(all.contains("5h 42%  7d 70%"), "{all}");
        assert!(all.contains("(5h 3h30m)"), "{all}");
        assert!(all.contains("7d 70%"), "{all}");
        assert!(!all.contains("invalid"), "{all}");
        assert!(!all.contains(texts::tui_header_quota()), "{all}");
    }

    #[test]
    fn provider_quota_keeps_values_and_refresh_status_visible_on_narrow_terminals() {
        let _lock = super::super::tests::lock_env();
        let _lang = crate::cli::i18n::use_test_language(crate::cli::i18n::Language::English);
        let mut app = App::new(Some(AppType::Claude));
        app.route = Route::Providers;
        app.focus = Focus::Content;
        let mut data = current_official_claude_data();
        let Some(ProviderUsageQuota::Subscription(mut quota)) =
            data.quota.state_for("official").unwrap().quota.clone()
        else {
            panic!("expected subscription quota");
        };
        for tier in &mut quota.tiers {
            tier.resets_at = Some((chrono::Utc::now() + chrono::Duration::hours(3)).to_rfc3339());
        }
        let target =
            data::quota_target_for_provider(&AppType::Claude, &data.providers.rows[0]).unwrap();
        data.quota
            .finish(target.clone(), ProviderUsageQuota::Subscription(quota));
        data.quota.mark_loading(target.clone(), true);

        let mut baseline = current_official_claude_data();
        baseline.quota.mark_loading(target, true);
        let labels = ["5h 42%  7d 70%", "s ago", texts::tui_quota_loading()];
        let mut compared = [0; 3];
        for width in [120, 140, 160, 180, 200, 220] {
            let before = all_text(&super::super::tests::render_with_size(
                &app, &baseline, width, 40,
            ));
            let all = all_text(&super::super::tests::render_with_size(
                &app, &data, width, 40,
            ));
            let Some(before_row) = before
                .lines()
                .find(|line| line.contains("Claude Official") && line.contains("5h 42%"))
            else {
                continue;
            };
            let after_row = all
                .lines()
                .find(|line| line.contains("Claude Official") && line.contains("5h 42%"))
                .unwrap();
            for (index, label) in labels.iter().enumerate() {
                if before_row.contains(label) {
                    compared[index] += 1;
                    assert!(
                        after_row.contains(label),
                        "width={width}, label={label}\n{all}"
                    );
                }
            }
        }
        assert!(
            compared.iter().all(|count| *count > 0),
            "cover all quota/status fields: {compared:?}"
        );
    }

    #[test]
    fn official_provider_list_shows_inline_quota_and_refresh_hint() {
        let _lock = super::super::tests::lock_env();
        let _no_color = super::super::tests::EnvGuard::remove("NO_COLOR");

        let mut app = App::new(Some(AppType::Claude));
        app.route = Route::Providers;
        app.focus = Focus::Content;
        let data = current_official_claude_data();
        let all = all_text(&super::super::tests::render_with_size(&app, &data, 180, 40));

        assert!(!all.contains(texts::tui_header_quota()), "{all}");
        assert!(
            all.contains(&format!("r {}", texts::tui_key_refresh())),
            "{all}"
        );
        assert!(all.contains("Claude Official"), "{all}");
        assert!(all.contains("5h 42%"), "{all}");
        assert!(all.contains("s ago"), "{all}");
    }

    #[test]
    fn provider_list_shows_selected_non_current_quota_result() {
        let _lock = super::super::tests::lock_env();
        let _no_color = super::super::tests::EnvGuard::remove("NO_COLOR");

        let mut app = App::new(Some(AppType::Claude));
        app.route = Route::Providers;
        app.focus = Focus::Content;
        app.provider_idx = 1;
        let mut data = current_official_claude_data();
        data.providers.current_id = "custom".to_string();
        data.providers.rows[0].is_current = false;
        data.providers.rows.insert(
            0,
            ProviderRow {
                id: "custom".to_string(),
                provider: Provider::with_id(
                    "custom".to_string(),
                    "Custom".to_string(),
                    json!({"env": {"ANTHROPIC_BASE_URL": "https://api.example.com"}}),
                    None,
                ),
                api_url: Some("https://api.example.com".to_string()),
                is_current: true,
                is_in_config: true,
                is_saved: true,
                is_default_model: false,
                primary_model_id: None,
                default_model_id: None,
            },
        );
        let all = all_text(&super::super::tests::render_with_size(&app, &data, 180, 40));

        assert!(
            all.contains(&format!("r {}", texts::tui_key_refresh())),
            "{all}"
        );
        assert!(!all.contains(texts::tui_header_quota()), "{all}");
        assert!(all.contains("5h 42%"), "{all}");
        assert!(all.contains("s ago"), "{all}");
    }

    #[test]
    fn usage_script_quota_hides_default_plan_name_and_shows_checked_time() {
        let _lock = super::super::tests::lock_env();
        let _no_color = super::super::tests::EnvGuard::remove("NO_COLOR");
        let _lang = crate::cli::i18n::use_test_language(crate::cli::i18n::Language::English);

        let mut app = App::new(Some(AppType::Claude));
        app.route = Route::Providers;
        app.focus = Focus::Content;
        let data = usage_script_data();
        let all = all_text(&super::super::tests::render_with_size(&app, &data, 180, 40));

        assert!(all.contains("Usage Provider"), "{all}");
        assert!(all.contains("12 USD"), "{all}");
        assert!(all.contains("second ago"), "{all}");
        assert!(!all.contains("default"), "{all}");
    }

    #[test]
    fn coding_plan_quota_uses_localized_window_labels() {
        let _lock = super::super::tests::lock_env();
        let _no_color = super::super::tests::EnvGuard::remove("NO_COLOR");
        let _lang = crate::cli::i18n::use_test_language(crate::cli::i18n::Language::English);

        let mut app = App::new(Some(AppType::Claude));
        app.route = Route::Providers;
        app.focus = Focus::Content;
        let data = coding_plan_usage_data();
        let all = all_text(&super::super::tests::render_with_size(&app, &data, 240, 40));

        assert!(all.contains("5h 100 / 100 % left, 0 used"), "{all}");
        assert!(all.contains("weekly 0 / 100 % left, 100 used"), "{all}");
        assert!(!all.contains("five_hour"), "{all}");
        assert!(!all.contains("weekly_limit"), "{all}");
    }

    #[cfg(not(unix))]
    #[test]
    fn claude_provider_list_key_bar_hides_launch_temp_hint_on_non_unix() {
        let _lock = super::super::tests::lock_env();
        let _no_color = super::super::tests::EnvGuard::remove("NO_COLOR");

        let mut app = App::new(Some(AppType::Claude));
        app.route = Route::Providers;
        app.focus = Focus::Content;

        let data = super::super::tests::minimal_data(&app.app_type);
        let all = all_text(&super::super::tests::render(&app, &data));

        assert!(
            !all.contains(&format!("o {}", texts::tui_key_launch_temp())),
            "{all}"
        );
    }
}
