mod row;

use gpui_kit::*;
use tidal_client::tidal_api::TidalTrack;

use super::requests::fetch_mix_tracks;
use super::scroll_area::{render_empty_state, render_scroll_area};
use crate::appearance::{DerivedTheme, ScrollGutter};
use crate::backend::AppState;
use crate::collection::Library;
use crate::menu::read_radio_id;
use crate::navigation::ViewSelected;
use crate::offline::Downloads;
use crate::pages::loading::LoadState;
use crate::pages::page::render_skeleton_bar;
use crate::playback::Player;
use crate::smooth_scroll::SmoothScroll;

const SKELETON_ROWS: usize = 8;
const TITLE_WIDTHS: [f32; SKELETON_ROWS] = [0.65, 0.45, 0.72, 0.55, 0.8, 0.5, 0.6, 0.4];
const ARTIST_WIDTHS: [f32; SKELETON_ROWS] = [0.5, 0.7, 0.4, 0.6, 0.35, 0.55, 0.45, 0.65];

pub struct SuggestedView {
    pub(super) player: Entity<Player>,
    track_id: Option<u64>,
    state: LoadState<Vec<TidalTrack>>,
    scroll_handle: ScrollHandle,
    smooth_scroll: SmoothScroll,
    gutter: ScrollGutter,
    _request: Option<Task<()>>,
    _player_observation: Subscription,
    _library_observation: Subscription,
    _downloads_observation: Subscription,
}

impl EventEmitter<ViewSelected> for SuggestedView {}

impl SuggestedView {
    pub fn new(player: Entity<Player>, cx: &mut Context<Self>) -> Self {
        let scroll_handle = ScrollHandle::new();
        let mut view = Self {
            track_id: None,
            state: LoadState::Loading,
            smooth_scroll: SmoothScroll::new(&scroll_handle),
            gutter: ScrollGutter::default(),
            scroll_handle,
            _request: None,
            _player_observation: cx.observe(&player, |this, _, cx| {
                this.follow_track(cx);
                cx.notify();
            }),
            _library_observation: cx.observe(&Library::global(cx), |_, _, cx| cx.notify()),
            _downloads_observation: cx.observe(&Downloads::global(cx), |_, _, cx| cx.notify()),
            player,
        };
        view.follow_track(cx);
        view
    }

    fn follow_track(&mut self, cx: &mut Context<Self>) {
        let track = self.player.read(cx).current_track().cloned();
        let Some(track) = track else {
            return;
        };
        if self.track_id == Some(track.id) {
            return;
        }
        self.track_id = Some(track.id);
        self.gutter.unpin();
        let Some(mix_id) = read_radio_id(track.mixes.as_ref()) else {
            self.state = LoadState::Ready(Vec::new());
            self._request = None;
            return;
        };
        self.state = LoadState::Loading;
        let state = AppState::global(cx);
        let request = state.spawn(fetch_mix_tracks(state.tidal_client.clone(), mix_id));
        self._request = Some(cx.spawn(async move |this, cx| {
            let result = request.await.map_err(Into::into).and_then(|result| result);
            this.update(cx, |this, cx| {
                if this.track_id == Some(track.id) {
                    this.state = LoadState::from_result(result);
                    cx.notify();
                }
            })
            .ok();
        }));
    }
}

impl Render for SuggestedView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        let content = match &self.state {
            LoadState::Loading => render_skeleton(&theme).into_any_element(),
            LoadState::Ready(tracks) if !tracks.is_empty() => {
                let tracks = tracks.clone();
                self.render_rows(&tracks, &theme, cx).into_any_element()
            }
            _ => render_empty_state(
                "icons/sparkles.svg",
                "No suggested tracks available for this track",
                &theme,
            )
            .into_any_element(),
        };
        render_scroll_area(
            "suggested-scroll",
            &self.scroll_handle,
            &self.smooth_scroll,
            &self.gutter,
            content,
            &theme,
        )
    }
}

fn render_skeleton(theme: &DerivedTheme) -> Div {
    div()
        .debug_selector(|| "suggested-skeleton".to_string())
        .flex()
        .flex_col()
        .gap_0p5()
        .children((0..SKELETON_ROWS).map(|index| {
            div()
                .flex()
                .items_center()
                .gap_3()
                .px_3()
                .py_2()
                .child(
                    div()
                        .size(px(40.))
                        .flex_shrink_0()
                        .rounded(px(4.))
                        .bg(theme.hl_med),
                )
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(6.))
                        .child(render_skeleton_bar(
                            relative(TITLE_WIDTHS[index]),
                            13.,
                            theme.hl_med,
                        ))
                        .child(render_skeleton_bar(
                            relative(ARTIST_WIDTHS[index]),
                            11.,
                            theme.hl_faint,
                        )),
                )
        }))
}
