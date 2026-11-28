use super::super::matching::{clean_title, is_duration_close, pick_best, Candidate};
use super::make_query;

#[test]
fn titles_lose_feature_remaster_and_version_suffixes_only() {
    let cases = [
        ("Song (feat. Someone)", "Song"),
        ("Song [Remastered 2011]", "Song"),
        ("Song - 2011 Remaster", "Song"),
        ("Song - Single Version", "Song"),
        ("Song feat. Someone", "Song"),
        ("Song (with Someone) (Deluxe)", "Song"),
        ("Song (Live)", "Song (Live)"),
        ("Song - Part 2", "Song - Part 2"),
        ("(Remastered)", "(Remastered)"),
        ("Song (Monochrome)", "Song (Monochrome)"),
        ("Song (Dancing with Fire)", "Song (Dancing with Fire)"),
        ("Song (Radio Edit)", "Song"),
        ("  Spaced   Out  ", "Spaced Out"),
    ];
    for (title, expected) in cases {
        assert_eq!(clean_title(title), expected, "{title}");
    }
}

#[test]
fn a_candidate_must_match_title_artist_and_duration_and_a_synced_one_wins() {
    let query = make_query("Song (feat. X)", "The Artist", 200);
    let candidate = |title, artist, duration_secs, is_synced| Candidate {
        title,
        artist,
        duration_secs,
        is_synced,
    };
    let candidates = [
        candidate("Other", "The Artist", 200., true),
        candidate("Song", "Somebody Else", 200., true),
        candidate("Song", "The Artist", 230., true),
        candidate("Song", "The Artist", 199., false),
        candidate("song", "the artist", 202., true),
        candidate("Song - Remastered", "The Artist", 201., true),
    ];
    assert_eq!(pick_best(&query, &candidates), Some(5));
    assert_eq!(pick_best(&query, &candidates[..4]), Some(3));
    assert_eq!(pick_best(&query, &candidates[..3]), None);
}

#[test]
fn the_duration_tolerance_is_three_seconds_and_unknown_durations_match() {
    assert!(is_duration_close(200, 203.));
    assert!(!is_duration_close(200, 203.5));
    assert!(is_duration_close(0, 999.));
}
