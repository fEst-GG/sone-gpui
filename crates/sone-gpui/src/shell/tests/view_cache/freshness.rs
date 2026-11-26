use std::time::Duration;

use gpui_kit::{
    div, px, size, AppContext, Context, Entity, IntoElement, ParentElement, Render, TestAppContext,
    VisualTestContext, Window,
};
use serde_json::json;
use sone_store::{
    Favorite, FolderContents, FolderEntry, FolderItem, LibraryStore, OfflineCollection, Playlist,
    ROOT_FOLDER_ID,
};
use tidal_client::tidal_api::FavoriteKind;

use super::fresh_frame::{assert_fresh, run_recorded, LaidOutTexts};
use super::{
    click, hover, open, scroll, scroll_back, sync, Fixture, ROW_POSITION, SIDEBAR_POSITION,
};
use crate::appearance::{apply_theme, PRESET_THEMES};
use crate::backend::AppState;
use crate::collection::test_support::{sync_library, wait_until};
use crate::collection::Library;
use crate::navigation::FeedUnseen;
use crate::now_playing::test_support::make_tracks;
use crate::now_playing::{Drawer, DrawerTab};
use crate::offline::Downloads;
use crate::pages::CurrentUser;
use crate::playback::{GaplessSettings, Player, Repeat};
use crate::shell::page_area::PageContent;
use crate::shell::tests::make_second_view;
use crate::shortcuts_modal::ShortcutsModal;

const HEART_ID: &str = "3";

struct StatePage {
    player: Entity<Player>,
}

impl Render for StatePage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let player = self.player.read(cx);
        let track_id = player.current_track().map(|track| track.id);
        let is_playing = player.is_playing();
        let library = Library::global(cx);
        let is_liked = library.read(cx).is_favorite(FavoriteKind::Track, HEART_ID);
        let is_playable = Downloads::global(cx).read(cx).is_playable(1, cx);
        let is_downloaded = Downloads::global(cx)
            .read(cx)
            .is_enabled(&OfflineCollection::LovedTracks);
        let is_signed_in = cx
            .try_global::<CurrentUser>()
            .is_some_and(|user| user.0.is_some());
        div().child(format!(
            "track {track_id:?} {is_playing} liked {is_liked} playable {is_playable} downloaded {is_downloaded} user {is_signed_in}"
        ))
    }
}

fn store_playlists(store: &LibraryStore, count: usize) {
    let entries = (0..count)
        .map(|index| FolderEntry {
            item: FolderItem::Playlist(Playlist {
                uuid: format!("p{index}"),
                title: format!("Playlist {index}"),
                number_of_tracks: Some(1),
                creator_id: Some(1),
                ..Playlist::default()
            }),
            added_at: String::new(),
        })
        .collect();
    store
        .replace_folders(&[FolderContents {
            folder_id: ROOT_FOLDER_ID.into(),
            entries,
        }])
        .unwrap();
}

fn store_loved_tracks(store: &LibraryStore, count: u64) {
    let favorites: Vec<Favorite> = (1..=count)
        .map(|id| Favorite {
            id: id.to_string(),
            added_at: format!("2026-{id}"),
            item: json!({
                "id": id,
                "title": format!("Song {id}"),
                "duration": 180,
                "artist": { "id": 1, "name": "Artist" },
            }),
        })
        .collect();
    store
        .upsert_favorites(FavoriteKind::Track, &favorites)
        .unwrap();
}

impl Fixture {
    fn show_state_page(&self, cx: &mut VisualTestContext) {
        let player = self.player.clone();
        let page = cx.new(|_| StatePage { player });
        self.layout.update(cx, |layout, cx| {
            layout.page_area.update(cx, |page_area, cx| {
                page_area.show(Some(PageContent::Scrolled(page.into())), cx)
            })
        });
        cx.run_until_parked();
    }
}

type Action = fn(&Fixture, &mut VisualTestContext);

const PLAYER_ACTIONS: [(&str, Action); 9] = [
    ("play", |fixture, cx| fixture.play(&[1, 2, 3], cx)),
    ("pause", |fixture, cx| {
        fixture
            .player
            .update(cx, |player, cx| player.toggle_play(cx))
    }),
    ("position", |fixture, cx| {
        fixture
            .player
            .update(cx, |player, cx| player.force_position(61., true, cx))
    }),
    ("polled position", |fixture, cx| {
        fixture
            .player
            .update(cx, |player, cx| player.apply_polled_position(122., cx))
    }),
    ("next track", |fixture, cx| {
        fixture.player.update(cx, |player, cx| player.play_next(cx))
    }),
    ("queue", |fixture, cx| {
        fixture
            .player
            .update(cx, |player, cx| player.add_to_queue(make_tracks(&[9]), cx))
    }),
    ("modes", |fixture, cx| {
        fixture.player.update(cx, |player, cx| {
            player.toggle_shuffle(cx);
            player.set_repeat(Repeat::One, cx);
        })
    }),
    ("volume", |fixture, cx| {
        fixture
            .player
            .update(cx, |player, cx| player.set_volume(0.2, cx))
    }),
    ("locked volume", |fixture, cx| {
        let settings = GaplessSettings {
            is_gapless: false,
            is_exclusive: true,
            is_bit_perfect: true,
        };
        fixture
            .player
            .update(cx, |player, cx| player.apply_gapless_settings(settings, cx))
    }),
];

const LIBRARY_ACTIONS: [(&str, Action); 10] = [
    ("sync", |_, cx| {
        sync_library(cx, |store| {
            store_playlists(store, 14);
            store_loved_tracks(store, 44);
        })
    }),
    ("unlike", |_, cx| {
        sync_library(cx, |store| {
            let id = HEART_ID.to_string();
            store.remove_favorites(FavoriteKind::Track, &[id]).unwrap();
        })
    }),
    ("like", |_, cx| {
        sync_library(cx, |store| store_loved_tracks(store, 44))
    }),
    ("offline", |_, cx| {
        cx.update(|_, cx| AppState::global(cx).http.block("no route"));
        let is_unreachable = |cx: &mut VisualTestContext| {
            cx.update(|_, cx| Library::global(cx).read(cx).is_unreachable())
        };
        sync(cx);
        wait_until(cx, is_unreachable);
    }),
    ("download", |_, cx| {
        let downloads = cx.update(|_, cx| Downloads::global(cx));
        let collection = OfflineCollection::LovedTracks;
        downloads.update(cx, |downloads, cx| {
            downloads.set_enabled(collection, true, cx).detach()
        });
        wait_until(cx, |cx| {
            downloads.read_with(cx, |downloads, _| {
                downloads.is_enabled(&OfflineCollection::LovedTracks)
            })
        });
    }),
    ("unseen feed", |_, cx| {
        cx.update(|_, cx| {
            FeedUnseen::global(cx).update(cx, |feed_unseen, cx| feed_unseen.set_count(3, cx))
        })
    }),
    ("signed in", |fixture, cx| {
        fixture
            .layout
            .update(cx, |layout, cx| layout.set_user_id(1, cx))
    }),
    ("theme", |_, cx| {
        cx.update(|_, cx| apply_theme(PRESET_THEMES[3], cx));
        cx.update(|_, cx| cx.refresh_windows());
    }),
    ("collapsed sidebar", |_, cx| {
        click("library-collapse", cx);
    }),
    ("resize", |_, cx| {
        cx.simulate_resize(size(px(1200.), px(1000.)))
    }),
];

const SHELL_ACTIONS: [(&str, Action); 33] = [
    ("sort menu", |_, cx| click("library-sort", cx)),
    ("sort option", |_, cx| click("sort-option-Alphabetical", cx)),
    ("grid view", |_, cx| click("view-option-Grid", cx)),
    ("list view", |_, cx| {
        click("library-sort", cx);
        click("view-option-List", cx);
    }),
    ("enlarged library", |_, cx| click("library-enlarge", cx)),
    ("full screen library", |_, cx| {
        click("library-fullscreen", cx)
    }),
    ("left full screen", |_, cx| click("library-fullscreen", cx)),
    ("reduced library", |_, cx| click("library-enlarge", cx)),
    ("pin", |_, cx| {
        cx.update(|_, cx| {
            Library::global(cx).update(cx, |library, cx| library.toggle_pin("playlist-p2", cx))
        })
    }),
    ("chip", |_, cx| click("library-chip-albums", cx)),
    ("cleared chip", |_, cx| click("library-chip-clear", cx)),
    ("downloaded chip", |_, cx| {
        click("library-chip-downloaded", cx)
    }),
    ("cleared downloaded chip", |_, cx| {
        click("library-chip-clear", cx)
    }),
    ("library search", |_, cx| {
        click("library-search", cx);
        cx.simulate_input("list");
    }),
    ("cleared library search", |_, cx| {
        click("library-search-clear", cx)
    }),
    ("favorites", Fixture::show_favorites),
    ("row hover", |_, cx| hover(ROW_POSITION, cx)),
    ("shortcuts over a hovered row", |_, cx| {
        cx.update(|_, cx| ShortcutsModal::global(cx).update(cx, |modal, cx| modal.open(cx)))
    }),
    ("closed shortcuts", |_, cx| {
        cx.update(|_, cx| ShortcutsModal::global(cx).update(cx, |modal, cx| modal.dismiss(cx)))
    }),
    ("sidebar hover", |_, cx| hover(SIDEBAR_POSITION, cx)),
    ("page scroll", |_, cx| scroll(ROW_POSITION, cx)),
    ("sidebar scroll", |_, cx| scroll(SIDEBAR_POSITION, cx)),
    ("filter", |_, cx| {
        scroll_back(cx);
        click("filter-input", cx);
        cx.simulate_input("song");
    }),
    ("filter caret", |_, cx| {
        cx.simulate_keystrokes("shift-left shift-left")
    }),
    ("applied filter", |_, cx| {
        cx.executor().advance_clock(Duration::from_secs(1))
    }),
    ("profile", |fixture, cx| {
        fixture.layout.update(cx, |layout, cx| {
            layout.navigate(make_second_view(), cx);
        })
    }),
    ("back", |_, cx| click("header-back", cx)),
    ("forward", |_, cx| click("header-forward", cx)),
    ("search", |_, cx| {
        cx.simulate_keystrokes("ctrl-k");
        cx.simulate_input("daft");
    }),
    ("search caret", |_, cx| cx.simulate_keystrokes("shift-left")),
    ("queue drawer", |fixture, cx| {
        fixture.open_drawer(DrawerTab::Queue, cx)
    }),
    ("credits drawer", |fixture, cx| {
        fixture.open_drawer(DrawerTab::Credits, cx)
    }),
    ("closed drawer", |_, cx| {
        cx.update(|_, cx| Drawer::global(cx).update(cx, |drawer, cx| drawer.close(cx)))
    }),
];

fn check_actions(
    actions: &[(&str, Action)],
    prepare: impl Fn(&Fixture, &mut VisualTestContext) + std::panic::RefUnwindSafe,
) {
    run_recorded(|cx: &mut TestAppContext, texts: &LaidOutTexts| {
        let (fixture, cx) = open(cx);
        fixture.play(&[4, 5], cx);
        prepare(&fixture, cx);
        assert_fresh("start", texts, cx);
        for (label, action) in actions {
            action(&fixture, cx);
            assert_fresh(label, texts, cx);
        }
    });
}

#[test]
fn the_player_shows_everywhere_at_once() {
    check_actions(&PLAYER_ACTIONS, Fixture::show_state_page);
    check_actions(&PLAYER_ACTIONS, Fixture::show_favorites);
    check_actions(&PLAYER_ACTIONS, |fixture, cx| {
        fixture.open_drawer(DrawerTab::Queue, cx)
    });
}

#[test]
fn the_library_shows_everywhere_at_once() {
    check_actions(&LIBRARY_ACTIONS, Fixture::show_state_page);
    check_actions(&LIBRARY_ACTIONS, Fixture::show_favorites);
    check_actions(&LIBRARY_ACTIONS, |fixture, cx| {
        fixture.open_drawer(DrawerTab::Queue, cx)
    });
}

#[test]
fn the_shell_shows_every_interaction_at_once() {
    check_actions(&SHELL_ACTIONS, |_, _| {});
}
