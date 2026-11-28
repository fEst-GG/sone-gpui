use gpui_kit::TestAppContext;
use sone_services::lyrics::{LrcLine, LrcWord, Lyrics};

use super::{make_lyrics_body, open_lyrics, play_at, wait_for_content};
use crate::collection::test_support::wait_until;
use crate::lyrics::test_support::seed_upgrade_chain;
use crate::now_playing::test_support::draw;

fn make_line(time_secs: f32, words: &[(f32, &str)]) -> LrcLine {
    let mut line = LrcLine::new(
        time_secs,
        words.iter().map(|word| word.1).collect::<String>(),
    );
    line.words = words
        .iter()
        .map(|&(time_secs, text)| LrcWord {
            time_secs,
            text: text.into(),
        })
        .collect();
    line
}

fn make_plain() -> Lyrics {
    Lyrics {
        provider: Some("Plain Source".into()),
        text: Some("just words".into()),
        ..Lyrics::default()
    }
}

fn make_lines() -> Lyrics {
    let lines = [(1., "a"), (5., "b"), (9., "c"), (13., "d")];
    Lyrics {
        provider: Some("Line Source".into()),
        lines: lines
            .iter()
            .map(|&(time_secs, text)| LrcLine::new(time_secs, text))
            .collect(),
        ..Lyrics::default()
    }
}

fn make_words() -> Lyrics {
    Lyrics {
        provider: Some("Word Source".into()),
        lines: vec![
            make_line(1., &[(1., "one "), (2., "two")]),
            make_line(5., &[(5., "x "), (6., "y")]),
            make_line(9., &[(9., "p "), (10., "q")]),
            make_line(13., &[(13., "m "), (14., "n")]),
        ],
        ..Lyrics::default()
    }
}

#[gpui_kit::test]
fn the_active_line_shows_its_words_and_the_current_word_follows_the_position(
    cx: &mut TestAppContext,
) {
    let body = make_lyrics_body(&[], None, None, false);
    let subtitles = "[00:01.00] <00:01.00>one <00:02.00>two\n[00:05.00] <00:05.00>x <00:06.00>y";
    let body = body.replace(
        "\"subtitles\":null",
        &format!("\"subtitles\":{}", serde_json::json!(subtitles)),
    );
    let (harness, cx) = open_lyrics(cx, 200, body, 700., |_, _| {});
    wait_for_content(cx);

    play_at(&harness, 1.5, cx);
    assert!(cx.debug_bounds("lyrics-word-0-0").is_some());
    assert!(cx.debug_bounds("lyrics-word-0-1").is_some());
    assert!(cx.debug_bounds("lyrics-word-1-0").is_none());
    assert_eq!(
        harness.view.read_with(cx, |view, _| view.active_word),
        Some(0)
    );

    play_at(&harness, 2.5, cx);
    assert_eq!(
        harness.view.read_with(cx, |view, _| view.active_word),
        Some(1)
    );

    play_at(&harness, 5.5, cx);
    assert!(cx.debug_bounds("lyrics-word-0-0").is_none());
    assert!(cx.debug_bounds("lyrics-word-1-0").is_some());
    assert_eq!(
        harness.view.read_with(cx, |view, _| view.active_word),
        Some(0)
    );
}

#[gpui_kit::test]
fn plain_lyrics_are_replaced_by_synced_ones_when_a_better_answer_arrives(cx: &mut TestAppContext) {
    let mut gate = None;
    let (_harness, cx) = open_lyrics(cx, 200, "{}".into(), 700., |cx, _| {
        gate = Some(cx.update(|cx| seed_upgrade_chain(make_plain(), make_lines(), cx)));
    });
    wait_for_content(cx);
    assert!(cx.debug_bounds("lyrics-plain").is_some());
    assert!(cx.debug_bounds("lyrics-line-0").is_none());

    gate.unwrap().notify_one();
    wait_until(cx, |cx| {
        draw(cx);
        cx.debug_bounds("lyrics-line-0").is_some()
    });

    assert!(cx.debug_bounds("lyrics-plain").is_none());
    assert!(cx.debug_bounds("lyrics-provider").is_some());
}

#[gpui_kit::test]
fn a_word_synced_upgrade_keeps_the_active_line_and_the_scroll_position(cx: &mut TestAppContext) {
    let mut gate = None;
    let (harness, cx) = open_lyrics(cx, 200, "{}".into(), 700., |cx, _| {
        gate = Some(cx.update(|cx| seed_upgrade_chain(make_lines(), make_words(), cx)));
    });
    wait_for_content(cx);
    play_at(&harness, 9.5, cx);
    let before = harness
        .view
        .read_with(cx, |view, _| (view.active, view.scroll_handle.offset()));
    assert_eq!(before.0, Some(2));
    assert!(cx.debug_bounds("lyrics-word-2-0").is_none());

    gate.unwrap().notify_one();
    wait_until(cx, |cx| {
        draw(cx);
        cx.debug_bounds("lyrics-word-2-0").is_some()
    });

    let after = harness.view.read_with(cx, |view, _| {
        (view.active, view.scroll_handle.offset(), view.active_word)
    });
    assert_eq!(after.0, before.0);
    assert_eq!(after.2, Some(0));
    assert!((f32::from(after.1.y) - f32::from(before.1.y)).abs() < 1.);
}

#[gpui_kit::test]
fn returning_to_a_track_shows_its_own_cached_lyrics_and_not_the_previous_tracks(
    cx: &mut TestAppContext,
) {
    use crate::lyrics::test_support::seed_per_track_chain;
    use crate::now_playing::test_support::make_tracks;

    let (harness, cx) = open_lyrics(cx, 200, "{}".into(), 700., |cx, _| {
        cx.update(seed_per_track_chain)
    });
    wait_for_content(cx);
    let read_first_line = |harness: &super::Harness, cx: &mut gpui_kit::VisualTestContext| {
        harness.view.read_with(cx, |view, _| {
            view.lines().first().map(|line| line.text.clone())
        })
    };
    assert_eq!(
        read_first_line(&harness, cx).as_deref(),
        Some("lyrics of 1")
    );

    harness.player.update(cx, |player, cx| {
        player.play_track(make_tracks(&[2]).remove(0), cx)
    });
    wait_for_content(cx);
    assert_eq!(
        read_first_line(&harness, cx).as_deref(),
        Some("lyrics of 2")
    );

    harness.player.update(cx, |player, cx| {
        player.play_track(make_tracks(&[1]).remove(0), cx)
    });
    draw(cx);

    assert_eq!(
        read_first_line(&harness, cx).as_deref(),
        Some("lyrics of 1")
    );
}
