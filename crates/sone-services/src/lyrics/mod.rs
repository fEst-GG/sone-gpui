mod chain;
mod lrc;
mod lrclib;
mod matching;
#[cfg(test)]
mod tests;

use std::fmt;

use async_trait::async_trait;

pub use chain::LyricsChain;
pub use lrc::{find_active_line, format_lrc, parse_lrc, LrcLine};
pub use lrclib::LrclibProvider;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Lyrics {
    pub provider: Option<String>,
    pub text: Option<String>,
    pub lines: Vec<LrcLine>,
    pub is_right_to_left: bool,
}

impl Lyrics {
    pub fn is_empty(&self) -> bool {
        self.lines.is_empty() && self.text.as_deref().is_none_or(str::is_empty)
    }

    pub fn is_synced(&self) -> bool {
        !self.lines.is_empty()
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct TrackQuery {
    pub track_id: u64,
    pub title: String,
    pub artist: String,
    pub album: Option<String>,
    pub duration_secs: u32,
    pub isrc: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LyricsError(pub String);

impl fmt::Display for LyricsError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.0)
    }
}

impl std::error::Error for LyricsError {}

#[async_trait]
pub trait LyricsProvider: Send + Sync {
    fn name(&self) -> &str;

    async fn fetch(&self, query: &TrackQuery) -> Result<Option<Lyrics>, LyricsError>;
}
