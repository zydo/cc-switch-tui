//! Waits on async work from synchronous code (CLI commands, TUI actions).
//!
//! Work that reaches Tokio (`spawn_blocking`, timers, network) needs a Tokio
//! runtime; `futures::executor::block_on` has none and panics there.

use std::future::Future;

/// Runs `future` to completion on a Tokio runtime: the current multi-thread
/// runtime when there is one, else a runtime made for this call. Inside a
/// current-thread runtime, which cannot block, the future runs on a plain
/// executor as before.
pub(crate) fn run_async<F: Future>(future: F) -> F::Output {
    match tokio::runtime::Handle::try_current() {
        Ok(handle) => match handle.runtime_flavor() {
            tokio::runtime::RuntimeFlavor::MultiThread => {
                tokio::task::block_in_place(|| handle.block_on(future))
            }
            _ => futures::executor::block_on(future),
        },
        Err(_) => tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("build a Tokio runtime")
            .block_on(future),
    }
}

#[cfg(test)]
mod tests {
    use super::run_async;

    async fn needs_tokio() -> u32 {
        tokio::task::spawn_blocking(|| 7).await.expect("join")
    }

    #[test]
    fn runs_tokio_work_without_a_runtime() {
        assert_eq!(run_async(needs_tokio()), 7);
    }

    #[test]
    fn runs_tokio_work_inside_a_multi_thread_runtime() {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        assert_eq!(runtime.block_on(async { run_async(needs_tokio()) }), 7);
    }
}
