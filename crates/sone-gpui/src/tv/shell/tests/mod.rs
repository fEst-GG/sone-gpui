mod navigation;
mod now_playing;
mod window;

use gpui_kit::base::Root;
use gpui_kit::{
    div, px, size, AppContext, Context, Entity, IntoElement, ParentElement, Render, Styled,
    TestAppContext, VisualTestContext, Window,
};
use serde_json::{json, Value};

use super::TvShell;
use crate::pages::test_support::open_player;
use crate::pages::HomeFeedCache;
use crate::playback::Player;
use crate::tv::TvMode;

struct Harness {
    shell: Entity<TvShell>,
}

impl Render for Harness {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full().child(self.shell.clone())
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
    let player = open_player(cx);
    cx.update(|cx| {
        let mut cache = HomeFeedCache::default();
        cache.insert_page("static", &json!({ "sections": sections }));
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
