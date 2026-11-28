use sone_services::lyrics::{format_lrc, parse_lrc, Lyrics};
use sone_store::StoredLyrics;

pub fn make_stored(lyrics: &Lyrics) -> StoredLyrics {
    StoredLyrics {
        provider: lyrics.provider.clone(),
        text: lyrics.text.clone(),
        synced_text: lyrics.is_synced().then(|| format_lrc(&lyrics.lines)),
        is_right_to_left: lyrics.is_right_to_left,
    }
}

pub fn read_stored(stored: StoredLyrics) -> Lyrics {
    Lyrics {
        provider: stored.provider,
        text: stored.text,
        lines: stored
            .synced_text
            .as_deref()
            .map(parse_lrc)
            .unwrap_or_default(),
        is_right_to_left: stored.is_right_to_left,
    }
}

#[cfg(test)]
mod tests {
    use sone_services::lyrics::{LrcLine, Lyrics};
    use sone_store::StoredLyrics;

    use super::{make_stored, read_stored};

    #[test]
    fn lyrics_survive_the_trip_through_storage() {
        let lyrics = Lyrics {
            provider: Some("LRCLIB".into()),
            text: Some("one\ntwo".into()),
            lines: vec![LrcLine {
                time_secs: 1.5,
                text: "one".into(),
            }],
            is_right_to_left: true,
        };
        assert_eq!(read_stored(make_stored(&lyrics)), lyrics);
    }

    #[test]
    fn unsynced_lyrics_store_no_synced_text_and_nothing_stores_empty() {
        let plain = Lyrics {
            text: Some("words".into()),
            ..Lyrics::default()
        };
        assert_eq!(make_stored(&plain).synced_text, None);
        assert!(make_stored(&Lyrics::default()).is_empty());
        assert_eq!(read_stored(StoredLyrics::default()), Lyrics::default());
    }
}
