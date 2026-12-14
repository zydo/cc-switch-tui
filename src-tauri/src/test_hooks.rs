//! Test-only seams for driving the proxy against local mock upstreams.
//!
//! Compiled only with the `test-hooks` feature, which this crate's own test
//! builds enable through a self dev-dependency. Release builds never contain it.
//!
//! - Upstream rewrites redirect hardcoded subscription origins (ChatGPT Codex,
//!   xAI, GitHub Copilot) to a mock server at the single forwarding send site.
//! - OAuth token overrides stand in for managed-account token resolution, so
//!   tests never reach a real token endpoint.
//! - The daemon's card worker is not started unless a test asks for it, so
//!   tests that show subscription cards never spawn a daemon.

use std::sync::{Mutex, MutexGuard};

/// Managed OAuth credential families the forwarder resolves per request.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OAuthKind {
    Codex,
    Xai,
    Copilot,
}

#[derive(Default)]
struct Hooks {
    rewrites: Vec<(String, String)>,
    tokens: Vec<(OAuthKind, String, Option<String>)>,
    /// What the last card-worker sync asked for, when tests allow none.
    card_worker_requests: Vec<bool>,
}

static HOOKS: Mutex<Hooks> = Mutex::new(Hooks {
    rewrites: Vec::new(),
    tokens: Vec::new(),
    card_worker_requests: Vec::new(),
});

fn hooks() -> MutexGuard<'static, Hooks> {
    HOOKS
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// Send requests whose URL starts with `from` to `to` instead, keeping the rest.
pub fn set_upstream_rewrite(from: &str, to: &str) {
    let mut hooks = hooks();
    hooks.rewrites.retain(|(prefix, _)| prefix != from);
    hooks.rewrites.push((from.to_string(), to.to_string()));
}

/// Use `token` (and, for Codex, the ChatGPT `workspace`) for `kind`.
pub fn set_oauth_token(kind: OAuthKind, token: &str, workspace: Option<&str>) {
    let mut hooks = hooks();
    hooks.tokens.retain(|(existing, _, _)| *existing != kind);
    hooks
        .tokens
        .push((kind, token.to_string(), workspace.map(str::to_string)));
}

/// Clear every rewrite and token override.
pub fn reset() {
    *hooks() = Hooks::default();
}

pub(crate) fn rewrite_upstream_url(url: String) -> String {
    let hooks = hooks();
    for (from, to) in &hooks.rewrites {
        if let Some(rest) = url.strip_prefix(from.as_str()) {
            return format!("{to}{rest}");
        }
    }
    url
}

pub(crate) fn oauth_token(kind: OAuthKind) -> Option<(String, Option<String>)> {
    hooks()
        .tokens
        .iter()
        .find(|(existing, _, _)| *existing == kind)
        .map(|(_, token, workspace)| (token.clone(), workspace.clone()))
}

/// Record a card-worker request instead of reaching a daemon.
pub(crate) fn record_card_worker_request(wanted: bool) {
    hooks().card_worker_requests.push(wanted);
}

/// The card-worker requests made since the last [`reset`], oldest first.
pub fn card_worker_requests() -> Vec<bool> {
    hooks().card_worker_requests.clone()
}
