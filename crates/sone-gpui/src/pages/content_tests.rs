use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::{AppContext, Context, IntoElement, Render, TestAppContext, Window};
use serde_json::json;

use super::grid_section::{GridKind, GridSection, GridSpec};
use super::media_card::{CardContent, MediaCard};
use super::test_support::{click, collect_views, hover, open_page, open_player, read_bounds};
use crate::playback::ContentPrefs;
use crate::toast::{ToastKind, Toaster};

fn restrict(
    cx: &mut TestAppContext,
    prefs: ContentPrefs,
) -> gpui_kit::Entity<crate::playback::Player> {
    let player = open_player(cx);
    player.update(cx, |player, cx| player.set_content_prefs(prefs, cx));
    player
}

#[gpui_kit::test]
fn a_blocked_track_in_a_home_grid_neither_plays_nor_opens(cx: &mut TestAppContext) {
    let player = restrict(
        cx,
        ContentPrefs {
            allow_explicit: false,
            allow_ai: true,
        },
    );
    let spec = GridSpec {
        title: "Tracks".into(),
        section_type: Some("TRACK_LIST".into()),
        items: vec![
            json!({ "id": 1, "title": "Rude", "duration": 1, "explicit": true }),
            json!({ "id": 2, "title": "Clean", "duration": 1 }),
        ],
        view_all: None,
        kind: GridKind::Tracks,
    };
    let grid = cx.new(|_| GridSection::new("grid", spec, player));
    let cx = open_page(cx, grid.clone().into());
    let views = collect_views(&grid, cx);

    click(cx, "grid-item-0");
    cx.run_until_parked();
    assert!(cx.update(|_, cx| Toaster::global(cx).read(cx).messages().is_empty()));

    click(cx, "grid-item-1");
    cx.run_until_parked();
    assert_eq!(
        cx.update(|_, cx| Toaster::global(cx).read(cx).messages()),
        [(ToastKind::Error, "Playback failed".to_string())]
    );
    assert!(views.borrow().is_empty());
}

#[gpui_kit::test]
fn the_play_button_of_an_ai_card_does_nothing_while_ai_is_off(cx: &mut TestAppContext) {
    restrict(
        cx,
        ContentPrefs {
            allow_explicit: true,
            allow_ai: false,
        },
    );
    let play_count = Rc::new(Cell::new(0));
    let page = cx.new(|_| AiCard {
        play_count: play_count.clone(),
    });
    let cx = open_page(cx, page.into());
    let card = read_bounds(cx, "card").center();
    hover(cx, card);

    click(cx, "card-play");

    assert_eq!(play_count.get(), 0);
}

struct AiCard {
    play_count: Rc<Cell<usize>>,
}

impl Render for AiCard {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let play_count = self.play_count.clone();
        let content = CardContent {
            title: "Album".into(),
            is_ai: true,
            ..CardContent::default()
        };
        MediaCard::new("card", content)
            .selector("card".into())
            .width(200.)
            .on_play(move |_, _, _| play_count.set(play_count.get() + 1))
    }
}

#[gpui_kit::test]
fn a_restricted_item_in_a_compact_grid_still_opens(cx: &mut TestAppContext) {
    let player = restrict(
        cx,
        ContentPrefs {
            allow_explicit: true,
            allow_ai: false,
        },
    );
    let spec = GridSpec {
        title: "Albums".into(),
        section_type: None,
        items: vec![json!({ "id": 5, "title": "Generated", "ai": true })],
        view_all: None,
        kind: GridKind::Compact,
    };
    let grid = cx.new(|_| GridSection::new("grid", spec, player));
    let cx = open_page(cx, grid.clone().into());
    let views = collect_views(&grid, cx);

    click(cx, "grid-item-0");

    assert_eq!(views.borrow().len(), 1);
}
