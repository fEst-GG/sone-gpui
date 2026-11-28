mod chain;
mod credits;
mod http;
mod lrc;
mod lrclib;
mod matching;
mod netease;
#[cfg(test)]
mod tests;
mod yrc;

use std::fmt;

use async_trait::async_trait;

pub use chain::{LyricsChain, LyricsOutcome};
pub use lrc::{find_active_line, find_active_word, format_lrc, parse_lrc, LrcLine, LrcWord};
pub use lrclib::LrclibProvider;
pub use netease::NeteaseProvider;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ProviderGroup {
    #[default]
    Official,
    Extra,
    Unofficial,
}

impl ProviderGroup {
    pub fn bit(self) -> u8 {
        match self {
            Self::Official => 1,
            Self::Extra => 2,
            Self::Unofficial => 4,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct LyricsSources {
    pub uses_extras: bool,
    pub uses_unofficial: bool,
}

impl LyricsSources {
    pub fn allows(self, group: ProviderGroup) -> bool {
        match group {
            ProviderGroup::Official => true,
            ProviderGroup::Extra => self.uses_extras,
            ProviderGroup::Unofficial => self.uses_unofficial,
        }
    }

    pub fn mask(self) -> u8 {
        [
            ProviderGroup::Official,
            ProviderGroup::Extra,
            ProviderGroup::Unofficial,
        ]
        .into_iter()
        .filter(|group| self.allows(*group))
        .fold(0, |mask, group| mask | group.bit())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum LyricsQuality {
    Plain,
    Line,
    Word,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Lyrics {
    pub provider: Option<String>,
    pub group: ProviderGroup,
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

    pub fn quality(&self) -> Option<LyricsQuality> {
        if self.lines.iter().any(|line| !line.words.is_empty()) {
            return Some(LyricsQuality::Word);
        }
        if self.is_synced() {
            return Some(LyricsQuality::Line);
        }
        (!self.is_empty()).then_some(LyricsQuality::Plain)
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

    fn group(&self) -> ProviderGroup;

    async fn fetch(&self, query: &TrackQuery) -> Result<Option<Lyrics>, LyricsError>;
}
