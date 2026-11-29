use fake_tidal::{FakeTidal, Fault};
use gpui_kit::{Entity, TestAppContext, VisualTestContext};

use super::playing::open_now_playing;
use super::{build_albums, build_row, open_tv, press, read_focus, serve_album_tracks, wait_for};
use crate::collection::test_support::wait_until;
use crate::menu::{DeletionTarget, MenuHost, PlaylistDraft};
use crate::navigation::PlaylistSummary;
use crate::tv::prompt::TvPrompt;
use crate::tv::TvShell;

fn open_tv_with_prompts(
    cx: &mut TestAppContext,
) -> (FakeTidal, Entity<TvShell>, &mut VisualTestContext) {
    let server = serve_album_tracks(cx);
    server.state().add_playlist("p", "Road", &[10]);
    let (shell, _, cx) = open_tv(cx, vec![build_row("First", build_albums(1..4))]);
    cx.update(|_, cx| MenuHost::global(cx).update(cx, |host, _| host.set_dialog_handed_off(true)));
    (server, shell, cx)
}

fn open_draft(draft: PlaylistDraft, cx: &mut VisualTestContext) {
    cx.update(|window, cx| MenuHost::open_playlist_dialog(draft, window, cx));
    press(cx, "");
}

fn build_road() -> PlaylistSummary {
    PlaylistSummary {
        uuid: "p".into(),
        title: "Road".into(),
        ..PlaylistSummary::default()
    }
}

fn read_prompt_text(shell: &Entity<TvShell>, cx: &mut VisualTestContext) -> String {
    shell.read_with(cx, |shell, cx| {
        let prompt: &Entity<TvPrompt> = &shell.prompt.as_ref().unwrap().prompt;
        prompt.read(cx).text().to_string()
    })
}

fn confirm(shell: &Entity<TvShell>, cx: &mut VisualTestContext) {
    shell.update(cx, |shell, _| {
        shell.ring.focus(Some("tv-prompt-confirm".into()))
    });
    press(cx, "enter");
}

#[gpui_kit::test]
fn a_new_playlist_is_named_with_the_keyboard_and_gets_the_track(cx: &mut TestAppContext) {
    let (server, shell, cx) = open_tv_with_prompts(cx);
    let draft = PlaylistDraft::New {
        track_ids: vec![20],
        folder_id: None,
    };

    open_draft(draft, cx);
    assert!(cx.debug_bounds("tv-prompt").is_some());
    assert!(!cx.update(|_, cx| MenuHost::global(cx).read(cx).is_open()));
    assert_eq!(read_focus(&shell, cx).as_deref(), Some("tv-key-a"));
    press(cx, "n->n i->i g->g h->h t->t");
    confirm(&shell, cx);

    wait_until(cx, |_| {
        let state = server.state();
        let playlist = state
            .playlists
            .values()
            .find(|playlist| playlist.title == "night");
        playlist.is_some_and(|playlist| playlist.items == [20])
    });
    wait_until(cx, |cx| cx.debug_bounds("tv-prompt").is_none());
}

#[gpui_kit::test]
fn a_playlist_is_renamed_from_its_current_title(cx: &mut TestAppContext) {
    let (server, shell, cx) = open_tv_with_prompts(cx);

    open_draft(PlaylistDraft::Existing(build_road()), cx);
    assert_eq!(read_prompt_text(&shell, cx), "Road");
    press(cx, "s->s");
    confirm(&shell, cx);

    wait_until(cx, |_| server.state().playlists["p"].title == "Roads");
}

#[gpui_kit::test]
fn a_refused_save_keeps_the_prompt_with_an_error(cx: &mut TestAppContext) {
    let (server, shell, cx) = open_tv_with_prompts(cx);
    server.fail_next("PATCH", "/playlists/p", Fault::Status(500, "{}".into()));

    open_draft(PlaylistDraft::Existing(build_road()), cx);
    confirm(&shell, cx);

    wait_for(cx, "tv-prompt-error");
    assert!(cx.debug_bounds("tv-prompt").is_some());
}

#[gpui_kit::test]
fn a_confirmed_deletion_deletes_the_playlist(cx: &mut TestAppContext) {
    let (server, shell, cx) = open_tv_with_prompts(cx);
    let target = DeletionTarget::Playlist {
        uuid: "p".into(),
        title: "Road".into(),
    };

    cx.update(|window, cx| MenuHost::open_confirmation(target, window, cx));
    press(cx, "");
    assert_eq!(read_focus(&shell, cx).as_deref(), Some("tv-prompt-cancel"));
    press(cx, "left enter");

    wait_until(cx, |_| !server.state().playlists.contains_key("p"));
    wait_until(cx, |cx| cx.debug_bounds("tv-prompt").is_none());
}

#[gpui_kit::test]
fn back_waits_for_a_running_deletion(cx: &mut TestAppContext) {
    let (server, _, cx) = open_tv_with_prompts(cx);
    let held_reply = server.hold_next("DELETE", "playlists/p");
    let target = DeletionTarget::Playlist {
        uuid: "p".into(),
        title: "Road".into(),
    };
    cx.update(|window, cx| MenuHost::open_confirmation(target, window, cx));
    press(cx, "");

    press(cx, "left enter escape");
    assert!(cx.debug_bounds("tv-prompt").is_some());
    held_reply.release();

    wait_until(cx, |cx| cx.debug_bounds("tv-prompt").is_none());
}

#[gpui_kit::test]
fn backspace_on_an_empty_title_keeps_the_prompt(cx: &mut TestAppContext) {
    let (_, shell, cx) = open_tv_with_prompts(cx);
    let draft = PlaylistDraft::New {
        track_ids: Vec::new(),
        folder_id: None,
    };
    open_draft(draft.clone(), cx);

    press(cx, "a->a backspace backspace");
    assert!(cx.debug_bounds("tv-prompt").is_some());
    open_draft(PlaylistDraft::Existing(build_road()), cx);

    assert_eq!(read_prompt_text(&shell, cx), "");
}

#[gpui_kit::test]
fn back_cancels_the_prompt_and_returns_to_the_card(cx: &mut TestAppContext) {
    let (server, shell, cx) = open_tv_with_prompts(cx);
    press(cx, "right");

    open_draft(PlaylistDraft::Existing(build_road()), cx);
    press(cx, "escape");

    assert!(cx.debug_bounds("tv-prompt").is_none());
    assert_eq!(read_focus(&shell, cx).as_deref(), Some("tv-home-0-1"));
    assert_eq!(server.state().playlists["p"].title, "Road");
}

#[gpui_kit::test]
fn the_menu_key_does_nothing_over_a_prompt(cx: &mut TestAppContext) {
    let (_streams, _, _, cx) = open_now_playing(cx);
    cx.update(|_, cx| MenuHost::global(cx).update(cx, |host, _| host.set_dialog_handed_off(true)));
    open_draft(PlaylistDraft::Existing(build_road()), cx);

    press(cx, "menu");

    assert!(!cx.update(|_, cx| MenuHost::global(cx).read(cx).is_open()));
}

#[gpui_kit::test]
fn an_opened_prompt_shows_its_focus_ring_without_a_key_press(cx: &mut TestAppContext) {
    let (_server, shell, cx) = open_tv_with_prompts(cx);
    let draft = PlaylistDraft::New {
        track_ids: Vec::new(),
        folder_id: None,
    };

    cx.update(|window, cx| MenuHost::open_playlist_dialog(draft, window, cx));

    assert_eq!(read_focus(&shell, cx).as_deref(), Some("tv-key-a"));
    assert!(cx.debug_bounds("tv-focus-ring").is_some());
}
