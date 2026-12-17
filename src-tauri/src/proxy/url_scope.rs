//! Keeps a catch-all upstream URL on the provider's configured base.
//!
//! Gemini and Antigravity append the client path to that base. The URL parser
//! resolves `..` and `%2e%2e`, so a joined string can leave the base path and
//! carry the stored key to another path on the same host. Callers check the
//! joined URL and do not send the request when it escapes.

use url::Url;

use super::error::ProxyError;

pub(crate) fn scope_upstream_url(base_url: &str, built_url: &str) -> Result<String, ProxyError> {
    let base = parse_http_url(base_url)?;
    let built = parse_http_url(built_url)?;
    if !same_origin(&base, &built) || !path_is_under(base.path(), built.path()) {
        return Err(ProxyError::InvalidRequest(
            "request path escapes the provider base URL".to_string(),
        ));
    }
    Ok(built_url.to_string())
}

fn parse_http_url(value: &str) -> Result<Url, ProxyError> {
    let url = Url::parse(value).map_err(|_| {
        ProxyError::InvalidRequest("provider URL is not an absolute http(s) URL".to_string())
    })?;
    if url.scheme() != "http" && url.scheme() != "https" {
        return Err(ProxyError::InvalidRequest(
            "provider URL is not an absolute http(s) URL".to_string(),
        ));
    }
    Ok(url)
}

fn same_origin(base: &Url, built: &Url) -> bool {
    base.scheme() == built.scheme()
        && base.host() == built.host()
        && base.port_or_known_default() == built.port_or_known_default()
}

/// `built` is the base path itself or a path beneath it. `/v1beta` does not
/// contain `/v1beta2`.
fn path_is_under(base_path: &str, built_path: &str) -> bool {
    let base = base_path.trim_end_matches('/');
    if base.is_empty() {
        return built_path.starts_with('/');
    }
    built_path == base || built_path.starts_with(&format!("{base}/"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dot_segments_cannot_leave_the_provider_base() {
        let base = "https://generativelanguage.googleapis.com/v1beta";
        for built in [
            format!("{base}/../v1/models"),
            format!("{base}/%2e%2e/v1/models"),
            format!("{base}/models/%2e%2e/%2e%2e/private"),
            format!(r"{base}/..\admin"),
            "https://evil.example/v1/models".to_string(),
        ] {
            assert!(
                scope_upstream_url(base, &built).is_err(),
                "{built} should be refused"
            );
        }
        let ok = format!("{base}/models/gemini-2.0-flash:generateContent?alt=sse");
        assert_eq!(scope_upstream_url(base, &ok).unwrap(), ok);
    }

    #[test]
    fn an_origin_only_base_may_use_any_path_on_that_host() {
        let base = "https://api.example";
        let built = "https://api.example/v1/chat/completions";
        assert!(scope_upstream_url(base, built).is_ok());
    }
}
