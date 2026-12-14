use clap::Subcommand;

use crate::app_config::AppType;
use crate::cli::proxy_settings::{
    proxy_lan_exposure_warning, proxy_listen_address_is_local, validate_proxy_listen_address,
    validate_proxy_listen_port,
};
use crate::cli::ui::{highlight, info, success, warning};
use crate::error::AppError;
use crate::{AppState, ProxyConfig};

#[cfg(unix)]
use crate::daemon::ipc::client as daemon_client;
#[cfg(unix)]
use crate::daemon::ipc::protocol::{Request as DaemonRequest, Response as DaemonResponse};
#[cfg(unix)]
use crate::daemon::supervisor::{DAEMON_SOCKET_ENV, SESSION_TOKEN_ENV};

#[derive(Subcommand, Debug, Clone)]
pub enum ProxyCommand {
    /// Show current proxy configuration and routes
    #[command(about = crate::t!("Show current proxy configuration and routes", "显示当前代理配置和路由"), long_about = crate::t!("Show current proxy configuration and routes", "显示当前代理配置和路由"))]
    Show,

    /// Enable the persisted proxy switch
    #[command(about = crate::t!("Enable the persisted proxy switch", "启用持久化代理开关"), long_about = crate::t!("Enable the persisted proxy switch", "启用持久化代理开关"))]
    Enable,

    /// Disable the persisted proxy switch
    #[command(about = crate::t!("Disable the persisted proxy switch", "禁用持久化代理开关"), long_about = crate::t!("Disable the persisted proxy switch", "禁用持久化代理开关"))]
    Disable,

    /// Configure the selected app's proxy route
    #[command(about = crate::t!("Configure the selected app's proxy route", "配置所选应用的代理路由"), long_about = crate::t!("Configure the selected app's proxy route", "配置所选应用的代理路由"))]
    Config {
        /// Set the global proxy listen address
        #[arg(help = crate::t!("Set the global proxy listen address", "设置全局代理监听地址"), long_help = crate::t!("Set the global proxy listen address", "设置全局代理监听地址"))]
        #[arg(long)]
        listen_address: Option<String>,

        /// Set the selected app's daemon worker listen port
        #[arg(help = crate::t!("Set the selected app's daemon worker listen port", "设置所选应用的守护工作进程监听端口"), long_help = crate::t!("Set the selected app's daemon worker listen port", "设置所选应用的守护工作进程监听端口"))]
        #[arg(long)]
        listen_port: Option<u16>,
    },

    /// Start the local proxy in the foreground for debugging
    #[command(about = crate::t!("Start the local proxy in the foreground for debugging", "在前台启动本地代理以进行调试"), long_about = crate::t!("Start the local proxy in the foreground for debugging", "在前台启动本地代理以进行调试"))]
    Serve {
        /// Override listen address for this run only
        #[arg(help = crate::t!("Override listen address for this run only", "仅为本次运行覆盖监听地址"), long_help = crate::t!("Override listen address for this run only", "仅为本次运行覆盖监听地址"))]
        #[arg(long)]
        listen_address: Option<String>,

        /// Override listen port for this run only
        #[arg(help = crate::t!("Override listen port for this run only", "仅为本次运行覆盖监听端口"), long_help = crate::t!("Override listen port for this run only", "仅为本次运行覆盖监听端口"))]
        #[arg(long)]
        listen_port: Option<u16>,

        /// Enable manual takeover for the given app while this foreground session is running
        #[arg(help = crate::t!("Enable manual takeover for the given app while this foreground session is running", "在此前台会话运行期间，手动接管指定应用"), long_help = crate::t!("Enable manual takeover for the given app while this foreground session is running", "在此前台会话运行期间，手动接管指定应用"))]
        #[arg(long = "takeover", value_enum)]
        takeovers: Vec<AppType>,
    },
}

pub fn execute(cmd: ProxyCommand, app: Option<AppType>) -> Result<(), AppError> {
    let app_type = app.unwrap_or(AppType::Claude);
    match cmd {
        ProxyCommand::Show => show_proxy(),
        ProxyCommand::Enable => set_proxy_enabled(app_type, true),
        ProxyCommand::Disable => set_proxy_enabled(app_type, false),
        ProxyCommand::Config {
            listen_address,
            listen_port,
        } => configure_proxy(app_type, listen_address, listen_port),
        ProxyCommand::Serve {
            listen_address,
            listen_port,
            takeovers,
        } => serve_proxy(listen_address, listen_port, takeovers),
    }
}

fn get_state() -> Result<AppState, AppError> {
    AppState::try_new()
}

fn create_runtime() -> Result<tokio::runtime::Runtime, AppError> {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| {
            AppError::Message(crate::t!(
                format!("failed to create async runtime: {e}"),
                format!("创建异步运行时失败：{e}")
            ))
        })
}

fn show_proxy() -> Result<(), AppError> {
    let state = get_state()?;
    let runtime = create_runtime()?;
    let config = runtime.block_on(state.proxy_service.get_config())?;
    let status = runtime.block_on(state.proxy_service.get_status());
    let app_ports = load_proxy_app_ports(&state)?;
    let takeovers = runtime
        .block_on(state.proxy_service.get_takeover_status())
        .map_err(AppError::Message)?;

    println!("{}", highlight(crate::t!("Local Proxy", "本地代理")));
    for line in build_proxy_overview_lines(&state, &config, &status, &app_ports, &takeovers) {
        println!("{line}");
    }

    Ok(())
}

fn set_proxy_enabled(app_type: AppType, enabled: bool) -> Result<(), AppError> {
    if !matches!(
        app_type,
        AppType::Claude | AppType::Codex | AppType::Gemini | AppType::GrokBuild | AppType::Agy
    ) {
        return Err(AppError::InvalidInput(crate::t!(
            format!("proxy takeover is not supported for {}", app_type.as_str()),
            format!("{} 不支持代理接管", app_type.as_str())
        )));
    }
    let state = get_state()?;
    let runtime = create_runtime()?;
    runtime
        .block_on(
            state
                .proxy_service
                .set_managed_session_for_app(app_type.as_str(), enabled),
        )
        .map_err(AppError::Message)?;

    println!(
        "{}",
        success(&format!(
            "{} {}: {}",
            crate::t!("Proxy route", "代理路由"),
            app_type.as_str(),
            if enabled {
                crate::t!("enabled", "开启")
            } else {
                crate::t!("disabled", "关闭")
            }
        ))
    );

    Ok(())
}

fn configure_proxy(
    app_type: AppType,
    listen_address: Option<String>,
    listen_port: Option<u16>,
) -> Result<(), AppError> {
    if listen_address.is_none() && listen_port.is_none() {
        return show_proxy();
    }
    let listen_address = listen_address.map(|address| address.trim().to_string());
    if let Some(address) = &listen_address {
        validate_proxy_listen_address(address)?;
    }
    if let Some(port) = listen_port {
        validate_proxy_listen_port(port)?;
    }
    if listen_port.is_some()
        && !matches!(
            app_type,
            AppType::Claude | AppType::Codex | AppType::Gemini | AppType::GrokBuild | AppType::Agy
        )
    {
        return Err(AppError::InvalidInput(crate::t!(
            format!("proxy takeover is not supported for {}", app_type.as_str()),
            format!("{} 不支持代理接管", app_type.as_str())
        )));
    }
    let state = get_state()?;
    let runtime = create_runtime()?;
    let status = runtime.block_on(state.proxy_service.get_status());
    if listen_address.is_some() && status.running {
        return Err(AppError::Message(
            crate::t!(
                "stop the proxy before changing its listen address",
                "请先停止代理，再更改监听地址"
            )
            .to_string(),
        ));
    }
    let app_running = status
        .active_workers
        .iter()
        .any(|worker| worker.app_type == app_type.as_str());
    if listen_port.is_some() && app_running {
        return Err(AppError::Message(crate::t!(
            format!(
                "stop the {} proxy route before changing its listen port",
                app_type.as_str()
            ),
            format!("请先停止 {} 代理路由，再更改监听端口", app_type.as_str())
        )));
    }

    if let Some(address) = listen_address {
        let mut config = runtime.block_on(state.proxy_service.get_config())?;
        config.listen_address = address.clone();
        runtime.block_on(state.proxy_service.update_config(&config))?;
        println!(
            "{}",
            success(&format!(
                "{}: {}",
                crate::t!("Proxy listen address", "代理监听地址"),
                address
            ))
        );
        if !proxy_listen_address_is_local(&address) {
            println!("{}", warning(&proxy_lan_exposure_warning(&address)));
        }
    }

    if let Some(port) = listen_port {
        state
            .db
            .set_app_proxy_preferred_port(app_type.as_str(), port)?;
        println!(
            "{}",
            success(&format!(
                "{} {}: {}",
                crate::t!("Proxy listen port", "代理监听端口"),
                app_type.as_str(),
                port
            ))
        );
    }
    Ok(())
}

fn serve_proxy(
    listen_address: Option<String>,
    listen_port: Option<u16>,
    takeovers: Vec<AppType>,
) -> Result<(), AppError> {
    let state = get_state()?;
    let runtime = create_runtime()?;

    runtime.block_on(async move {
        let service = state.proxy_service.clone();
        if !takeovers.is_empty() {
            let status = service.get_status().await;
            if status.running && !status.active_workers.is_empty() {
                return Err(AppError::Message(
                    crate::t!("cannot run foreground proxy takeover while a daemon-managed proxy session is active; disable daemon-managed proxy routes first", "守护进程托管的代理会话运行时，不能在前台启动代理接管；请先禁用托管代理路由")
                        .to_string(),
                ));
            }
        }
        let base_config = service.get_config().await?;
        let effective_config = apply_overrides(&base_config, listen_address, listen_port)?;
        if !proxy_listen_address_is_local(&effective_config.listen_address) {
            eprintln!(
                "{}",
                warning(&proxy_lan_exposure_warning(&effective_config.listen_address))
            );
        }

        let result = async {
            let server_info = service
                .start_with_runtime_config(effective_config)
                .await
                .map_err(AppError::Message)?;
            #[cfg(unix)]
            let outbound_proxy_reload_task =
                spawn_outbound_proxy_reload_listener(state.db.clone())?;

            let announced_to_daemon = {
                #[cfg(unix)]
                {
                    match announce_to_daemon_if_managed(&server_info) {
                        Ok(announced) => announced,
                        Err(err) => {
                            let _ = service.stop_with_restore().await;
                            return Err(AppError::Message(err));
                        }
                    }
                }
                #[cfg(not(unix))]
                {
                    false
                }
            };

            if let Err(err) = apply_takeovers(&service, &takeovers).await {
                let _ = service.stop_with_restore().await;
                return Err(AppError::Message(err));
            }

            if !announced_to_daemon {
                if let Err(err) = service.publish_runtime_session_if_needed(&server_info) {
                    let _ = service.stop_with_restore().await;
                    return Err(AppError::Message(err));
                }
            }
            crate::services::state_coordination::clear_restore_mutation_guard_bypass_env();
            let session_sync_task =
                crate::services::session_usage::spawn_periodic_session_usage_sync(
                    state.db.clone(),
                    "foreground-proxy",
                );
            let usage_maintenance_task = crate::database::Database::spawn_periodic_usage_maintenance(
                state.db.clone(),
                "foreground-proxy",
            );

            println!("{}", highlight(crate::t!("Local Proxy Running", "本地代理已启动")));
            println!(
                "{}",
                success(&format!(
                    "{} http://{}:{}",
                    crate::t!("Listening on", "监听地址"),
                    server_info.address,
                    server_info.port
                ))
            );
            println!(
                "{}",
                info(crate::t!(
                    "Claude: /v1/messages · Codex: /v1/chat/completions + /v1/responses · Gemini: /v1beta/*",
                    "Claude: /v1/messages · Codex: /v1/chat/completions + /v1/responses · Gemini: /v1beta/*"
                ))
            );
            if !takeovers.is_empty() {
                println!(
                    "{}",
                    success(&format!(
                        "{} {}",
                        crate::t!("Manual takeover enabled for:", "已为以下应用开启手动接管："),
                        takeovers
                            .iter()
                            .map(AppType::as_str)
                            .collect::<Vec<_>>()
                            .join(", ")
                    ))
                );
            }
            for line in build_auto_failover_status_lines(&state) {
                println!("{}", info(&line));
            }
            println!(
                "{}",
                info(crate::t!(
                    "Press Ctrl-C to stop the proxy.",
                    "按 Ctrl-C 停止代理。"
                ))
            );

            tokio::signal::ctrl_c()
                .await
                .map_err(|e| AppError::Message(crate::t!(format!("failed to listen for Ctrl-C: {e}"), format!("监听 Ctrl-C 失败：{e}"))))?;
            session_sync_task.abort();
            usage_maintenance_task.abort();
            #[cfg(unix)]
            outbound_proxy_reload_task.abort();

            service
                .stop_with_restore()
                .await
                .map_err(AppError::Message)?;
            println!(
                "{}",
                success(crate::t!("✓ Proxy stopped.", "✓ 代理已停止。"))
            );

            Ok(())
        }
        .await;

        result
    })
}

#[cfg(unix)]
fn spawn_outbound_proxy_reload_listener(
    db: std::sync::Arc<crate::Database>,
) -> Result<tokio::task::JoinHandle<()>, AppError> {
    use tokio::signal::unix::{signal, SignalKind};

    // SIGWINCH is ignored by default, so an older adopted worker that does not
    // install this listener will not be terminated by a reload notification.
    let mut reload_signal = signal(SignalKind::window_change()).map_err(|error| {
        AppError::Message(crate::t!(
            format!("failed to listen for SIGWINCH: {error}"),
            format!("监听 SIGWINCH 失败：{error}")
        ))
    })?;
    Ok(tokio::spawn(async move {
        while reload_signal.recv().await.is_some() {
            match db.get_global_proxy_url() {
                Ok(url) => {
                    if let Err(error) = crate::proxy::http_client::apply_proxy(url.as_deref()) {
                        log::error!(
                            "{}",
                            crate::t!(
                                format!("[GlobalProxy] Worker reload failed: {error}"),
                                format!("[GlobalProxy] 工作进程重新加载失败：{error}")
                            )
                        );
                    }
                }
                Err(error) => {
                    log::error!(
                        "{}",
                        crate::t!(
                            format!(
                                "[GlobalProxy] Worker failed to read saved configuration: {error}"
                            ),
                            format!("[GlobalProxy] 工作进程读取已保存配置失败：{error}")
                        )
                    );
                }
            }
        }
    }))
}

#[cfg(unix)]
fn announce_to_daemon_if_managed(
    info: &crate::proxy::types::ProxyServerInfo,
) -> Result<bool, String> {
    let Some(socket_os) = std::env::var_os(DAEMON_SOCKET_ENV) else {
        return Ok(false);
    };
    let socket_path = std::path::PathBuf::from(socket_os);
    let session_token = std::env::var(SESSION_TOKEN_ENV).map_err(|_| {
        crate::t!(
            "missing CC_SWITCH_TUI_PROXY_SESSION_TOKEN env from daemon",
            "缺少守护进程提供的 CC_SWITCH_TUI_PROXY_SESSION_TOKEN 环境变量"
        )
        .to_string()
    })?;
    let request = DaemonRequest::WorkerHello {
        pid: std::process::id(),
        address: info.address.clone(),
        port: info.port,
        session_token,
    };
    let response = daemon_client::round_trip(&socket_path, &request).map_err(|err| {
        crate::t!(
            format!("worker hello to daemon failed: {err}"),
            format!("工作进程向守护进程发送握手失败：{err}")
        )
    })?;
    match response {
        DaemonResponse::Ok => Ok(true),
        DaemonResponse::Error { message } => Err(crate::t!(
            format!("daemon rejected worker hello: {message}"),
            format!("守护进程拒绝工作进程握手：{message}")
        )),
        other => Err(crate::t!(
            format!("daemon returned unexpected response to worker hello: {other:?}"),
            format!("守护进程对工作进程握手返回意外响应：{other:?}")
        )),
    }
}

async fn apply_takeovers(
    service: &crate::ProxyService,
    takeovers: &[AppType],
) -> Result<(), String> {
    for app in takeovers {
        match app {
            AppType::Claude
            | AppType::Codex
            | AppType::Gemini
            | AppType::GrokBuild
            | AppType::Agy => {
                service.set_takeover_for_app(app.as_str(), true).await?;
            }
            _ => {
                return Err(crate::t!(
                    format!("proxy takeover is not supported for {}", app.as_str()),
                    format!("{} 不支持代理接管", app.as_str())
                ));
            }
        }
    }

    Ok(())
}

fn apply_overrides(
    original: &ProxyConfig,
    listen_address: Option<String>,
    listen_port: Option<u16>,
) -> Result<ProxyConfig, AppError> {
    let mut config = original.clone();
    if let Some(address) = listen_address {
        config.listen_address = address;
    }
    if let Some(port) = listen_port {
        config.listen_port = port;
    }
    Ok(config)
}

fn load_proxy_app_ports(state: &AppState) -> Result<Vec<(AppType, u16)>, AppError> {
    AppType::all()
        .filter(AppType::supports_failover)
        .map(|app| {
            state
                .db
                .get_app_proxy_preferred_port(app.as_str())
                .map(|port| (app, port))
        })
        .collect()
}

fn takeover_routes(
    takeovers: &crate::proxy::types::ProxyTakeoverStatus,
) -> [(AppType, &'static str, bool); 5] {
    [
        (AppType::Claude, "Claude", takeovers.claude),
        (AppType::Codex, "Codex", takeovers.codex),
        (AppType::Gemini, "Gemini", takeovers.gemini),
        (AppType::GrokBuild, "Grok Build", takeovers.grokbuild),
        (AppType::Agy, "Antigravity", takeovers.agy),
    ]
}

fn build_proxy_route_lines(
    config: &ProxyConfig,
    status: &crate::ProxyStatus,
    app_ports: &[(AppType, u16)],
    takeovers: &crate::proxy::types::ProxyTakeoverStatus,
) -> Vec<String> {
    takeover_routes(takeovers)
        .into_iter()
        .map(|(app, label, enabled)| {
            let configured_port =
                app_configured_port(app_ports, &app).unwrap_or(config.listen_port);
            let worker = status
                .active_workers
                .iter()
                .find(|worker| worker.app_type == app.as_str());
            let state = if enabled {
                crate::t!("enabled", "开启")
            } else {
                crate::t!("disabled", "关闭")
            };

            match worker {
                Some(worker) => format!(
                    "- {label}: {state}, {} {}, {} {}:{}{}",
                    crate::t!("configured", "配置"),
                    configured_port,
                    crate::t!("running", "运行"),
                    worker.address,
                    worker.port,
                    worker
                        .pid
                        .map(|pid| format!(" pid={pid}"))
                        .unwrap_or_default()
                ),
                None => format!(
                    "- {label}: {state}, {} {}",
                    crate::t!("configured", "配置"),
                    configured_port
                ),
            }
        })
        .collect()
}

fn app_configured_port(app_ports: &[(AppType, u16)], app: &AppType) -> Option<u16> {
    app_ports
        .iter()
        .find(|(candidate, _)| candidate == app)
        .map(|(_, port)| *port)
}

fn build_proxy_overview_lines(
    state: &AppState,
    config: &ProxyConfig,
    status: &crate::ProxyStatus,
    app_ports: &[(AppType, u16)],
    takeovers: &crate::proxy::types::ProxyTakeoverStatus,
) -> Vec<String> {
    let current_providers = AppType::all()
        .filter(|app| !matches!(app, AppType::Pi))
        .map(|app| {
            let current = state
                .db
                .get_current_provider(app.as_str())
                .unwrap_or(None)
                .filter(|id| !id.trim().is_empty())
                .unwrap_or_else(|| crate::t!("(not set)", "（未设置）").to_string());
            format!("- {}: {}", app.as_str(), current)
        })
        .collect::<Vec<_>>();

    let listen_host = if status.running && !status.address.is_empty() {
        status.address.as_str()
    } else {
        config.listen_address.as_str()
    };
    let route_lines = build_proxy_route_lines(config, status, app_ports, takeovers);

    let mut lines = vec![
        format!(
            "{}: {}",
            crate::t!("Running", "运行中"),
            if status.running {
                crate::t!("yes", "是")
            } else {
                crate::t!("no", "否")
            }
        ),
        format!(
            "{}: {}",
            crate::t!("Active routes", "活动路由"),
            takeover_routes(takeovers)
                .into_iter()
                .map(|(_, label, enabled)| {
                    let state = if enabled {
                        crate::t!("on", "开启")
                    } else {
                        crate::t!("off", "关闭")
                    };
                    format!("{label}={state}")
                })
                .collect::<Vec<_>>()
                .join(", ")
        ),
        format!(
            "{}: {}",
            crate::t!("Listen address", "监听地址"),
            listen_host
        ),
        crate::t!(
            "Mode: local proxy (manual takeover and automatic failover follow app settings)",
            "模式：本地代理（手动接管和自动故障转移遵循各应用配置）"
        )
        .to_string(),
        format!(
            "{}: {}",
            crate::t!("Retries", "重试次数"),
            config.max_retries
        ),
        format!(
            "{}: {}",
            crate::t!("Logging", "日志"),
            if config.enable_logging {
                crate::t!("enabled", "开启")
            } else {
                crate::t!("disabled", "关闭")
            }
        ),
        format!(
            "{}: {}s / {}s / {}s",
            crate::t!(
                "Timeouts (first-byte / idle / non-stream)",
                "超时（首字 / 空闲 / 非流式）"
            ),
            config.streaming_first_byte_timeout,
            config.streaming_idle_timeout,
            config.non_streaming_timeout
        ),
        String::new(),
        crate::t!("Proxy app routes:", "代理应用路由：").to_string(),
    ];
    lines.extend(route_lines);
    lines.extend([
        String::new(),
        crate::t!("Auto failover:", "自动故障转移：").to_string(),
    ]);
    lines.extend(build_auto_failover_status_lines(state));
    lines.extend([
        String::new(),
        crate::t!("Current providers:", "当前供应商：").to_string(),
    ]);
    lines.extend(current_providers);
    lines.extend([
        String::new(),
        crate::t!("Routes:", "路由：").to_string(),
        "- Claude: /v1/messages, /claude/v1/messages".to_string(),
        "- Codex: /chat/completions, /v1/chat/completions, /responses, /v1/responses".to_string(),
        "- Gemini: /v1beta/*, /gemini/v1beta/*".to_string(),
        "- Grok Build: /grokbuild/v1/responses, /grokbuild/v1/responses/compact".to_string(),
        "- Antigravity: /agy/v1/*, /agy/v1beta/*".to_string(),
        String::new(),
        crate::t!(
            "Issue #49 manual Claude setup:",
            "Issue #49 的 Claude 手动接线："
        )
        .to_string(),
        format!(
            "- ANTHROPIC_BASE_URL=http://{}:{}",
            listen_host,
            app_configured_port(app_ports, &AppType::Claude).unwrap_or(config.listen_port)
        ),
        "- ANTHROPIC_AUTH_TOKEN=proxy-placeholder".to_string(),
        crate::t!(
            "- Keep the real upstream base URL and API key in the selected Claude provider inside cc-switch-tui.",
            "- 真实上游 base URL 和 API key 仍保存在 cc-switch-tui 里选中的 Claude provider 中。"
        )
        .to_string(),
        String::new(),
        crate::t!(
            "Manual takeover is controlled with --takeover; automatic failover uses each app's proxy settings and failover queue.",
            "手动接管通过 --takeover 控制；自动故障转移使用各应用的代理配置和故障转移队列。"
        )
        .to_string(),
        String::new(),
        format!(
            "{}: cc-switch-tui proxy serve --listen-address {} --listen-port {}",
            crate::t!("Debug command", "调试命令"),
            config.listen_address,
            config.listen_port
        ),
        format!(
            "{}: cc-switch-tui proxy serve --takeover claude",
            crate::t!("Takeover command", "接管命令")
        ),
    ]);

    lines
}

fn build_auto_failover_status_lines(state: &AppState) -> Vec<String> {
    AppType::all()
        .filter(AppType::supports_failover)
        .map(|app| {
            let label = crate::services::visible_apps::app_display_name(&app);
            let (_, auto_failover_enabled) = state.db.get_proxy_flags_sync(app.as_str());
            format!(
                "- {}: {}",
                label,
                if auto_failover_enabled {
                    crate::t!("auto failover on", "自动故障转移开启")
                } else {
                    crate::t!("auto failover off", "自动故障转移关闭")
                }
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, RwLock};

    use crate::{
        proxy::types::{ActiveWorker, ProxyStatus, ProxyTakeoverStatus},
        Database, MultiAppConfig, ProxyService,
    };

    use super::{apply_overrides, build_proxy_overview_lines, load_proxy_app_ports};
    use crate::cli::proxy_settings::validate_proxy_listen_port;

    #[test]
    fn cli_proxy_listen_port_validation_rejects_reserved_ports() {
        let error =
            validate_proxy_listen_port(0).expect_err("port 0 should not be accepted from CLI");

        assert!(error.to_string().contains("1024"));
    }

    #[test]
    fn apply_overrides_allows_ephemeral_listen_port_for_foreground_serve() {
        let config = crate::ProxyConfig::default();
        let updated = apply_overrides(&config, None, Some(0))
            .expect("foreground serve should allow an ephemeral port");

        assert_eq!(updated.listen_port, 0);
    }

    #[test]
    fn apply_overrides_accepts_user_listen_port_range() {
        let config = crate::ProxyConfig::default();
        let updated = apply_overrides(&config, None, Some(1024)).expect("1024 is allowed");

        assert_eq!(updated.listen_port, 1024);
    }

    #[test]
    fn proxy_overview_lines_include_runtime_status_and_takeover_state() {
        let db = Arc::new(Database::memory().expect("create database"));
        let state = crate::AppState {
            db: db.clone(),
            config: RwLock::new(MultiAppConfig::default()),
            proxy_service: ProxyService::new(db.clone()),
        };
        let config = crate::ProxyConfig {
            listen_port: 15821,
            ..Default::default()
        };
        db.set_proxy_flags_sync("claude", true, false)
            .expect("enable claude proxy route");
        db.set_app_proxy_preferred_port("codex", 15822)
            .expect("save codex preferred proxy port");
        db.set_proxy_flags_sync("gemini", true, false)
            .expect("enable gemini proxy route");
        db.set_app_proxy_preferred_port("gemini", 15823)
            .expect("save gemini preferred proxy port");
        let app_ports = load_proxy_app_ports(&state).expect("load app proxy ports");
        let status = ProxyStatus {
            running: true,
            address: "127.0.0.1".to_string(),
            port: 24567,
            active_workers: vec![
                ActiveWorker {
                    app_type: "claude".to_string(),
                    address: "127.0.0.1".to_string(),
                    port: 15821,
                    pid: Some(1001),
                    started_at: None,
                },
                ActiveWorker {
                    app_type: "gemini".to_string(),
                    address: "127.0.0.1".to_string(),
                    port: 15823,
                    pid: Some(1003),
                    started_at: None,
                },
            ],
            ..Default::default()
        };
        let takeover = ProxyTakeoverStatus {
            agy: false,
            claude: true,
            codex: false,
            gemini: true,
            grokbuild: false,
        };

        let lines = build_proxy_overview_lines(&state, &config, &status, &app_ports, &takeover);
        let output = lines.join("\n");

        assert!(
            output.contains("Running: yes") || output.contains("运行中: 是"),
            "proxy show output should include foreground runtime status"
        );
        assert!(
            output.contains("Listen address: 127.0.0.1")
                || output.contains("监听地址: 127.0.0.1"),
            "proxy show output should show the active runtime listen address separately from app ports"
        );
        assert!(
            output.contains("Claude: enabled, configured 15821, running 127.0.0.1:15821 pid=1001")
                || output.contains("Claude: 开启, 配置 15821, 运行 127.0.0.1:15821 pid=1001"),
            "proxy show output should include Claude configured and runtime ports"
        );
        assert!(
            output.contains("Codex: disabled, configured 15822")
                || output.contains("Codex: 关闭, 配置 15822"),
            "proxy show output should include Codex configured port even when stopped"
        );
        assert!(
            output.contains("Gemini: enabled, configured 15823, running 127.0.0.1:15823 pid=1003")
                || output.contains("Gemini: 开启, 配置 15823, 运行 127.0.0.1:15823 pid=1003"),
            "proxy show output should include Gemini configured and runtime ports"
        );
        assert!(
            output.contains("Active routes: Claude=on, Codex=off, Gemini=on")
                || output.contains("活动路由: Claude=开启, Codex=关闭, Gemini=开启"),
            "proxy show output should summarize app-specific active routes"
        );
        assert!(
            !output.contains("Listen: 127.0.0.1:24567")
                && !output.contains("监听: 127.0.0.1:24567"),
            "proxy show output should not collapse per-app ports into one listen line"
        );
        assert!(
            !output.contains("Enabled:") && !output.contains("启用状态:"),
            "proxy show output should not present proxy state as a single global enabled flag"
        );
    }

    #[test]
    fn health_proxy_summary_covers_all_takeovers_and_failover() {
        let db = Arc::new(Database::memory().unwrap());
        let state = crate::AppState {
            db: db.clone(),
            config: RwLock::new(MultiAppConfig::default()),
            proxy_service: ProxyService::new(db),
        };
        let ports = load_proxy_app_ports(&state).unwrap();
        let takeover = ProxyTakeoverStatus {
            agy: true,
            ..Default::default()
        };
        let output = build_proxy_overview_lines(
            &state,
            &Default::default(),
            &Default::default(),
            &ports,
            &takeover,
        )
        .join("\n");
        assert!(output.contains("Antigravity=on") || output.contains("Antigravity=开启"));
        assert!(ports.iter().any(|(app, _)| app.as_str() == "agy"));
        for name in ["Antigravity", "Grok Build"] {
            assert!(super::build_auto_failover_status_lines(&state)
                .iter()
                .any(|line| line.contains(name)));
        }
    }

    #[test]
    fn proxy_overview_lines_report_configured_auto_failover_state() {
        let db = Arc::new(Database::memory().expect("create database"));
        let provider = crate::Provider::with_id(
            "codex-p1".to_string(),
            "Codex P1".to_string(),
            serde_json::json!({}),
            None,
        );
        db.save_provider("codex", &provider)
            .expect("save codex failover provider");
        db.add_to_failover_queue("codex", &provider.id)
            .expect("queue codex failover provider");
        db.set_proxy_flags_sync("codex", true, true)
            .expect("enable codex auto failover");
        let state = crate::AppState {
            db: db.clone(),
            config: RwLock::new(MultiAppConfig::default()),
            proxy_service: ProxyService::new(db.clone()),
        };
        let config = crate::ProxyConfig::default();
        let status = ProxyStatus::default();
        let takeover = ProxyTakeoverStatus::default();
        let app_ports = load_proxy_app_ports(&state).expect("load app proxy ports");

        let lines = build_proxy_overview_lines(&state, &config, &status, &app_ports, &takeover);
        let output = lines.join("\n");

        assert!(
            output.contains("Codex: auto failover on")
                || output.contains("Codex: 自动故障转移开启"),
            "proxy show output should reflect app-specific auto failover settings"
        );
        assert!(
            !output.contains("automatic failover disabled"),
            "proxy show output should not hard-code automatic failover as disabled"
        );
    }
}
