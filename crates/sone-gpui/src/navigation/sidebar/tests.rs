use gpui_kit::base::Root;
use gpui_kit::{
    div, point, px, size, AppContext, Context, Entity, IntoElement, ParentElement, Render,
    ScrollDelta, ScrollEvent, Styled, TestAppContext, Window,
};

use super::Sidebar;
use crate::appearance::{apply_theme, DerivedTheme, DEFAULT_THEME};
use crate::navigation::library_items::LibraryItem;
use crate::navigation::{AppView, PlaylistSummary};
use crate::shell::{render_layout, render_page_area};

const PLAYLIST_COUNT: usize = 60;

struct Harness {
    sidebar: Entity<Sidebar>,
}

impl Render for Harness {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        div().size_full().child(render_layout(
            &theme,
            self.sidebar.clone(),
            render_page_area(div()),
            div().h(px(90.)),
        ))
    }
}

fn make_playlist(index: usize) -> LibraryItem {
    LibraryItem::Playlist(PlaylistSummary {
        uuid: format!("p{index}"),
        title: format!("Playlist {index}"),
        image: None,
        number_of_tracks: Some(1),
        number_of_videos: None,
        creator_id: Some(1),
        creator_name: None,
    })
}

#[gpui_kit::test]
fn a_wheel_over_the_library_scrolls_the_sidebar(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        apply_theme(DEFAULT_THEME, cx);
    });
    let sidebar = cx.new(|_| {
        let mut sidebar = Sidebar::new(AppView::Home);
        sidebar.items = (0..PLAYLIST_COUNT).map(make_playlist).collect();
        sidebar.is_loading = false;
        sidebar.user_id = Some(1);
        sidebar
    });
    let harness = cx.new(|_| Harness {
        sidebar: sidebar.clone(),
    });
    let (_, cx) = cx.add_window_view(|window, cx| Root::new(harness, window, cx));
    cx.simulate_resize(size(px(1200.), px(800.)));
    cx.update(|window, cx| window.draw(cx).clear(cx));
    let initial_bounds = cx.debug_bounds("sidebar-playlist-p40").unwrap();

    cx.simulate_event(ScrollEvent {
        position: point(px(140.), px(400.)),
        delta: ScrollDelta::Pixels(point(px(0.), px(-600.))),
        ..Default::default()
    });
    sidebar.update(cx, |_, cx| cx.notify());
    cx.update(|window, cx| window.draw(cx).clear(cx));

    let scrolled_bounds = cx.debug_bounds("sidebar-playlist-p40").unwrap();
    assert!(
        scrolled_bounds.origin.y < initial_bounds.origin.y,
        "the library list did not scroll: {initial_bounds:?} -> {scrolled_bounds:?}"
    );
}
