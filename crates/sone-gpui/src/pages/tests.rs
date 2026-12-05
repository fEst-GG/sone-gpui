use gpui_kit::{AppContext, TestAppContext, VisualTestContext};
use serde_json::{json, Value};

use super::card_row::{CardRow, RowSpec};
use super::feed::FeedView;
use super::item_grid::ItemGrid;
use super::loading::CurrentUser;
use super::test_support::{
    assert_retry_reloads, click, collect_views, fail_page_once, hover, is_shown, open_page,
    open_player, read_bounds, right_click,
};
use crate::artwork::ArtworkCache;
use crate::collection::test_support::{connect_library, wait_until};
use crate::navigation::AppView;
use crate::playback::Player;

fn open_grid_page(cx: &mut TestAppContext, grid: ItemGrid) -> &mut VisualTestContext {
    let grid = cx.new(|_| grid);
    open_page(cx, grid.into())
}

fn build_sample_items() -> Vec<Value> {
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
    let row = cx.new(|_| CardRow::new("row", build_row_spec(build_sample_items(), None), player));
    let cx = open_page(cx, row.clone().into());
    let selected_views = collect_views(&row, cx);

    for index in 0..4 {
        click(cx, &format!("row-{index}"));
    }

    let views = selected_views.borrow();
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
    let spec = build_row_spec(build_sample_items(), Some(target.clone()));
    let row = cx.new(|_| CardRow::new("row", spec, player));
    let cx = open_page(cx, row.clone().into());
    let selected_views = collect_views(&row, cx);

    click(cx, "row-view-all");

    assert_eq!(*selected_views.borrow(), vec![target]);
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
    let grid = cx.new(|_| ItemGrid::new("grid", "Sample", build_sample_items(), None, player));
    let cx = open_page(cx, grid.clone().into());
    let selected_views = collect_views(&grid, cx);

    click(cx, "grid-1");

    assert_eq!(
        *selected_views.borrow(),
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
fn a_right_click_on_a_card_opens_its_context_menu(cx: &mut TestAppContext) {
    let player = open_player(cx);
    let grid = ItemGrid::new("grid", "Sample", build_sample_items(), None, player);
    let cx = open_grid_page(cx, grid);

    let card_center = read_bounds(cx, "grid-0").center();
    right_click(cx, card_center);

    assert!(is_shown(cx, "context-menu"));
}

#[gpui_kit::test]
fn the_more_button_on_a_card_opens_the_same_menu(cx: &mut TestAppContext) {
    let player = open_player(cx);
    let grid = ItemGrid::new("grid", "Sample", build_sample_items(), None, player);
    let cx = open_grid_page(cx, grid.with_more_buttons());

    let card_center = read_bounds(cx, "grid-0").center();
    hover(cx, card_center);
    click(cx, "card-more");

    assert!(is_shown(cx, "context-menu"));
}

#[gpui_kit::test]
fn a_right_click_on_a_row_card_opens_its_context_menu(cx: &mut TestAppContext) {
    let player = open_player(cx);
    let row = cx.new(|_| CardRow::new("row", build_row_spec(build_sample_items(), None), player));
    let cx = open_page(cx, row.into());

    let card_center = read_bounds(cx, "row-2").center();
    right_click(cx, card_center);

    assert!(is_shown(cx, "context-menu"));
}

#[gpui_kit::test]
fn a_grid_without_more_buttons_draws_none(cx: &mut TestAppContext) {
    let player = open_player(cx);
    let grid = ItemGrid::new("grid", "Sample", build_sample_items(), None, player);
    let cx = open_grid_page(cx, grid);

    assert!(!is_shown(cx, "card-more"));
}

#[gpui_kit::test]
fn the_heart_on_a_card_adds_the_album_to_the_library(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    cx.update(|cx| cx.set_global(ArtworkCache::default()));
    let (_, events) = tokio::sync::mpsc::unbounded_channel();
    let player = cx.new(|cx| Player::new(events, 1., "LOSSLESS".into(), false, cx));
    let items = vec![json!({ "id": 5, "title": "Discovery" })];
    let cx = open_grid_page(cx, ItemGrid::new("grid", "Sample", items, None, player));

    let card_center = read_bounds(cx, "grid-0").center();
    hover(cx, card_center);
    click(cx, "heart-5-false");

    wait_until(cx, |_| server.state().is_liked("albums", "5"));
    assert!(is_shown(cx, "heart-5-true"));
}

#[gpui_kit::test]
fn a_track_card_outside_save_for_later_has_no_heart(cx: &mut TestAppContext) {
    connect_library(cx, |_| {});
    cx.update(|cx| cx.set_global(ArtworkCache::default()));
    let (_, events) = tokio::sync::mpsc::unbounded_channel();
    let player = cx.new(|cx| Player::new(events, 1., "LOSSLESS".into(), false, cx));
    let items = vec![json!({
        "id": 5, "title": "Song", "duration": 180, "_itemType": "TRACK",
        "artist": { "id": 1, "name": "Artist" },
    })];
    let cx = open_grid_page(cx, ItemGrid::new("grid", "Sample", items, None, player));

    let card_center = read_bounds(cx, "grid-0").center();
    hover(cx, card_center);

    assert!(!is_shown(cx, "heart-5-false"));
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

#[gpui_kit::test]
fn a_card_is_as_tall_as_the_web_card_with_one_line_of_text(cx: &mut TestAppContext) {
    let player = open_player(cx);
    let albums =
        vec![json!({ "id": 1, "title": "Album", "artist": { "id": 2, "name": "Artist" } })];
    let row = cx.new(|_| CardRow::new("row", build_row_spec(albums, None), player));
    let cx = open_page(cx, row.into());

    let card = read_bounds(cx, "row-0");

    let padding = 12.;
    let art_gap = 12.;
    let title_line = 21.;
    let title_gap = 4.;
    let subtitle_line = 18.;
    let art = f32::from(card.size.width) - 2. * padding;
    let expected = 2. * padding + art + art_gap + title_line + title_gap + subtitle_line;
    assert_eq!(f32::from(card.size.height), expected);
}

#[gpui_kit::test]
fn hovering_a_card_zooms_its_art_by_five_percent(cx: &mut TestAppContext) {
    let player = open_player(cx);
    let albums = vec![json!({ "id": 1, "title": "Album" })];
    let row = cx.new(|_| CardRow::new("row", build_row_spec(albums, None), player));
    let cx = open_page(cx, row.into());
    let resting = read_bounds(cx, "row-0-image");

    let card_center = read_bounds(cx, "row-0").center();
    hover(cx, card_center);

    let zoomed = read_bounds(cx, "row-0-image");
    assert!((f32::from(zoomed.size.width) / f32::from(resting.size.width) - 1.05).abs() < 0.001);
    assert!((f32::from(zoomed.center().x) - f32::from(resting.center().x)).abs() < 0.5);
}

struct HeaderHarness {
    scrolls: Vec<f32>,
    can_scroll_right: bool,
}

impl gpui_kit::Render for HeaderHarness {
    fn render(
        &mut self,
        _: &mut gpui_kit::Window,
        cx: &mut gpui_kit::Context<Self>,
    ) -> impl gpui_kit::IntoElement {
        crate::section_header::SectionHeader::new("Section").arrows(
            crate::section_header::ScrollArrows::new(
                "harness",
                false,
                self.can_scroll_right,
                cx.listener(|this, direction: &f32, _, _| this.scrolls.push(*direction)),
            )
            .hidden_when_disabled(),
        )
    }
}

#[gpui_kit::test]
fn only_an_enabled_scroll_arrow_reports_a_click(cx: &mut TestAppContext) {
    open_player(cx);
    let harness = cx.new(|_| HeaderHarness {
        scrolls: Vec::new(),
        can_scroll_right: true,
    });
    let cx = open_page(cx, harness.clone().into());

    click(cx, "harness-left");
    click(cx, "harness-right");

    assert_eq!(
        harness.read_with(cx, |harness, _| harness.scrolls.clone()),
        [1.]
    );
}

#[gpui_kit::test]
fn a_failed_explore_page_offers_a_retry_that_requests_it_again(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    fail_page_once(&server, "/v1/pages/explore", json!({ "rows": [] }));
    let view = cx.new(super::explore::ExploreView::new);
    let cx = open_page(cx, view.into());

    assert_retry_reloads(cx, &server, "/v1/pages/explore");
}

#[gpui_kit::test]
fn a_failed_view_all_page_offers_a_retry_that_requests_it_again(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    fail_page_once(&server, "/v1/pages/more", json!({ "rows": [] }));
    let player = open_player(cx);
    let view = cx.new(|cx| {
        super::view_all::ViewAllView::new(
            "More".into(),
            "pages/more".into(),
            None,
            player,
            super::PageScroll(gpui_kit::ScrollHandle::new()),
            cx,
        )
    });
    let cx = open_page(cx, view.into());

    assert_retry_reloads(cx, &server, "/v1/pages/more");
}
