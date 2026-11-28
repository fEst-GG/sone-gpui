use sone_services::overlay::parse_host;

pub(super) const MIN_PORT: u16 = 1024;

pub(super) fn check_host(text: &str) -> Result<String, &'static str> {
    let host = text.trim();
    if host.is_empty() {
        return Err("Host cannot be empty");
    }
    match parse_host(host) {
        Some(_) => Ok(host.to_string()),
        None => Err("Invalid host address"),
    }
}

pub(super) fn check_port(text: &str) -> Result<u16, &'static str> {
    match text.trim().parse::<u16>() {
        Ok(port) if port >= MIN_PORT => Ok(port),
        _ => Err("Port must be between 1024 and 65535"),
    }
}
