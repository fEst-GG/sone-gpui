use std::cell::RefCell;
use std::rc::Rc;

use gpui_kit::base::Root;
use gpui_kit::{
    div, px, size, AnyView, AppContext, Context, Entity, IntoElement, Modifiers, ParentElement,
    Render, Styled, TestAppContext, VisualTestContext, Window,
};
use serde_json::{json, Value};

use super::card_row::{CardRow, RowSpec};
use super::feed::FeedView;
use super::item_grid::ItemGrid;
use super::loading::CurrentUser;
use crate::appearance::{apply_theme, DEFAULT_THEME};
use crate::artwork::ArtworkCache;
use crate::collection::test_support::open_library;
use crate::navigation::{AppView, ViewSelected};
use crate::playback::Player;

struct Harness {
    pages: Vec<AnyView>,
}

impl Render for Harness {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().p_4().children(self.pages.clone())
    }
}

fn open_player(cx: &mut TestAppContext) -> Entity<Player> {
    cx.update(|cx| {
        gpui_kit::init(cx);
        apply_theme(DEFAULT_THEME, cx);
        cx.set_global(ArtworkCache::default());
    });
    open_library(cx, |_| {});
    let (_, events) = tokio::sync::mpsc::unbounded_channel();
    cx.new(|cx| Player::new(events, 1., "LOSSLESS".into(), false, cx))
}

fn open_page(cx: &mut TestAppContext, page: AnyView) -> &mut VisualTestContext {
    let (_, cx) = cx.add_window_view(|window, cx| {
        Root::new(cx.new(|_| Harness { pages: vec![page] }), window, cx)
    });
    cx.simulate_resize(size(px(1200.), px(800.)));
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx
}

fn collect_views<T: gpui_kit::EventEmitter<ViewSelected> + 'static>(
    entity: &Entity<T>,
    cx: &mut VisualTestContext,
) -> Rc<RefCell<Vec<AppView>>> {
    let selected = Rc::new(RefCell::new(Vec::new()));
    let log = selected.clone();
    let subscription = cx.update(|_, cx| {
        cx.subscribe(entity, move |_, ViewSelected(view), _| {
            log.borrow_mut().push(view.clone())
        })
    });
    std::mem::forget(subscription);
    selected
}

fn click(cx: &mut VisualTestContext, selector: &str) {
    let selector: &'static str = Box::leak(selector.to_string().into_boxed_str());
    let bounds = cx
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("{selector} is not drawn"));
    cx.simulate_click(bounds.center(), Modifiers::default());
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

fn sample_items() -> Vec<Value> {
    vec![
        json!({ "id": 5, "title": "Discovery", "artist": { "id": 1, "name": "Daft Punk" } }),
        json!({ "id": 9, "name": "Daft Punk", "picture": null }),
        json!({ "uuid": "pl-1", "title": "Essentials", "numberOfTracks": 3 }),
        json!({ "mixId": "mix-1", "mixType": "DAILY_MIX", "title": "Daily Mix" }),
    ]
}

fn build_row_spec(items: Vec<Value>, view_all: Option<AppView>) -> RowSpec {
    RowSpec {
        title: "Sample".into(),
        header: None,
        section_type: None,
        items,
        view_all,
        artist_id: None,
        is_inset: false,
        has_play_buttons: true,
    }
}

#[gpui_kit::test]
fn clicking_a_card_opens_the_view_that_matches_its_kind(cx: &mut TestAppContext) {
    let player = open_player(cx);
    let row = cx.new(|_| CardRow::new("row", build_row_spec(sample_items(), None), player));
    let cx = open_page(cx, row.clone().into());
    let selected = collect_views(&row, cx);

    for index in 0..4 {
        click(cx, &format!("row-{index}"));
    }

    let views = selected.borrow();
    assert_eq!(
        views[0],
        AppView::Album {
            album_id: 5,
            title: "Discovery".into()
        }
    );
    assert_eq!(
        views[1],
        AppView::Artist {
            artist_id: 9,
            name: "Daft Punk".into()
        }
    );
    assert!(matches!(&views[2], AppView::Playlist { playlist, .. } if playlist.uuid == "pl-1"));
    assert!(matches!(&views[3], AppView::Mix { mix_id, .. } if mix_id == "mix-1"));
}

#[gpui_kit::test]
fn the_view_all_button_opens_the_section_page(cx: &mut TestAppContext) {
    let player = open_player(cx);
    let target = AppView::ViewAll {
        title: "Sample".into(),
        api_path: "pages/sample".into(),
        artist_id: None,
    };
    let spec = build_row_spec(sample_items(), Some(target.clone()));
    let row = cx.new(|_| CardRow::new("row", spec, player));
    let cx = open_page(cx, row.clone().into());
    let selected = collect_views(&row, cx);

    click(cx, "row-view-all");

    assert_eq!(*selected.borrow(), vec![target]);
}

#[gpui_kit::test]
fn the_scroll_arrows_follow_whether_cards_overflow_the_row(cx: &mut TestAppContext) {
    let player = open_player(cx);
    let albums: Vec<Value> = (1..=20)
        .map(|id| json!({ "id": id, "title": format!("Album {id}") }))
        .collect();
    let row = cx.new(|_| CardRow::new("row", build_row_spec(albums, None), player));
    let cx = open_page(cx, row.clone().into());
    assert!(row.read_with(cx, |row, _| !row.can_scroll_left()
        && row.can_scroll_right()));
}

#[gpui_kit::test]
fn a_card_in_the_grid_opens_its_view(cx: &mut TestAppContext) {
    let player = open_player(cx);
    let grid = cx.new(|_| ItemGrid::new("grid", "Sample", sample_items(), None, player));
    let cx = open_page(cx, grid.clone().into());
    let selected = collect_views(&grid, cx);

    click(cx, "grid-1");

    assert_eq!(
        *selected.borrow(),
        vec![AppView::Artist {
            artist_id: 9,
            name: "Daft Punk".into()
        }]
    );
}

#[gpui_kit::test]
fn the_right_arrow_pages_the_row_forward(cx: &mut TestAppContext) {
    let player = open_player(cx);
    let albums: Vec<Value> = (1..=20)
        .map(|id| json!({ "id": id, "title": format!("Album {id}") }))
        .collect();
    let row = cx.new(|_| CardRow::new("row", build_row_spec(albums, None), player));
    let cx = open_page(cx, row.clone().into());

    click(cx, "row-right");
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(600));
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));

    assert!(row.read_with(cx, |row, _| row.can_scroll_left()));
}

#[gpui_kit::test]
fn opening_the_feed_marks_it_seen_on_its_own_request(cx: &mut TestAppContext) {
    let player = open_player(cx);
    cx.executor().allow_parking();
    cx.update(|cx| cx.set_global(CurrentUser(Some(1))));
    let feed = cx.new(|cx| FeedView::new(player, cx));
    let cx = open_page(cx, feed.clone().into());

    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    while !feed.read_with(cx, |feed, _| feed.has_finished_marking_seen())
        && std::time::Instant::now() < deadline
    {
        cx.executor()
            .advance_clock(std::time::Duration::from_millis(10));
        cx.run_until_parked();
    }

    assert!(feed.read_with(cx, |feed, _| feed.has_finished_marking_seen()));
}
