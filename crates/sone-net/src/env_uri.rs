use http::uri::{Authority, Scheme};

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct EnvProxy {
    pub(crate) scheme: String,
    pub(crate) login: Option<String>,
    pub(crate) host: String,
    pub(crate) port: u16,
}

impl EnvProxy {
    pub(crate) fn to_uri(&self) -> String {
        let login = self
            .login
            .as_deref()
            .map(|login| format!("{login}@"))
            .unwrap_or_default();
        format!("{}://{login}{}:{}", self.scheme, self.host, self.port)
    }
}

// A mirror of how reqwest 0.13.5 reads a proxy variable: `parse_env_uri` in
// hyper-util 0.1.21, `client/proxy/matcher.rs`, plus the scheme's default port
// its connector dials (`get_host_port` in `client/legacy/connect/http.rs`). The
// raw value must parse as an `http::Uri` without trimming, carry an authority,
// and name no scheme or one of `http`, `https`, `socks4`, `socks4a`, `socks5`
// and `socks5h`. The SOCKS names compare case-sensitively there, so
// `SOCKS5H://` is dropped while `HTTP://` is kept, and a SOCKS proxy without a
// port is dialed on 80. A port that is no `u16` falls back to the default too.
pub(crate) fn parse_env_proxy(value: &str) -> Option<EnvProxy> {
    let uri = value.parse::<http::Uri>().ok()?;
    let scheme = match uri.scheme() {
        None => "http",
        Some(scheme) if *scheme == Scheme::HTTP => "http",
        Some(scheme) if *scheme == Scheme::HTTPS => "https",
        Some(scheme) if matches!(scheme.as_str(), "socks4" | "socks4a" | "socks5" | "socks5h") => {
            scheme.as_str()
        }
        Some(_) => return None,
    }
    .to_string();
    let authority = uri.authority()?.as_str();
    let (login, location) = match authority.split_once('@') {
        Some((login, location)) => (Some(login), location),
        None => (None, authority),
    };
    let location = location.parse::<Authority>().ok()?;
    let default_port = if scheme == "https" { 443 } else { 80 };
    Some(EnvProxy {
        port: location.port_u16().unwrap_or(default_port),
        host: location.host().to_string(),
        login: login.map(str::to_string),
        scheme,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use hyper_util::client::proxy::matcher::Matcher;

    fn detect(value: &str) -> Option<(String, String, u16)> {
        let matcher = Matcher::builder().http(value.to_string()).build();
        let intercept = matcher.intercept(&"http://origin.example/".parse().unwrap())?;
        let uri = intercept.uri();
        let scheme = uri.scheme_str().unwrap().to_string();
        let default_port = if scheme == "https" { 443 } else { 80 };
        let port = uri.port_u16().unwrap_or(default_port);
        Some((scheme, uri.host().unwrap().to_string(), port))
    }

    #[test]
    fn every_value_is_read_exactly_as_reqwest_detects_it() {
        let values = [
            "proxy.local:8080",
            "127.0.0.1:3128",
            "proxy.local",
            "http://proxy.local",
            "HTTP://Proxy.Local:81",
            "  http://proxy.local:81  ",
            "https://proxy.local",
            "socks5://127.0.0.1",
            "SOCKS5H://127.0.0.1:9",
            "socks4a://proxy.local:1",
            "http://[::1]:3128",
            "http://us%40er:p%3Aw@proxy.local:1",
            "user:secret@proxy.local:8080",
            "http://a@b:pw@proxy.local:1",
            "http://:pw@proxy.local:1",
            "http://user@proxy.local:1",
            "http://proxy.local:/x?y#z",
            "ftp://proxy.local:21",
            "http://:8080",
            "proxy.local:99999",
            "proxy.local:+80",
            "http://pro%78y.local:1",
            "http://a:b:c",
            "pro_xy://h:1",
            "http://[::1",
            "",
            "   ",
        ];
        for value in values {
            let read = parse_env_proxy(value).map(|proxy| (proxy.scheme, proxy.host, proxy.port));
            assert_eq!(read, detect(value), "{value:?}");
        }
    }
}
