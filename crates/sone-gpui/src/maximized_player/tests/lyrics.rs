use std::time::Instant;

use fake_tidal::{FakeTidal, Fault};
use gpui_kit::base::Root;
use gpui_kit::{
    div, px, size, AppContext, Context, Entity, IntoElement, ParentElement, Render, Styled,
    TestAppContext, VisualTestContext, Window,
};
use serde_json::json;

use crate::appearance::{apply_theme, DerivedTheme, DEFAULT_THEME};
use crate::artwork::ArtworkCache;
use crate::collection::test_support::{connect_library, serve_next_stream, wait_until};
use crate::maximized_player::lyrics::MaximizedLyrics;
use crate::maximized_player::tiers::Tier;
use crate::now_playing::test_support::{draw, make_tracks};
use crate::pages::test_support::click;
use crate::playback::{PlaybackSource, Player};

const WIDTH: f32 = 1700.;
const HEIGHT: f32 = 900.;

struct Frame {
    lyrics: Entity<MaximizedLyrics>,
    width: f32,
    height: f32,
}

impl Render for Frame {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .w(px(self.width))
            .h(px(self.height))
            .child(self.lyrics.clone())
    }
}

struct Harness {
    lyrics: Entity<MaximizedLyrics>,
    player: Entity<Player>,
    height: f32,
    _server: FakeTidal,
}

fn make_body(lines: &[(f32, &str)], plain: Option<&str>, is_right_to_left: bool) -> String {
    let subtitles: Vec<String> = lines
        .iter()
        .map(|(time, text)| format!("[{:02}:{:05.2}] {text}", (time / 60.) as u32, time % 60.))
        .collect();
    json!({
        "lyricsProvider": "Musixmatch",
        "lyrics": plain,
        "subtitles": (!lines.is_empty()).then(|| subtitles.join("\n")),
        "isRightToLeft": is_right_to_left,
    })
    .to_string()
}

fn open_lyrics(
    cx: &mut TestAppContext,
    body: String,
    prepare: impl FnOnce(&mut TestAppContext, &FakeTidal),
) -> (Harness, &mut VisualTestContext) {
    let server = connect_library(cx, |_| {});
    prepare(cx, &server);
    cx.update(|cx| {
        gpui_kit::init(cx);
        apply_theme(DEFAULT_THEME, cx);
        crate::assets::register_fonts(cx).unwrap();
        cx.set_global(ArtworkCache::default());
    });
    serve_next_stream(&server);
    server.fail_next("GET", "/tracks/1/lyrics", Fault::Status(200, body));
    let (_, events) = tokio::sync::mpsc::unbounded_channel();
    let player = cx.new(|cx| Player::new(events, 1., "LOSSLESS".into(), false, cx));
    let source = PlaybackSource {
        kind: "playlist".into(),
        id: "p".into(),
        name: "Road".into(),
    };
    player.update(cx, |player, cx| {
        player.play_queue(make_tracks(&[1]), 0, source, cx)
    });
    cx.run_until_parked();
    player.update(cx, |player, cx| player.force_position(0., false, cx));
    let (width, height) = Tier::for_width(WIDTH).config().lyrics_size(WIDTH, HEIGHT);
    let view_player = player.clone();
    let mut lyrics = None;
    let (_, cx) = cx.add_window_view(|window, cx| {
        let created = cx.new(|cx| MaximizedLyrics::new(view_player, cx));
        lyrics = Some(created.clone());
        let frame = cx.new(|_| Frame {
            lyrics: created,
            width,
            height,
        });
        Root::new(frame, window, cx)
    });
    cx.simulate_resize(size(px(WIDTH), px(HEIGHT)));
    draw(cx);
    let harness = Harness {
        lyrics: lyrics.unwrap(),
        player,
        height,
        _server: server,
    };
    (harness, cx)
}

fn wait_for_lines(cx: &mut VisualTestContext) {
    wait_until(cx, |cx| {
        draw(cx);
        cx.debug_bounds("max-lyrics-skeleton").is_none()
    });
}

fn play_at(harness: &Harness, position_secs: f32, cx: &mut VisualTestContext) {
    harness.player.update(cx, |player, cx| {
        player.force_position(position_secs, true, cx)
    });
    harness
        .lyrics
        .update(cx, |lyrics, cx| lyrics.tick(Instant::now(), cx));
}

const LINES: [(f32, &str); 3] = [(1., "First line"), (5., "Second line"), (9., "Third line")];

#[gpui_kit::test]
fn a_skeleton_shows_until_the_lyrics_arrive_and_then_lines_and_provider(cx: &mut TestAppContext) {
    let mut held = None;
    let (_harness, cx) = open_lyrics(cx, make_body(&LINES, None, false), |_, server| {
        held = Some(server.hold_next("GET", "/tracks/1/lyrics"));
    });
    draw(cx);
    assert!(cx.debug_bounds("max-lyrics-skeleton").is_some());
    assert!(cx.debug_bounds("max-lyrics-row-0-0").is_none());

    held.unwrap().release();
    wait_for_lines(cx);
    assert!(cx.debug_bounds("max-lyrics-row-0-0").is_some());
    assert!(cx.debug_bounds("max-lyrics-provider").is_some());
    assert!(cx.debug_bounds("max-lyrics-missing").is_none());
}

#[gpui_kit::test]
fn lyrics_without_synced_lines_show_the_empty_message(cx: &mut TestAppContext) {
    let (_harness, cx) = open_lyrics(cx, make_body(&[], Some("plain text"), false), |_, _| {});
    wait_until(cx, |cx| {
        draw(cx);
        cx.debug_bounds("max-lyrics-missing").is_some()
    });
    assert!(cx.debug_bounds("max-lyrics-row-0-0").is_none());
}

#[gpui_kit::test]
fn a_request_that_fails_offers_a_retry_that_asks_again(cx: &mut TestAppContext) {
    let (harness, cx) = open_lyrics(cx, make_body(&LINES, None, false), |_, server| {
        server.fail_next("GET", "/tracks/1/lyrics", Fault::DropBeforeApply);
    });
    wait_until(cx, |cx| {
        draw(cx);
        cx.debug_bounds("max-lyrics-failed").is_some()
    });
    assert!(cx.debug_bounds("max-lyrics-missing").is_none());
    let requests_before = harness._server.requests_to("GET", "/tracks/1/lyrics").len();

    click(cx, "max-lyrics-retry");
    wait_for_lines(cx);

    let requests_after = harness._server.requests_to("GET", "/tracks/1/lyrics").len();
    assert_eq!(requests_after, requests_before + 1);
    assert!(cx.debug_bounds("max-lyrics-row-0-0").is_some());
    assert!(cx.debug_bounds("max-lyrics-failed").is_none());
}

#[gpui_kit::test]
fn a_definite_empty_answer_has_no_retry(cx: &mut TestAppContext) {
    let (_harness, cx) = open_lyrics(cx, make_body(&[], None, false), |_, _| {});
    wait_until(cx, |cx| {
        draw(cx);
        cx.debug_bounds("max-lyrics-missing").is_some()
    });
    assert!(cx.debug_bounds("max-lyrics-retry").is_none());
    assert!(cx.debug_bounds("max-lyrics-failed").is_none());
}

#[gpui_kit::test]
fn the_active_line_scrolls_to_the_middle_of_the_panel(cx: &mut TestAppContext) {
    let (harness, cx) = open_lyrics(cx, make_body(&LINES, None, false), |_, _| {});
    wait_for_lines(cx);
    play_at(&harness, 5., cx);
    wait_until(cx, |cx| {
        draw(cx);
        let row = cx.debug_bounds("max-lyrics-row-1-0").unwrap();
        (row.center().y - px(harness.height / 2.)).abs() < px(1.)
    });
}

#[gpui_kit::test]
fn lines_are_dimmer_before_and_after_the_active_one_and_the_active_is_full(
    cx: &mut TestAppContext,
) {
    let (harness, cx) = open_lyrics(cx, make_body(&LINES, None, false), |_, _| {});
    wait_for_lines(cx);
    play_at(&harness, 5., cx);
    let theme = cx.update(|_, cx| *DerivedTheme::global(cx));
    let alphas: Vec<f32> = (0..3)
        .map(|index| {
            harness
                .lyrics
                .read_with(cx, |lyrics, _| lyrics.look_of(index, &theme).color.a)
        })
        .collect();
    assert_eq!(alphas, vec![0.3, 1., 0.4]);
}

#[gpui_kit::test]
fn right_to_left_lyrics_are_aligned_to_the_right_edge(cx: &mut TestAppContext) {
    let (_harness, cx) = open_lyrics(cx, make_body(&LINES, None, true), |_, _| {});
    wait_for_lines(cx);
    let (width, _) = Tier::for_width(WIDTH).config().lyrics_size(WIDTH, HEIGHT);
    let row = cx.debug_bounds("max-lyrics-row-0-0").unwrap();
    assert!((row.right() - px(width)).abs() < px(1.));
}

#[gpui_kit::test]
fn the_active_line_shows_its_words_and_the_current_word_follows_the_position(
    cx: &mut TestAppContext,
) {
    let subtitles = "[00:01.00] <00:01.00>one <00:02.00>two\n[00:05.00] <00:05.00>x <00:06.00>y";
    let body = json!({"lyricsProvider": "Musixmatch", "subtitles": subtitles}).to_string();
    let (harness, cx) = open_lyrics(cx, body, |_, _| {});
    wait_for_lines(cx);

    play_at(&harness, 2.5, cx);
    draw(cx);

    assert!(cx.debug_bounds("max-lyrics-word-0-0").is_some());
    assert!(cx.debug_bounds("max-lyrics-word-0-1").is_some());
    assert!(cx.debug_bounds("max-lyrics-word-1-0").is_none());
    let word = harness
        .lyrics
        .read_with(cx, |lyrics, _| lyrics.active_word());
    assert_eq!(word, Some(1));
}

#[gpui_kit::test]
fn a_better_answer_replaces_the_lines_on_screen(cx: &mut TestAppContext) {
    use crate::lyrics::test_support::seed_upgrade_chain;
    use sone_services::lyrics::{LrcLine, LrcWord, Lyrics};

    let mut line = LrcLine::new(1., "one two");
    line.words = vec![
        LrcWord {
            time_secs: 1.,
            text: "one ".into(),
        },
        LrcWord {
            time_secs: 2.,
            text: "two".into(),
        },
    ];
    let words = Lyrics {
        provider: Some("Word Source".into()),
        lines: vec![line],
        ..Lyrics::default()
    };
    let lines = Lyrics {
        provider: Some("Line Source".into()),
        lines: vec![LrcLine::new(1., "one two")],
        ..Lyrics::default()
    };
    let mut gate = None;
    let (harness, cx) = open_lyrics(cx, "{}".into(), |cx, _| {
        gate = Some(cx.update(|cx| seed_upgrade_chain(lines, words, cx)));
    });
    wait_for_lines(cx);
    play_at(&harness, 1.5, cx);
    draw(cx);
    assert!(cx.debug_bounds("max-lyrics-row-0-0").is_some());
    assert!(cx.debug_bounds("max-lyrics-word-0-0").is_none());

    gate.unwrap().notify_one();
    wait_until(cx, |cx| {
        draw(cx);
        cx.debug_bounds("max-lyrics-word-0-0").is_some()
    });

    let active = harness
        .lyrics
        .read_with(cx, |lyrics, _| lyrics.active_line());
    assert_eq!(active, Some(0));
}

#[gpui_kit::test]
fn returning_to_a_track_shows_its_own_cached_lyrics_and_not_the_previous_tracks(
    cx: &mut TestAppContext,
) {
    use crate::lyrics::test_support::seed_per_track_chain;

    let (harness, cx) = open_lyrics(cx, "{}".into(), |cx, _| cx.update(seed_per_track_chain));
    wait_for_lines(cx);
    let read_first_line = |harness: &Harness, cx: &mut VisualTestContext| {
        harness
            .lyrics
            .read_with(cx, |lyrics, _| lyrics.first_line_text())
    };
    assert_eq!(
        read_first_line(&harness, cx).as_deref(),
        Some("lyrics of 1")
    );

    harness.player.update(cx, |player, cx| {
        player.play_track(make_tracks(&[2]).remove(0), cx)
    });
    wait_until(cx, |cx| {
        read_first_line(&harness, cx).as_deref() == Some("lyrics of 2")
    });
    harness.player.update(cx, |player, cx| {
        player.play_track(make_tracks(&[1]).remove(0), cx)
    });
    draw(cx);

    assert_eq!(
        read_first_line(&harness, cx).as_deref(),
        Some("lyrics of 1")
    );
}
