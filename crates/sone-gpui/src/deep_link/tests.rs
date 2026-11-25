use super::{find_in_args, DeepLink};

#[test]
fn a_tidal_url_names_one_item() {
    let parse = |url| DeepLink::parse(url);

    assert_eq!(parse("tidal://track/12"), Some(DeepLink::Track(12)));
    assert_eq!(parse("tidal://album/34"), Some(DeepLink::Album(34)));
    assert_eq!(parse("tidal://artist/56"), Some(DeepLink::Artist(56)));
    assert_eq!(
        parse("tidal://playlist/ab-cd"),
        Some(DeepLink::Playlist("ab-cd".into()))
    );
    assert_eq!(
        parse("tidal://mix/0123"),
        Some(DeepLink::Mix("0123".into()))
    );
    assert_eq!(parse("tidal://TRACK/12/extra"), Some(DeepLink::Track(12)));
    assert_eq!(parse("tidal:///album//34"), Some(DeepLink::Album(34)));
    assert_eq!(
        parse("tidal://track/12?autoplay=1"),
        Some(DeepLink::Track(12))
    );
    assert_eq!(parse("tidal://album/34#top"), Some(DeepLink::Album(34)));
}

#[test]
fn anything_else_is_not_a_link() {
    for url in [
        "https://tidal.com/track/12",
        "tidal://track",
        "tidal://track/",
        "tidal://track/abc",
        "tidal://video/1",
        "tidal://my-collection/tracks",
        "",
    ] {
        assert_eq!(DeepLink::parse(url), None, "{url}");
    }
}

#[test]
fn the_link_is_the_first_argument_with_the_scheme() {
    let args = |list: &[&str]| list.iter().map(|arg| arg.to_string()).collect::<Vec<_>>();

    assert_eq!(
        find_in_args(args(&["--tv", "tidal://album/1", "tidal://album/2"])),
        Some("tidal://album/1".into())
    );
    assert_eq!(find_in_args(args(&["--tv", "album/1"])), None);
}
