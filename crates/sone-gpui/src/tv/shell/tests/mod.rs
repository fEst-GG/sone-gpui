mod browsing;
mod editing;
mod library;
mod navigation;
mod now_playing;
mod overlays;
mod pages;
mod playing;
mod prompts;
mod save_for_later;
mod search;
mod window;

use gpui_kit::base::Root;
use gpui_kit::{
    div, px, size, AppContext, Context, Entity, IntoElement, ParentElement, Render, Styled,
    TestAppContext, VisualTestContext, Window,
};
use serde_json::{json, Value};

use super::TvShell;
use crate::collection::test_support::{connect_library, wait_until};
use crate::menu::MenuHost;
use crate::pages::test_support::open_player;
use crate::pages::HomeFeedCache;
use crate::playback::Player;
use crate::tv::TvMode;

struct Harness {
    shell: Entity<TvShell>,
}

impl Render for Harness {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .relative()
            .size_full()
            .child(self.shell.clone())
            .child(MenuHost::global(cx))
    }
}

pub(super) fn build_albums(ids: std::ops::Range<u64>) -> Vec<Value> {
    ids.map(|id| json!({ "id": id, "title": format!("Album {id}") }))
        .collect()
}

pub(super) fn build_row(title: &str, items: Vec<Value>) -> Value {
    json!({ "sectionType": "HORIZONTAL_LIST", "title": title, "items": items })
}

pub(super) fn open_tv(
    cx: &mut TestAppContext,
    sections: Vec<Value>,
) -> (Entity<TvShell>, Entity<Player>, &mut VisualTestContext) {
    open_tv_with_home(cx, vec![("static", json!({ "sections": sections }))])
}

pub(super) fn open_tv_with_home<'a>(
    cx: &'a mut TestAppContext,
    pages: Vec<(&'static str, Value)>,
) -> (Entity<TvShell>, Entity<Player>, &'a mut VisualTestContext) {
    let player = open_player(cx);
    cx.update(|cx| {
        let mut cache = HomeFeedCache::default();
        for (slug, page) in &pages {
            cache.insert_page(slug, page);
        }
        cx.set_global(cache);
        TvMode::global(cx).update(cx, |mode, cx| mode.set_on(true, cx));
    });
    let shell = cx.new(|cx| TvShell::new(player.clone(), cx));
    let harness = cx.new(|_| Harness {
        shell: shell.clone(),
    });
    let (_, cx) = cx.add_window_view(|window, cx| Root::new(harness, window, cx));
    cx.simulate_resize(size(px(1200.), px(800.)));
    draw(cx);
    (shell, player, cx)
}

pub(super) fn serve_album_tracks(cx: &mut TestAppContext) -> fake_tidal::FakeTidal {
    let server = connect_library(cx, |_| {});
    for album_id in 1..13 {
        let track_ids = (1..4).map(|number| album_id * 10 + number).collect();
        server.state().album_tracks.insert(album_id, track_ids);
    }
    server
}

pub(super) fn wait_for(cx: &mut VisualTestContext, selector: &'static str) {
    wait_until(cx, |cx| {
        draw(cx);
        cx.debug_bounds(selector).is_some()
    });
    draw(cx);
}

pub(super) fn draw(cx: &mut VisualTestContext) {
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

pub(super) fn press(cx: &mut VisualTestContext, keys: &str) {
    for key in keys.split_whitespace() {
        cx.simulate_keystrokes(key);
        draw(cx);
    }
}

pub(super) fn read_focus(shell: &Entity<TvShell>, cx: &mut VisualTestContext) -> Option<String> {
    shell.read_with(cx, |shell, _| shell.ring.current().map(|id| id.to_string()))
}
