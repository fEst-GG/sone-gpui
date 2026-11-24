use gpui_kit::base::Root;
use gpui_kit::{
    px, size, AppContext, Entity, Modifiers, MouseButton, MouseUpEvent, NavigationDirection,
    TestAppContext, VisualTestContext,
};

use super::Layout;
use crate::appearance::{apply_theme, DEFAULT_THEME};
use crate::artwork::ArtworkCache;
use crate::backend::AppState;
use crate::navigation::AppView;
use crate::playback::Player;

fn open_layout(cx: &mut TestAppContext) -> (Entity<Layout>, &mut VisualTestContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        apply_theme(DEFAULT_THEME, cx);
        cx.set_global(AppState::for_tests());
        cx.set_global(ArtworkCache::default());
    });
    let (_, events) = tokio::sync::mpsc::unbounded_channel();
    let player = cx.new(|cx| Player::new(events, 1., "LOSSLESS".into(), false, cx));
    let layout = cx.new(|cx| Layout::without_network(player, cx));
    let layout_view = layout.clone();
    let (_, cx) = cx.add_window_view(|window, cx| Root::new(layout_view, window, cx));
    cx.simulate_resize(size(px(1200.), px(800.)));
    cx.update(|window, cx| window.draw(cx).clear(cx));
    (layout, cx)
}

fn first_view() -> AppView {
    AppView::Explore
}

fn second_view() -> AppView {
    AppView::Feed
}

fn current_view(layout: &Entity<Layout>, cx: &VisualTestContext) -> AppView {
    layout.read_with(cx, |layout, _| layout.current_view().clone())
}

fn visit(layout: &Entity<Layout>, cx: &mut VisualTestContext, views: &[AppView]) {
    for view in views {
        layout.update(cx, |layout, cx| layout.navigate(view.clone(), cx));
    }
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

fn click(cx: &mut VisualTestContext, selector: &'static str) {
    let bounds = cx.debug_bounds(selector).unwrap();
    cx.simulate_click(bounds.center(), Modifiers::default());
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

#[gpui_kit::test]
fn the_header_buttons_walk_back_and_forward_through_visited_views(cx: &mut TestAppContext) {
    let (layout, cx) = open_layout(cx);
    visit(&layout, cx, &[first_view(), second_view()]);
    assert_eq!(current_view(&layout, cx), second_view());

    click(cx, "header-back");
    assert_eq!(current_view(&layout, cx), first_view());
    click(cx, "header-back");
    assert_eq!(current_view(&layout, cx), AppView::NotFound);
    click(cx, "header-forward");
    assert_eq!(current_view(&layout, cx), first_view());
}

#[gpui_kit::test]
fn the_mouse_back_and_forward_buttons_navigate_like_the_header_buttons(cx: &mut TestAppContext) {
    let (layout, cx) = open_layout(cx);
    visit(&layout, cx, &[first_view()]);
    let position = cx.debug_bounds("header-back").unwrap().center();
    let release = |direction| MouseUpEvent {
        button: MouseButton::Navigate(direction),
        position,
        modifiers: Modifiers::default(),
        click_count: 1,
    };

    cx.simulate_event(release(NavigationDirection::Back));
    assert_eq!(current_view(&layout, cx), AppView::NotFound);
    cx.simulate_event(release(NavigationDirection::Forward));
    assert_eq!(current_view(&layout, cx), first_view());
}

#[gpui_kit::test]
fn navigating_after_going_back_drops_the_forward_views(cx: &mut TestAppContext) {
    let (layout, cx) = open_layout(cx);
    visit(&layout, cx, &[first_view()]);
    click(cx, "header-back");
    visit(&layout, cx, &[second_view()]);

    click(cx, "header-forward");

    assert_eq!(current_view(&layout, cx), second_view());
}
