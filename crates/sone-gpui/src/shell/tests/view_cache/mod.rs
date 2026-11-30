mod fresh_frame;
mod freshness;
mod fullscreen;
mod redraws;
mod tooltips;

use std::time::Duration;

use fake_tidal::{FakeTidal, Fault};
use gpui_kit::{
    point, px, size, Entity, EntityId, Modifiers, Pixels, Point, ScrollDelta, ScrollEvent, Size,
    TestAppContext, VisualTestContext,
};
use sone_sync::{SyncMode, SyncScope};

use super::{build_layout, Layout};
use crate::artwork::ArtworkCache;
use crate::backend::AppState;
use crate::collection::test_support::{connect_library, wait_until, PLAYBACK_MANIFEST_QUERY};
use crate::navigation::AppView;
use crate::now_playing::test_support::make_tracks;
use crate::now_playing::{Drawer, DrawerTab};
use crate::playback::{PlaybackSource, Player};
use crate::redraw::count_renders;
use fresh_frame::settle;

const WINDOW_SIZE: Size<Pixels> = size(px(1400.), px(1200.));
const ROW_POSITION: Point<Pixels> = point(px(800.), px(900.));
const SIDEBAR_POSITION: Point<Pixels> = point(px(100.), px(330.));
const CARET_BLINK_INTERVAL: Duration = Duration::from_millis(500);

struct Fixture {
    layout: Entity<Layout>,
    player: Entity<Player>,
    _server: FakeTidal,
}

impl Fixture {
    fn show_favorites(&self, cx: &mut VisualTestContext) {
        self.layout
            .update(cx, |layout, cx| layout.navigate(AppView::Favorites, cx));
        wait_until(cx, |cx| {
            cx.update(|window, cx| window.draw(cx).clear(cx));
            cx.debug_bounds("track-row-3").is_some()
        });
        cx.run_until_parked();
    }

    fn play(&self, ids: &[u64], cx: &mut VisualTestContext) {
        let source = PlaybackSource {
            kind: "playlist".into(),
            id: "p0".into(),
            name: "Road".into(),
        };
        self.player.update(cx, |player, cx| {
            player.play_queue(make_tracks(ids), 0, source, cx)
        });
        wait_until(cx, |cx| {
            self.player
                .read_with(cx, |player, _| !player.is_start_pending())
        });
        self.player
            .update(cx, |player, cx| player.force_position(1., true, cx));
        cx.run_until_parked();
    }

    fn open_drawer(&self, tab: DrawerTab, cx: &mut VisualTestContext) {
        cx.update(|_, cx| {
            Drawer::global(cx).update(cx, |drawer, cx| {
                drawer.select_tab(tab, cx);
                drawer.set_open(true, cx);
            })
        });
        settle(cx);
    }

    fn list_cached_views(&self, cx: &VisualTestContext) -> [Vec<EntityId>; 4] {
        self.layout.read_with(cx, |layout, cx| {
            [
                vec![
                    layout.sidebar.entity_id(),
                    layout.sidebar.read(cx).panel().entity_id(),
                ],
                vec![layout.page_area.entity_id()],
                vec![layout.player_bar.entity_id()],
                vec![layout.drawer_view.entity_id()],
            ]
        })
    }

    fn count_renders(&self, cx: &mut VisualTestContext) -> [usize; 4] {
        let views = self.list_cached_views(cx);
        cx.update(|_, cx| {
            views.map(|view_ids| {
                view_ids
                    .into_iter()
                    .map(|view_id| count_renders(view_id, cx))
                    .sum()
            })
        })
    }

    fn list_redrawn(
        &self,
        cx: &mut VisualTestContext,
        change: impl FnOnce(&mut VisualTestContext),
    ) -> Vec<&'static str> {
        wait_until(cx, |cx| {
            cx.update(|window, cx| window.draw(cx).clear(cx));
            cx.run_until_parked();
            !cx.update(|_, cx| cx.global::<ArtworkCache>().has_pending_loads())
        });
        let previous_counts = self.count_renders(cx);
        change(cx);
        cx.run_until_parked();
        let counts = self.count_renders(cx);
        ["sidebar", "page", "player bar", "drawer"]
            .into_iter()
            .zip(previous_counts.into_iter().zip(counts))
            .filter(|(_, (previous_count, count))| count > previous_count)
            .map(|(name, _)| name)
            .collect()
    }
}

fn sync(cx: &mut VisualTestContext) {
    cx.update(|_, cx| {
        let collection = AppState::global(cx).collection.clone();
        let sync = collection.sync(SyncMode::Delta, SyncScope::All);
        AppState::global(cx).block_on(sync).ok();
    });
    cx.run_until_parked();
}

fn open(cx: &mut TestAppContext) -> (Fixture, &mut VisualTestContext) {
    let server = connect_library(cx, |_| {});
    server.fail_every(
        "GET",
        PLAYBACK_MANIFEST_QUERY,
        Fault::Status(404, "{}".into()),
    );
    for index in 0..12 {
        let (uuid, title) = (format!("p{index}"), format!("Playlist {index}"));
        server.state().add_playlist(&uuid, &title, &[]);
    }
    for id in 1..=40 {
        server.state().like("tracks", id);
    }
    cx.update(|cx| cx.set_reduce_motion(true));
    let (layout, cx) = build_layout(cx);
    cx.simulate_resize(WINDOW_SIZE);
    let player = layout.read_with(cx, |layout, _| layout.player.clone());
    let fixture = Fixture {
        layout,
        player,
        _server: server,
    };
    sync(cx);
    (fixture, cx)
}

fn click(selector: &'static str, cx: &mut VisualTestContext) {
    cx.run_until_parked();
    let bounds = cx.debug_bounds(selector).expect(selector);
    cx.simulate_click(bounds.center(), Modifiers::default());
}

fn scroll_back(cx: &mut VisualTestContext) {
    hover(ROW_POSITION, cx);
    cx.simulate_event(ScrollEvent {
        position: ROW_POSITION,
        delta: ScrollDelta::Pixels(point(px(0.), px(5000.))),
        ..Default::default()
    });
}

fn hover(position: Point<Pixels>, cx: &mut VisualTestContext) {
    cx.simulate_mouse_move(position, None, Modifiers::default());
}

fn scroll(position: Point<Pixels>, cx: &mut VisualTestContext) {
    hover(position, cx);
    cx.simulate_event(ScrollEvent {
        position,
        delta: ScrollDelta::Pixels(point(px(0.), px(-120.))),
        ..Default::default()
    });
}
