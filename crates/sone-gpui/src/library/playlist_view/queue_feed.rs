use gpui_kit::*;

use super::loading::request_page;
use super::PlaylistView;

impl PlaylistView {
    pub(super) fn feed_queue_after_release(&self, cx: &mut App) {
        let uuid = self.playlist.uuid.clone();
        let player = self.player.clone();
        let Some(mut queued_count) = player.read(cx).source_track_count("playlist", &uuid) else {
            return;
        };
        if !self.is_loading {
            return;
        }
        let mut offset = self.queued_offset.max(queued_count as u32);
        cx.spawn(async move |cx| loop {
            let request = cx.update(|cx| request_page(uuid.clone(), offset, cx));
            let page = match request.await {
                Ok(page) => page,
                Err(error) => {
                    log::warn!("[playlist] the queue stopped growing: {}", error.message);
                    return;
                }
            };
            let tracks: Vec<_> = page.items.into_iter().map(|item| item.track).collect();
            let track_count = tracks.len();
            let is_appended = player.update(cx, |player, cx| {
                player.append_to_source("playlist", &uuid, queued_count, tracks, cx)
            });
            offset += page.item_count;
            queued_count += track_count;
            let is_done = page.item_count == 0 || offset >= page.total_number_of_items;
            if is_done || !is_appended {
                return;
            }
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::base::Root;
    use gpui_kit::{AppContext, TestAppContext};

    use crate::collection::test_support::{connect_library, serve_next_stream, wait_until};
    use crate::library::playlist_view::sort_tests::make_view;
    use crate::library::playlist_view::tests::{make_tracks, Harness};
    use crate::playback::PlaybackSource;

    #[gpui_kit::test]
    fn a_playlist_left_while_loading_keeps_feeding_the_queue(cx: &mut TestAppContext) {
        let server = connect_library(cx, |_| {});
        let mut items: Vec<u64> = (1..=149).collect();
        items.push(1);
        server.state().add_playlist("p", "Road", &items);
        let first_page = server.hold_next("GET", "/playlists/p/items");
        let _second_page = server.hold_next("GET", "/playlists/p/items");
        let shown_view = make_view(cx, true);
        let harness = cx.new(|_| Harness {
            playlist_view: shown_view,
        });
        let (_, cx) = cx.add_window_view(|window, cx| Root::new(harness, window, cx));
        let view = make_view(cx, true);
        let player = view.read_with(cx, |view, _| view.player.clone());
        view.update(cx, |view, cx| view.load_tracks(cx));
        first_page.release();
        wait_until(cx, |_| server.held_count() == 0);
        wait_until(cx, |cx| {
            view.read_with(cx, |view, _| view.tracks.len() == 100)
        });
        serve_next_stream(&server);
        view.update(cx, |view, cx| view.play_from(0, cx));
        assert_eq!(player.read_with(cx, |player, _| player.queue_len()), 100);

        drop(view);

        wait_until(cx, |cx| {
            player.read_with(cx, |player, _| player.queue_len()) == 150
        });
    }

    #[gpui_kit::test]
    fn leaving_a_playlist_that_is_already_queued_adds_nothing(cx: &mut TestAppContext) {
        let server = connect_library(cx, |_| {});
        let items: Vec<u64> = (0..150).collect();
        server.state().add_playlist("p", "Road", &items);
        let _held_page = server.hold_next("GET", "/playlists/p/items");
        let shown_view = make_view(cx, true);
        let harness = cx.new(|_| Harness {
            playlist_view: shown_view,
        });
        let (_, cx) = cx.add_window_view(|window, cx| Root::new(harness, window, cx));
        let view = make_view(cx, true);
        let player = view.read_with(cx, |view, _| view.player.clone());
        let queue: Vec<_> = make_tracks().into_iter().take(150).collect();
        view.update(cx, |view, cx| view.load_tracks(cx));
        wait_until(cx, |_| server.held_count() == 0);
        let source = PlaybackSource {
            kind: "playlist".into(),
            id: "p".into(),
            name: "Road".into(),
        };
        player.update(cx, |player, cx| player.play_queue(queue, 0, source, cx));
        drop(view);

        wait_until(cx, |_| {
            server.requests_to("GET", "/playlists/p/items").len() == 2
        });
        let requests = server.requests_to("GET", "/playlists/p/items");
        assert_eq!(requests[1].query("offset"), "150");
    }
}
