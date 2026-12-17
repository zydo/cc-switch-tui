//! Refuses requests that a web page makes, so an open browser tab cannot
//! spend the keys and sign-ins the proxy adds to whatever reaches it.
//!
//! Three checks, on every route:
//! - A request carrying `Origin` comes from a page (browsers send it on
//!   cross-origin and non-GET requests; agents never do).
//! - A request carrying `Sec-Fetch-Site`, `Sec-Fetch-Mode` or
//!   `Sec-Fetch-Dest` comes from a browser. Those headers are on image,
//!   script and navigation requests that omit `Origin`. Agents do not send
//!   them.
//! - A request from this machine must name the proxy by a local name in
//!   `Host`. A page that rebinds its own domain to 127.0.0.1 (DNS
//!   rebinding) is same-origin to itself and keeps its domain in `Host`.
//!   Peers on other machines reach a LAN listener under whatever names that
//!   network uses, so their `Host` is not checked.

use axum::{
    extract::{ConnectInfo, Request},
    http::{header, HeaderMap, StatusCode},
    middleware::Next,
    response::{IntoResponse, Response},
    Json,
};
use serde_json::json;
use std::net::{IpAddr, SocketAddr};

/// The two ends of an accepted connection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PeerAddrs {
    pub remote: SocketAddr,
    pub local: Option<SocketAddr>,
}

impl axum::extract::connect_info::Connected<axum::serve::IncomingStream<'_>> for PeerAddrs {
    fn connect_info(stream: axum::serve::IncomingStream<'_>) -> Self {
        Self {
            remote: stream.remote_addr(),
            local: stream.local_addr().ok(),
        }
    }
}

impl PeerAddrs {
    /// The peer runs on this machine: it connects from loopback, or from the
    /// address it connected to.
    pub fn is_same_host(&self) -> bool {
        let remote = self.remote.ip().to_canonical();
        remote.is_loopback()
            || self
                .local
                .is_some_and(|local| local.ip().to_canonical() == remote)
    }
}

pub async fn guard(request: Request, next: Next) -> Response {
    let peer = request
        .extensions()
        .get::<ConnectInfo<PeerAddrs>>()
        .map(|info| info.0);
    match check(request.headers(), peer) {
        Ok(()) => next.run(request).await,
        Err(reason) => {
            log::warn!(
                "[Proxy] refused {} {}: {reason}",
                request.method(),
                request.uri().path()
            );
            (
                StatusCode::FORBIDDEN,
                Json(json!({
                    "error": {
                        "type": "forbidden",
                        "message": format!("cc-switch-tui local proxy: {reason}"),
                    }
                })),
            )
                .into_response()
        }
    }
}

fn check(headers: &HeaderMap, peer: Option<PeerAddrs>) -> Result<(), &'static str> {
    if headers.contains_key(header::ORIGIN) || browser_fetch_metadata(headers) {
        return Err("requests from web pages are refused");
    }
    if peer.is_some_and(|peer| peer.is_same_host()) {
        if let Some(host) = headers.get(header::HOST) {
            let name = host.to_str().ok().and_then(host_name);
            if !name.is_some_and(|name| is_local_name(&name)) {
                return Err("the Host header does not name this machine");
            }
        }
    }
    Ok(())
}

/// Browsers attach at least one of these on fetches, including a same-origin
/// GET that has no `Origin`.
fn browser_fetch_metadata(headers: &HeaderMap) -> bool {
    ["sec-fetch-site", "sec-fetch-mode", "sec-fetch-dest"]
        .iter()
        .any(|name| headers.contains_key(*name))
}

/// The host of a `Host` value: lowercased, without port, brackets or a
/// trailing dot.
fn host_name(value: &str) -> Option<String> {
    let authority: axum::http::uri::Authority = value.trim().parse().ok()?;
    let host = authority
        .host()
        .trim_matches(['[', ']'])
        .trim_end_matches('.');
    (!host.is_empty()).then(|| host.to_ascii_lowercase())
}

/// Names a rebinding page cannot use: IP literals (rebinding needs a
/// domain), `localhost`, and the reserved `.localhost`, `.local` and
/// `.internal` names (Docker's `host.docker.internal`, mDNS host names).
fn is_local_name(host: &str) -> bool {
    host.parse::<IpAddr>().is_ok()
        || host == "localhost"
        || [".localhost", ".local", ".internal"]
            .iter()
            .any(|suffix| host.ends_with(suffix))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn headers(pairs: &[(&'static str, &str)]) -> HeaderMap {
        let mut map = HeaderMap::new();
        for (name, value) in pairs {
            map.insert(*name, value.parse().unwrap());
        }
        map
    }

    fn peer(remote: &str, local: &str) -> Option<PeerAddrs> {
        Some(PeerAddrs {
            remote: remote.parse().unwrap(),
            local: Some(local.parse().unwrap()),
        })
    }

    #[test]
    fn agent_requests_pass() {
        let loopback = peer("127.0.0.1:50000", "127.0.0.1:15821");
        for host in [
            "127.0.0.1:15821",
            "localhost:15821",
            "[::1]:15821",
            "LOCALHOST.:15821",
            "host.docker.internal:15821",
            "my-mac.local:15821",
            "app.localhost:15821",
        ] {
            assert_eq!(
                check(&headers(&[("host", host)]), loopback),
                Ok(()),
                "{host}"
            );
        }
        assert_eq!(check(&HeaderMap::new(), loopback), Ok(()));
    }

    #[test]
    fn browser_fetch_metadata_is_refused_without_origin() {
        let loopback = peer("127.0.0.1:50000", "127.0.0.1:15821");
        for name in ["sec-fetch-site", "sec-fetch-mode", "sec-fetch-dest"] {
            let h = headers(&[("host", "127.0.0.1:15821"), (name, "same-origin")]);
            assert!(check(&h, loopback).is_err(), "{name}");
        }
    }

    #[test]
    fn any_origin_is_refused() {
        for origin in ["https://evil.example", "null", "http://127.0.0.1:15821"] {
            let h = headers(&[("host", "127.0.0.1:15821"), ("origin", origin)]);
            assert!(check(&h, peer("127.0.0.1:50000", "127.0.0.1:15821")).is_err());
            assert!(check(&h, peer("192.168.1.42:50000", "192.168.1.5:15821")).is_err());
            assert!(check(&h, None).is_err());
        }
    }

    #[test]
    fn rebinding_names_from_this_machine_are_refused() {
        let rebind = headers(&[("host", "rebind.evil.example:15821")]);
        for same_host in [
            peer("127.0.0.1:50000", "127.0.0.1:15821"),
            peer("[::1]:50000", "[::1]:15821"),
            peer("[::ffff:127.0.0.1]:50000", "[::]:15821"),
            peer("192.168.1.5:50000", "192.168.1.5:15821"),
            peer("[::ffff:192.168.1.5]:50000", "[::ffff:192.168.1.5]:15821"),
        ] {
            assert!(check(&rebind, same_host).is_err(), "{same_host:?}");
        }
        for host in ["evil.example.", "localhost.evil.example"] {
            let h = headers(&[("host", host)]);
            assert!(check(&h, peer("127.0.0.1:50000", "127.0.0.1:15821")).is_err());
        }
    }

    #[test]
    fn other_machines_may_use_any_host_name() {
        let h = headers(&[("host", "devbox.corp.example:15821")]);
        assert_eq!(
            check(&h, peer("192.168.1.42:50000", "192.168.1.5:15821")),
            Ok(())
        );
        assert_eq!(
            check(
                &h,
                peer("[::ffff:192.168.1.42]:50000", "[::ffff:192.168.1.5]:15821")
            ),
            Ok(())
        );
    }
}
