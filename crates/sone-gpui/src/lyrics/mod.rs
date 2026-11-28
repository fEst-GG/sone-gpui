mod clock;
mod offline_sync;
mod request;
mod stored;
#[cfg(test)]
pub(crate) mod test_support;
mod tidal;
mod words;
mod wrap;

pub use clock::PositionClock;
pub use offline_sync::{start_offline_lyrics_sync, sync_offline_lyrics};
pub use request::{read_cached_lyrics, request_lyrics, LyricsUpdate};
pub use sone_services::lyrics::{
    find_active_line, find_active_word, LrcLine, Lyrics, LyricsQuality,
};
pub use tidal::TidalLyricsProvider;
pub use words::{read_word_progress, split_rows, WordPiece, WordProgress};
pub use wrap::wrap_rows;
