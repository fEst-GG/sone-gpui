use super::parse_track_id;

#[test]
fn a_track_path_yields_its_id_and_anything_else_none() {
    assert_eq!(parse_track_id("/org/mpris/MediaPlayer2/Track/42"), Some(42));
    for path in [
        "/org/mpris/MediaPlayer2/TrackList/NoTrack",
        "/org/mpris/MediaPlayer2/Track/",
        "/org/mpris/MediaPlayer2/Track/abc",
        "/org/other/Track/42",
    ] {
        assert_eq!(parse_track_id(path), None, "{path}");
    }
}
