use std::path::PathBuf;

use clap::Subcommand;

use crate::cli::ui::{highlight, info, success, warning};
use crate::daemon;
use crate::daemon::ipc::client;
use crate::daemon::ipc::protocol::{Request, Response};
use crate::error::AppError;

#[cfg(target_vendor = "apple")]
extern "C" {
    #[cfg_attr(target_arch = "aarch64", link_name = "daemon")]
    #[cfg_attr(not(target_arch = "aarch64"), link_name = "daemon$1050")]
    fn apple_daemon(nochdir: libc::c_int, noclose: libc::c_int) -> libc::c_int;
}

#[derive(Subcommand, Debug, Clone)]
pub enum DaemonCommand {
    /// Start the supervisor daemon. Without --detach, runs in the foreground
    /// (useful for debugging or running under systemd / launchd).
    #[command(about = crate::t!("Start the supervisor daemon. Without --detach, runs in the foreground\n(useful for debugging or running under systemd / launchd).", "启动监督守护进程。未指定 --detach 时在前台运行\n（适用于调试或在 systemd / launchd 下运行）。"), long_about = crate::t!("Start the supervisor daemon. Without --detach, runs in the foreground\n(useful for debugging or running under systemd / launchd).", "启动监督守护进程。未指定 --detach 时在前台运行\n（适用于调试或在 systemd / launchd 下运行）。"))]
    Start {
        /// Detach from the terminal (double-fork) and write the pidfile.
        #[arg(help = crate::t!("Detach from the terminal (double-fork) and write the pidfile.", "脱离终端（双重 fork）并写入进程 ID 文件。"), long_help = crate::t!("Detach from the terminal (double-fork) and write the pidfile.", "脱离终端（双重 fork）并写入进程 ID 文件。"))]
        #[arg(long)]
        detach: bool,
    },
    /// Tell the running daemon to stop the worker (if any) and exit.
    #[command(about = crate::t!("Tell the running daemon to stop the worker (if any) and exit.", "通知运行中的守护进程停止工作进程（若存在）并退出。"), long_about = crate::t!("Tell the running daemon to stop the worker (if any) and exit.", "通知运行中的守护进程停止工作进程（若存在）并退出。"))]
    Stop,
    /// Print daemon status (running, worker pid, restart count).
    #[command(about = crate::t!("Print daemon status (running, worker pid, restart count).", "显示守护进程状态（运行状态、工作进程 ID、重启次数）。"), long_about = crate::t!("Print daemon status (running, worker pid, restart count).", "显示守护进程状态（运行状态、工作进程 ID、重启次数）。"))]
    Status,
    /// Show the path to the daemon log file.
    #[command(about = crate::t!("Show the path to the daemon log file.", "显示守护进程日志文件路径。"), long_about = crate::t!("Show the path to the daemon log file.", "显示守护进程日志文件路径。"))]
    Logs,
}

pub fn execute(cmd: DaemonCommand) -> Result<(), AppError> {
    match cmd {
        DaemonCommand::Start { detach } => start_daemon(detach),
        DaemonCommand::Stop => stop_daemon(),
        DaemonCommand::Status => status_daemon(),
        DaemonCommand::Logs => show_log_path(),
    }
}

fn start_daemon(detach: bool) -> Result<(), AppError> {
    if detach {
        detach_into_background()?;
    }

    let binary_path = current_executable()?;
    let Some(pidfile) = daemon::acquire_lifetime_pidfile().map_err(AppError::Message)? else {
        return Ok(());
    };
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .map_err(|err| {
            AppError::Message(crate::t!(
                format!("build daemon runtime failed: {err}"),
                format!("创建守护进程运行时失败：{err}")
            ))
        })?;
    let result = runtime.block_on(daemon::run(binary_path, &pidfile));
    // `Runtime::drop` waits for spawn_blocking session-import tasks. Release
    // daemon.pid only afterwards so schema migration can trust the lease.
    drop(runtime);
    drop(pidfile);
    result.map_err(AppError::Message)
}

fn stop_daemon() -> Result<(), AppError> {
    let socket = daemon::paths::socket_path();
    let response = client::round_trip(&socket, &Request::Shutdown).map_err(|err| {
        AppError::Message(crate::t!(
            format!("send shutdown to daemon: {err}"),
            format!("向守护进程发送停止请求失败：{err}")
        ))
    })?;
    match response {
        Response::Ok => {
            println!(
                "{}",
                success(crate::t!("daemon shutdown signalled", "已通知守护进程停止"))
            );
            Ok(())
        }
        Response::Error { message } => Err(AppError::Message(message)),
        other => Err(AppError::Message(crate::t!(
            format!("unexpected response from daemon: {other:?}"),
            format!("守护进程返回意外响应：{other:?}")
        ))),
    }
}

fn status_daemon() -> Result<(), AppError> {
    let socket = daemon::paths::socket_path();
    let response = match client::round_trip(&socket, &Request::Status) {
        Ok(r) => r,
        Err(err) => {
            println!(
                "{}",
                warning(&crate::t!(
                    format!("daemon not reachable: {err}"),
                    format!("无法连接守护进程：{err}")
                ))
            );
            return Ok(());
        }
    };
    match response {
        Response::Status {
            running,
            address,
            port,
            worker_pid,
            takeovers,
            restart_count,
            last_restart_at,
            workers,
        } => {
            println!(
                "{}",
                highlight(crate::t!("cc-switch-tui daemon", "cc-switch-tui 守护进程"))
            );
            println!(
                "{}",
                crate::t!(
                    format!(
                        "  worker:        {}",
                        if running {
                            crate::t!(
                                format!(
                                    "running at {address}:{port} (pid {})",
                                    worker_pid.unwrap_or(0)
                                ),
                                format!(
                                    "运行于 {address}:{port}（进程 ID {}）",
                                    worker_pid.unwrap_or(0)
                                )
                            )
                        } else {
                            crate::t!("not running", "未运行").to_string()
                        }
                    ),
                    format!(
                        "  工作进程：    {}",
                        if running {
                            crate::t!(
                                format!(
                                    "running at {address}:{port} (pid {})",
                                    worker_pid.unwrap_or(0)
                                ),
                                format!(
                                    "运行于 {address}:{port}（进程 ID {}）",
                                    worker_pid.unwrap_or(0)
                                )
                            )
                        } else {
                            crate::t!("not running", "未运行").to_string()
                        }
                    )
                )
            );
            for worker in &workers {
                println!(
                    "{}",
                    crate::t!(
                        format!(
                            "  worker[{}]:   {}:{} (pid {})",
                            worker.app_type,
                            worker.address,
                            worker.port,
                            worker.pid.unwrap_or(0)
                        ),
                        format!(
                            "  工作进程[{}]：{}:{}（进程 ID {}）",
                            worker.app_type,
                            worker.address,
                            worker.port,
                            worker.pid.unwrap_or(0)
                        )
                    )
                );
            }
            println!(
                "{}",
                crate::t!(
                    format!(
                        "  takeovers:     claude={}, codex={}, gemini={}, grokbuild={}, agy={}",
                        crate::t!(
                            if takeovers.claude { "yes" } else { "no" },
                            if takeovers.claude { "是" } else { "否" }
                        ),
                        crate::t!(
                            if takeovers.codex { "yes" } else { "no" },
                            if takeovers.codex { "是" } else { "否" }
                        ),
                        crate::t!(
                            if takeovers.gemini { "yes" } else { "no" },
                            if takeovers.gemini { "是" } else { "否" }
                        ),
                        crate::t!(
                            if takeovers.grokbuild { "yes" } else { "no" },
                            if takeovers.grokbuild { "是" } else { "否" }
                        ),
                        crate::t!(
                            if takeovers.agy { "yes" } else { "no" },
                            if takeovers.agy { "是" } else { "否" }
                        )
                    ),
                    format!(
                        "  接管状态：    claude={}, codex={}, gemini={}, grokbuild={}, agy={}",
                        crate::t!(
                            if takeovers.claude { "yes" } else { "no" },
                            if takeovers.claude { "是" } else { "否" }
                        ),
                        crate::t!(
                            if takeovers.codex { "yes" } else { "no" },
                            if takeovers.codex { "是" } else { "否" }
                        ),
                        crate::t!(
                            if takeovers.gemini { "yes" } else { "no" },
                            if takeovers.gemini { "是" } else { "否" }
                        ),
                        crate::t!(
                            if takeovers.grokbuild { "yes" } else { "no" },
                            if takeovers.grokbuild { "是" } else { "否" }
                        ),
                        crate::t!(
                            if takeovers.agy { "yes" } else { "no" },
                            if takeovers.agy { "是" } else { "否" }
                        )
                    )
                )
            );
            println!(
                "{}",
                crate::t!(
                    format!("  restart count: {restart_count}"),
                    format!("  重启次数：    {restart_count}")
                )
            );
            if let Some(at) = last_restart_at {
                println!(
                    "{}",
                    crate::t!(
                        format!("  last restart:  {at}"),
                        format!("  上次重启：    {at}")
                    )
                );
            }
            Ok(())
        }
        Response::Error { message } => Err(AppError::Message(message)),
        other => Err(AppError::Message(crate::t!(
            format!("unexpected response from daemon: {other:?}"),
            format!("守护进程返回意外响应：{other:?}")
        ))),
    }
}

fn show_log_path() -> Result<(), AppError> {
    let path = daemon::paths::log_path();
    println!("{}", info(&path.display().to_string()));
    Ok(())
}

fn current_executable() -> Result<PathBuf, AppError> {
    if let Some(path) = std::env::var_os("CARGO_BIN_EXE_cc-switch-tui") {
        return Ok(PathBuf::from(path));
    }
    std::env::current_exe().map_err(|err| {
        AppError::Message(crate::t!(
            format!("resolve daemon executable: {err}"),
            format!("解析守护进程可执行文件失败：{err}")
        ))
    })
}

#[cfg(unix)]
fn detach_into_background() -> Result<(), AppError> {
    // Daemonize via the platform C library. nochdir=1 keeps cwd, noclose=0 redirects
    // stdio to /dev/null so the daemon doesn't keep the parent terminal open.
    #[cfg(target_vendor = "apple")]
    let rc = unsafe { apple_daemon(1, 0) };
    #[cfg(not(target_vendor = "apple"))]
    #[allow(deprecated)]
    let rc = unsafe { libc::daemon(1, 0) };
    if rc != 0 {
        let err = std::io::Error::last_os_error();
        return Err(AppError::Message(crate::t!(
            format!("daemonize failed: {err}"),
            format!("启动后台守护进程失败：{err}")
        )));
    }
    Ok(())
}

#[cfg(not(unix))]
fn detach_into_background() -> Result<(), AppError> {
    Err(AppError::Message(
        crate::t!(
            "--detach is only supported on unix targets",
            "--detach 仅支持 Unix 平台"
        )
        .to_string(),
    ))
}
