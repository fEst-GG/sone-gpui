const URL_END: [char; 8] = [')', '"', '\'', '<', '>', ']', '}', ','];

fn is_url_end(character: char) -> bool {
    character.is_whitespace() || URL_END.contains(&character)
}

pub fn redact_urls(text: &str) -> String {
    let mut output = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(position) = rest.find("://") {
        let (before, after) = rest.split_at(position + 3);
        output.push_str(before);
        let end = after.find(is_url_end).unwrap_or(after.len());
        let (url, tail) = after.split_at(end);
        output.push_str(&redact_url(url));
        rest = tail;
    }
    output.push_str(rest);
    output
}

fn redact_url(url: &str) -> String {
    let (location, has_secret) = match url.find(['?', '#']) {
        Some(position) => (&url[..position], true),
        None => (url, false),
    };
    let host_end = location.find('/').unwrap_or(location.len());
    let location = match location[..host_end].rfind('@') {
        Some(at) => &location[at + 1..],
        None => location,
    };
    match has_secret {
        true => format!("{location}?…"),
        false => location.to_string(),
    }
}
