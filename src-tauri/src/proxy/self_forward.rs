//! Refuses an upstream URL that points back at this proxy's own listener.
//!
//! A provider whose base URL names the proxy itself (easy to do by copying
//! an app's live config into a provider) would send every request back in,
//! where it is routed to the same provider again: an endless loop that
//! holds connections until the client gives up.

use super::error::ProxyError;
use std::net::{IpAddr, SocketAddr};
use std::sync::RwLock;

static LISTENER: RwLock<Option<SocketAddr>> = RwLock::new(None);

/// Records the address this process's proxy listens on.
pub fn set_listener(addr: SocketAddr) {
    if let Ok(mut listener) = LISTENER.write() {
        *listener = Some(addr);
    }
}

fn listener() -> Option<SocketAddr> {
    LISTENER.read().ok().and_then(|listener| *listener)
}

pub async fn refuse_self_forwarding(target: &str) -> Result<(), ProxyError> {
    let Some(listener) = listener() else {
        return Ok(());
    };
    if targets_listener(target, listener).await {
        // The URL is left out: provider paths and queries can carry keys.
        return Err(ProxyError::ConfigError(
            "The provider's URL points at cc-switch-tui's own proxy. Set it to the real upstream service."
                .to_string(),
        ));
    }
    Ok(())
}

async fn targets_listener(target: &str, listener: SocketAddr) -> bool {
    let Ok(url) = url::Url::parse(target) else {
        return false;
    };
    if url.port_or_known_default() != Some(listener.port()) {
        return false;
    }
    match url.host() {
        Some(url::Host::Ipv4(ip)) => reaches(ip.into(), listener.ip()),
        Some(url::Host::Ipv6(ip)) => reaches(ip.into(), listener.ip()),
        Some(url::Host::Domain(host)) => tokio::net::lookup_host((host, listener.port()))
            .await
            .is_ok_and(|mut addrs| addrs.any(|addr| reaches(addr.ip(), listener.ip()))),
        None => false,
    }
}

/// A connection to `target` would reach a listener bound to `listener`.
fn reaches(target: IpAddr, listener: IpAddr) -> bool {
    let target = target.to_canonical();
    let listener = listener.to_canonical();
    if target == listener {
        return true;
    }
    if listener.is_loopback() {
        return target.is_loopback();
    }
    if listener.is_unspecified() {
        return target.is_loopback() || target.is_unspecified() || is_own_address(target);
    }
    false
}

/// `ip` is this machine's address on the network it routes through.
fn is_own_address(ip: IpAddr) -> bool {
    let probe = if ip.is_ipv4() {
        ("0.0.0.0:0", "192.0.2.1:9")
    } else {
        ("[::]:0", "[2001:db8::1]:9")
    };
    std::net::UdpSocket::bind(probe.0)
        .and_then(|socket| {
            socket.connect(probe.1)?;
            socket.local_addr()
        })
        .is_ok_and(|local| local.ip().to_canonical() == ip)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn addr(value: &str) -> SocketAddr {
        value.parse().unwrap()
    }

    #[tokio::test]
    async fn urls_naming_the_listener_are_refused() {
        let loopback = addr("127.0.0.1:15821");
        for url in [
            "http://127.0.0.1:15821",
            "http://127.0.0.1:15821/v1",
            "http://localhost:15821/v1/messages",
            "http://[::1]:15821",
        ] {
            assert!(targets_listener(url, loopback).await, "{url}");
        }
        let all = addr("0.0.0.0:15821");
        for url in ["http://127.0.0.1:15821", "http://0.0.0.0:15821/v1"] {
            assert!(targets_listener(url, all).await, "{url}");
        }
    }

    #[tokio::test]
    async fn other_ports_and_hosts_pass() {
        let loopback = addr("127.0.0.1:15821");
        for url in [
            "http://127.0.0.1:15822/v1",
            "https://api.example.com/v1",
            "http://192.0.2.10:15821/v1",
            "not a url",
        ] {
            assert!(!targets_listener(url, loopback).await, "{url}");
        }
        assert!(!targets_listener("http://127.0.0.1:15821", addr("192.168.1.5:15821")).await);
    }
}
