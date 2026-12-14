use crate::error::AppError;

pub(crate) const MIN_PROXY_LISTEN_PORT: u16 = 1024;
pub(crate) const MAX_PROXY_LISTEN_PORT: u16 = u16::MAX;

pub(crate) fn is_valid_proxy_listen_address(value: &str) -> bool {
    if value.is_empty() {
        return false;
    }
    if matches!(value, "localhost" | "0.0.0.0") {
        return true;
    }

    let parts = value.split('.').collect::<Vec<_>>();
    if parts.len() != 4 {
        return false;
    }

    parts
        .iter()
        .all(|part| !part.is_empty() && part.parse::<u8>().is_ok())
}

/// Whether only this machine can reach a proxy listening on `address`.
pub(crate) fn proxy_listen_address_is_local(address: &str) -> bool {
    let address = address.trim();
    address.eq_ignore_ascii_case("localhost")
        || address
            .parse::<std::net::IpAddr>()
            .is_ok_and(|ip| ip.is_loopback())
}

/// The proxy injects the stored keys and sign-ins into whatever reaches it,
/// so a non-local listen address shares them with the network.
pub(crate) fn proxy_lan_exposure_warning(address: &str) -> String {
    crate::t!(
        format!(
            "Listening on {address}: other devices that can reach this machine can use your providers and signed-in subscriptions through the proxy, without a key. Use 127.0.0.1 unless you mean to share them."
        ),
        format!(
            "监听 {address}：能访问这台机器的其他设备无需密钥即可通过代理使用你的供应商和已登录的订阅。除非有意共享，请使用 127.0.0.1。"
        )
    )
    .into()
}

pub(crate) fn validate_proxy_listen_address(address: &str) -> Result<(), AppError> {
    if is_valid_proxy_listen_address(address) {
        return Ok(());
    }

    Err(AppError::InvalidInput(
        "proxy listen address must be localhost, 0.0.0.0, or an IPv4 address".to_string(),
    ))
}

pub(crate) fn validate_proxy_listen_port(port: u16) -> Result<(), AppError> {
    if (MIN_PROXY_LISTEN_PORT..=MAX_PROXY_LISTEN_PORT).contains(&port) {
        return Ok(());
    }

    Err(AppError::InvalidInput(format!(
        "proxy listen port must be between {MIN_PROXY_LISTEN_PORT} and {MAX_PROXY_LISTEN_PORT}"
    )))
}

#[cfg(test)]
mod tests {
    use super::is_valid_proxy_listen_address;

    #[test]
    fn proxy_listen_address_validation_matches_tui_rules() {
        for value in ["localhost", "0.0.0.0", "127.0.0.1", "192.168.1.20"] {
            assert!(
                is_valid_proxy_listen_address(value),
                "{value} should be valid"
            );
        }

        for value in ["", "127.0.0", "127.0.0.999", "example.com", "::1"] {
            assert!(
                !is_valid_proxy_listen_address(value),
                "{value} should be invalid"
            );
        }
    }
}

#[cfg(test)]
mod exposure_tests {
    use super::proxy_listen_address_is_local;

    #[test]
    fn only_loopback_addresses_are_local() {
        for local in ["127.0.0.1", "127.0.0.2", "localhost", " LOCALHOST "] {
            assert!(proxy_listen_address_is_local(local), "{local}");
        }
        for shared in ["0.0.0.0", "192.168.1.10", "10.0.0.1"] {
            assert!(!proxy_listen_address_is_local(shared), "{shared}");
        }
    }
}
