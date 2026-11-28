const LOOPBACK_HOSTS: [&str; 3] = ["127.0.0.1", "localhost", "[::1]"];

pub(super) fn is_token_match(token: &str, candidate: &str) -> bool {
    let (token, candidate) = (token.as_bytes(), candidate.as_bytes());
    if token.len() != candidate.len() {
        return false;
    }
    let difference = token
        .iter()
        .zip(candidate)
        .fold(0u8, |difference, (left, right)| difference | (left ^ right));
    std::hint::black_box(difference) == 0
}

pub(super) fn is_host_allowed(host: Option<&str>, port: u16) -> bool {
    let Some(host) = host else {
        return false;
    };
    let host = host.to_ascii_lowercase();
    [format!("127.0.0.1:{port}"), format!("localhost:{port}")].contains(&host)
}

pub(super) fn is_origin_allowed(origin: Option<&str>) -> bool {
    let Some(origin) = origin else {
        return true;
    };
    let authority = origin
        .strip_prefix("http://")
        .or_else(|| origin.strip_prefix("https://"));
    let Some(authority) = authority.filter(|authority| !authority.contains('/')) else {
        return false;
    };
    let host = match authority.rsplit_once(':') {
        Some((host, port)) if port.parse::<u16>().is_ok() => host,
        _ => authority,
    };
    LOOPBACK_HOSTS.contains(&host.to_ascii_lowercase().as_str())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_token_matches_only_itself() {
        let token = "0123456789abcdef0123456789abcdef";
        assert!(is_token_match(token, token));
        assert!(!is_token_match(token, "0123456789abcdef0123456789abcdee"));
        assert!(!is_token_match(token, "0123456789abcdef"));
        assert!(!is_token_match(token, ""));
    }

    #[test]
    fn only_loopback_names_with_the_server_port_pass_as_host() {
        let cases = [
            (Some("127.0.0.1:5577"), true),
            (Some("LOCALHOST:5577"), true),
            (Some("localhost:5578"), false),
            (Some("127.0.0.1"), false),
            (Some("evil.example:5577"), false),
            (Some("sone.localhost:5577"), false),
            (None, false),
        ];
        for (host, is_allowed) in cases {
            assert_eq!(is_host_allowed(host, 5577), is_allowed, "{host:?}");
        }
    }

    #[test]
    fn only_loopback_origins_pass() {
        let cases = [
            (None, true),
            (Some("http://localhost:6274"), true),
            (Some("http://127.0.0.1"), true),
            (Some("https://[::1]:8443"), true),
            (Some("http://[::1]"), true),
            (Some("https://evil.example"), false),
            (Some("http://localhost.evil.example"), false),
            (Some("http://user@localhost"), false),
            (Some("http://localhost/path"), false),
            (Some("null"), false),
            (Some("file://"), false),
            (Some(""), false),
        ];
        for (origin, is_allowed) in cases {
            assert_eq!(is_origin_allowed(origin), is_allowed, "{origin:?}");
        }
    }
}
