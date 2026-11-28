use sone_services::lyrics::{format_lrc, parse_lrc, Lyrics, LyricsSources, ProviderGroup};
use sone_store::StoredLyrics;

pub fn make_stored(lyrics: &Lyrics, asked: LyricsSources) -> StoredLyrics {
    StoredLyrics {
        provider: lyrics.provider.clone(),
        text: lyrics.text.clone(),
        synced_text: lyrics.is_synced().then(|| format_lrc(&lyrics.lines)),
        is_right_to_left: lyrics.is_right_to_left,
        source_bit: lyrics.group.bit(),
        asked_mask: asked.mask(),
    }
}

pub fn read_stored(stored: StoredLyrics) -> Lyrics {
    let group = [ProviderGroup::Extra, ProviderGroup::Unofficial]
        .into_iter()
        .find(|group| group.bit() == stored.source_bit)
        .unwrap_or_default();
    Lyrics {
        provider: stored.provider,
        group,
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
    use sone_services::lyrics::{LrcLine, LrcWord, Lyrics, LyricsSources, ProviderGroup};

    use super::{make_stored, read_stored};

    #[test]
    fn lyrics_survive_the_trip_through_storage_with_words_and_source() {
        let mut line = LrcLine::new(1.5, "one two");
        line.words = vec![
            LrcWord {
                time_secs: 1.5,
                text: "one ".into(),
            },
            LrcWord {
                time_secs: 2.,
                text: "two".into(),
            },
        ];
        let lyrics = Lyrics {
            provider: Some("NetEase".into()),
            group: ProviderGroup::Unofficial,
            text: Some("one\ntwo".into()),
            lines: vec![line],
            is_right_to_left: true,
        };
        let stored = make_stored(&lyrics, LyricsSources::default());
        assert_eq!((stored.source_bit, stored.asked_mask), (4, 1));
        assert_eq!(read_stored(stored), lyrics);
    }

    #[test]
    fn unsynced_lyrics_store_no_synced_text_and_nothing_stores_empty() {
        let plain = Lyrics {
            text: Some("words".into()),
            ..Lyrics::default()
        };
        let all = LyricsSources {
            uses_extras: true,
            uses_unofficial: true,
        };
        assert_eq!(make_stored(&plain, all).synced_text, None);
        assert!(make_stored(&Lyrics::default(), all).is_empty());
        assert_eq!(make_stored(&Lyrics::default(), all).asked_mask, 7);
    }
}
