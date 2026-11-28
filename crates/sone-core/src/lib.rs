pub mod crypto;
pub mod error;
pub mod percent;
pub mod sealed_file;
pub mod sub_status;
pub mod theme_file;
pub mod theme_watch;

pub use error::{describe_json_error, ErrorKind, SoneError};

use std::time::{SystemTime, UNIX_EPOCH};

pub fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

pub fn truncate(text: &str, max_bytes: usize) -> &str {
    let end = (0..=max_bytes.min(text.len()))
        .rfind(|index| text.is_char_boundary(*index))
        .unwrap_or(0);
    &text[..end]
}

#[cfg(test)]
mod tests {
    use super::truncate;

    #[test]
    fn text_is_cut_before_a_character_the_limit_would_split() {
        assert_eq!(truncate("Плейлист", 5), "Пл");
        assert_eq!(truncate("Плейлист", 4), "Пл");
        assert_eq!(truncate("Плейлист", 100), "Плейлист");
        assert_eq!(truncate("П", 1), "");
        assert_eq!(truncate("", 0), "");
    }
}
