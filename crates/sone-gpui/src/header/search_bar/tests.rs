use std::cell::RefCell;
use std::rc::Rc;

use gpui_kit::base::Root;
use gpui_kit::{
    div, px, size, AppContext, Context, Entity, IntoElement, ParentElement, Render, Styled,
    TestAppContext, VisualTestContext, Window,
};
use serde_json::json;

use super::{next_highlight, Row, SearchBar, Step};
use crate::collection::test_support::open_library;
use crate::header::suggestions::parse_suggestions;
use crate::menu::MenuHost;
use crate::navigation::{AppView, ViewSelected};
use crate::playback::Player;

struct Harness {
    search_bar: Entity<SearchBar>,
    menu_host: Entity<MenuHost>,
}

impl Render for Harness {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .flex()
            .items_start()
            .justify_end()
            .child(self.search_bar.clone())
            .child(self.menu_host.clone())
    }
}

fn open_search_bar(
    cx: &mut TestAppContext,
) -> (
    Entity<SearchBar>,
    Rc<RefCell<Vec<AppView>>>,
    &mut VisualTestContext,
) {
    open_library(cx, |_| {});
    let (_, events) = tokio::sync::mpsc::unbounded_channel();
    let player = cx.new(|cx| Player::new(events, 1., "LOSSLESS".into(), false, cx));
    let (search_bar, cx) = {
        let (harness, cx) = cx.add_window_view(|window, cx| {
            let search_bar = cx.new(|cx| SearchBar::new(player, window, cx));
            let menu_host = MenuHost::global(cx);
            Root::new(
                cx.new(|_| Harness {
                    search_bar,
                    menu_host,
                }),
                window,
                cx,
            )
        });
        let search_bar = harness.update(cx, |root, cx| {
            root.view()
                .clone()
                .downcast::<Harness>()
                .unwrap()
                .read(cx)
                .search_bar
                .clone()
        });
        (search_bar, cx)
    };
    let selected_queries = Rc::new(RefCell::new(Vec::new()));
    let log = selected_queries.clone();
    let subscription = cx.update(|_, cx| {
        cx.subscribe(&search_bar, move |_, ViewSelected(view), _| {
            log.borrow_mut().push(view.clone());
        })
    });
    std::mem::forget(subscription);
    cx.simulate_resize(size(px(1200.), px(800.)));
    cx.update(|window, cx| window.draw(cx).clear(cx));
    (search_bar, selected_queries, cx)
}

fn inject_results(search_bar: &Entity<SearchBar>, cx: &mut VisualTestContext) {
    let response = json!({
        "textSuggestions": [{ "query": "daft punk", "source": "suggestion" }],
        "directHits": [
            { "hitType": "ARTISTS", "id": 1, "name": "Daft Punk" },
            { "hitType": "ALBUMS", "id": 2, "title": "Discovery", "artistName": "Daft Punk" }
        ]
    });
    search_bar.update(cx, |bar, cx| {
        bar.query = "daft".into();
        bar.is_open = true;
        bar.suggestions = parse_suggestions(&response);
        bar.input.update(cx, |_, _| {});
        cx.notify();
    });
    cx.update(|window, cx| {
        let input = search_bar.read(cx).input.clone();
        input.update(cx, |input, cx| input.focus(window, cx));
        window.draw(cx).clear(cx);
    });
}

#[test]
fn the_highlight_walks_the_rows_and_returns_to_the_input_at_the_ends() {
    assert_eq!(next_highlight(None, 3, Step::Down), Some(0));
    assert_eq!(next_highlight(Some(0), 3, Step::Down), Some(1));
    assert_eq!(next_highlight(Some(2), 3, Step::Down), None);
    assert_eq!(next_highlight(None, 3, Step::Up), Some(2));
    assert_eq!(next_highlight(Some(0), 3, Step::Up), None);
    assert_eq!(next_highlight(None, 0, Step::Down), None);
}

#[gpui_kit::test]
fn arrow_keys_move_through_the_rows_and_enter_opens_the_highlighted_hit(cx: &mut TestAppContext) {
    let (search_bar, selected_queries, cx) = open_search_bar(cx);
    inject_results(&search_bar, cx);

    cx.simulate_keystrokes("down down down");
    let highlighted_index = search_bar.read_with(cx, |bar, _| bar.highlighted_index);
    assert_eq!(highlighted_index, Some(2));
    assert_eq!(
        search_bar.read_with(cx, |bar, _| bar.rows()[2].clone()),
        Row::Hit(1)
    );

    cx.simulate_keystrokes("enter");
    assert_eq!(
        *selected_queries.borrow(),
        vec![AppView::Album {
            album_id: 2,
            title: "Discovery".into()
        }]
    );
}

#[gpui_kit::test]
fn a_track_hit_opens_its_album_focused_on_the_track(cx: &mut TestAppContext) {
    let (search_bar, selected_views, cx) = open_search_bar(cx);
    let response = json!({
        "directHits": [{
            "hitType": "TRACKS", "id": 3, "title": "One More Time", "duration": 320,
            "artistName": "Daft Punk", "albumId": 2, "albumTitle": "Discovery"
        }]
    });
    search_bar.update(cx, |bar, cx| {
        bar.suggestions = parse_suggestions(&response);
        bar.activate(Row::Hit(0), cx);
    });

    assert_eq!(
        *selected_views.borrow(),
        vec![AppView::focus_track(2, "Discovery", 3)]
    );
}

#[gpui_kit::test]
fn the_dropdown_pads_its_row_groups_like_the_web_dropdown(cx: &mut TestAppContext) {
    let (search_bar, _, cx) = open_search_bar(cx);
    inject_results(&search_bar, cx);

    let dropdown = cx.debug_bounds("search-dropdown").unwrap();
    let measure_top = |cx: &mut VisualTestContext, index: usize| {
        let row = cx
            .debug_bounds(["search-row-0", "search-row-1", "search-row-2"][index])
            .unwrap();
        f32::from(row.origin.y - dropdown.origin.y)
    };

    assert_eq!(measure_top(cx, 0), 5.);
    assert_eq!(measure_top(cx, 1), 54.);
    assert_eq!(measure_top(cx, 2) - measure_top(cx, 1), 72.);
}

#[gpui_kit::test]
fn enter_without_a_highlighted_row_searches_for_the_typed_query(cx: &mut TestAppContext) {
    let (search_bar, selected_queries, cx) = open_search_bar(cx);
    inject_results(&search_bar, cx);

    cx.simulate_keystrokes("enter");

    assert_eq!(
        *selected_queries.borrow(),
        vec![AppView::Search {
            query: "daft".into(),
            tab: None
        }]
    );
    assert!(!search_bar.read_with(cx, |bar, _| bar.is_open));
}

#[gpui_kit::test]
fn escape_closes_the_dropdown(cx: &mut TestAppContext) {
    let (search_bar, _, cx) = open_search_bar(cx);
    inject_results(&search_bar, cx);
    assert!(!search_bar.read_with(cx, |bar, _| bar.rows().is_empty()));

    cx.simulate_keystrokes("escape");

    assert!(search_bar.read_with(cx, |bar, _| bar.rows().is_empty()));
}

#[gpui_kit::test]
fn up_from_the_input_wraps_to_the_last_row(cx: &mut TestAppContext) {
    let (search_bar, _, cx) = open_search_bar(cx);
    inject_results(&search_bar, cx);

    cx.simulate_keystrokes("up");

    assert_eq!(
        search_bar.read_with(cx, |bar, _| bar.highlighted_index),
        Some(3)
    );
    assert_eq!(
        search_bar.read_with(cx, |bar, _| bar.rows()[3].clone()),
        Row::ViewAll
    );
}

#[gpui_kit::test]
fn a_click_on_a_suggestion_row_opens_it_before_the_dropdown_closes(cx: &mut TestAppContext) {
    let (search_bar, selected_queries, cx) = open_search_bar(cx);
    inject_results(&search_bar, cx);
    let row = cx.debug_bounds("search-row-1").unwrap();

    cx.simulate_click(row.center(), gpui_kit::Modifiers::default());

    assert_eq!(
        *selected_queries.borrow(),
        vec![AppView::Artist {
            artist_id: 1,
            name: "Daft Punk".into()
        }]
    );
}

#[gpui_kit::test]
fn a_click_outside_the_search_bar_closes_the_dropdown(cx: &mut TestAppContext) {
    let (search_bar, _, cx) = open_search_bar(cx);
    inject_results(&search_bar, cx);

    let outside = gpui_kit::point(px(20.), px(700.));
    cx.simulate_mouse_move(outside, None, gpui_kit::Modifiers::default());
    cx.simulate_event(gpui_kit::MouseDownEvent {
        position: outside,
        button: gpui_kit::MouseButton::Left,
        modifiers: gpui_kit::Modifiers::default(),
        click_count: 1,
        first_mouse: false,
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));

    assert!(search_bar.read_with(cx, |bar, _| bar.rows().is_empty()));
}

fn right_click(cx: &mut VisualTestContext, at: gpui_kit::Point<gpui_kit::Pixels>) {
    cx.simulate_event(gpui_kit::MouseDownEvent {
        button: gpui_kit::MouseButton::Right,
        position: at,
        click_count: 1,
        ..Default::default()
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

#[gpui_kit::test]
fn a_right_click_on_a_hit_row_opens_its_context_menu(cx: &mut TestAppContext) {
    let (search_bar, _, cx) = open_search_bar(cx);
    inject_results(&search_bar, cx);
    let row = cx.debug_bounds("search-row-1").unwrap();

    right_click(cx, row.center());

    assert!(cx.debug_bounds("context-menu").is_some());
}

#[gpui_kit::test]
fn the_more_button_on_a_hit_row_opens_its_context_menu(cx: &mut TestAppContext) {
    let (search_bar, selected_queries, cx) = open_search_bar(cx);
    inject_results(&search_bar, cx);
    let row = cx.debug_bounds("search-row-2").unwrap();
    cx.simulate_mouse_move(row.center(), None, gpui_kit::Modifiers::default());
    let more = cx.debug_bounds("anchor-search-more-1").unwrap();

    cx.simulate_click(more.center(), gpui_kit::Modifiers::default());

    assert!(cx.debug_bounds("context-menu").is_some());
    assert!(selected_queries.borrow().is_empty());
}

#[gpui_kit::test]
fn pressing_inside_an_open_menu_keeps_the_dropdown_open(cx: &mut TestAppContext) {
    let (search_bar, _, cx) = open_search_bar(cx);
    inject_results(&search_bar, cx);
    let row = cx.debug_bounds("search-row-1").unwrap();
    right_click(cx, row.center());
    let menu = cx.debug_bounds("context-menu").unwrap();

    cx.simulate_event(gpui_kit::MouseDownEvent {
        position: menu.center(),
        button: gpui_kit::MouseButton::Left,
        click_count: 1,
        ..Default::default()
    });

    assert!(search_bar.read_with(cx, |bar, _| bar.is_open));
}

#[gpui_kit::test]
fn only_a_track_hit_has_a_play_overlay_on_its_cover(cx: &mut TestAppContext) {
    let (search_bar, _, cx) = open_search_bar(cx);
    let response = json!({
        "textSuggestions": [{ "query": "daft punk", "source": "suggestion" }],
        "directHits": [
            { "hitType": "ARTISTS", "id": 1, "name": "Daft Punk" },
            { "hitType": "TRACKS", "id": 3, "title": "One More Time", "duration": 320,
              "artistName": "Daft Punk", "albumId": 2, "albumTitle": "Discovery" }
        ]
    });
    search_bar.update(cx, |bar, cx| {
        bar.query = "daft".into();
        bar.is_open = true;
        bar.suggestions = parse_suggestions(&response);
        cx.notify();
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));

    assert!(cx.debug_bounds("search-cover-1-play").is_none());
    assert!(cx.debug_bounds("search-cover-2-play").is_some());
}
