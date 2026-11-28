use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::{ArtistTracksView, LOAD_MORE_DISTANCE, SKELETON_ROWS, TITLE};
use crate::appearance::{DerivedTheme, TypeRole};
use crate::empty_state::{EmptySize, EmptyState};
use crate::library::track_rows::{
    render_track_header, render_track_row, RowContent, RowPlayback, TrackColumns,
};
use crate::pages::controls::render_source_buttons;
use crate::pages::detail_header::{is_scrolled_under, render_collapse_probe};
use crate::pages::loading::LoadState;
use crate::pages::page::{
    animate_pulse, render_page_container, render_page_root, render_skeleton_bar,
};

impl ArtistTracksView {
    fn render_skeleton(&self, theme: &DerivedTheme) -> Div {
        render_page_container()
            .child(
                div().px_8().pt_6().pb_4().child(
                    div()
                        .debug_selector(|| "skeleton-tracks-title".into())
                        .mb_6()
                        .child(render_skeleton_bar(
                            px(192.).into(),
                            32.,
                            theme.bg_surface_hover,
                        )),
                ),
            )
            .child(
                div()
                    .px_8()
                    .flex()
                    .flex_col()
                    .gap_1()
                    .children((0..SKELETON_ROWS).map(|index| {
                        div()
                            .debug_selector(move || format!("skeleton-tracks-row-{index}"))
                            .child(animate_pulse(
                                div()
                                    .h(px(56.))
                                    .rounded(px(4.))
                                    .bg(theme.bg_surface_hover.alpha(0.5)),
                            ))
                    })),
            )
    }
}

impl Render for ArtistTracksView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        if self.has_more && self.scroll.is_near_bottom(LOAD_MORE_DISTANCE) {
            cx.defer_in(window, |this, _, cx| this.load_more(cx));
        }
        let root = render_page_root(&theme);
        match &self.state {
            LoadState::Loading => {
                return root.child(self.render_skeleton(&theme)).into_any_element()
            }
            LoadState::Failed(error) => {
                return root
                    .h_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        div()
                            .text_center()
                            .px_8()
                            .child(
                                div()
                                    .text_size(px(18.))
                                    .font_weight(TypeRole::TitleMedium.emphasized_weight())
                                    .text_color(theme.text_primary)
                                    .child("Couldn't load tracks"),
                            )
                            .child(
                                div()
                                    .mt_4()
                                    .max_w(px(448.))
                                    .text_size(px(14.))
                                    .text_color(theme.text_muted)
                                    .child(error.message.clone()),
                            ),
                    )
                    .into_any_element()
            }
            LoadState::Ready(()) => {}
        }
        let player = self.player.read(cx);
        let current_id = player.current_track().map(|track| track.id);
        let is_playing = player.is_playing();
        let source_id = self.source_id();
        let is_this_source = player
            .source()
            .is_some_and(|source| source.is_from("artist-tracks", &source_id));
        let columns = TrackColumns::PLAYLIST;
        let mut list = div().px_8().pb_8();
        if self.tracks.is_empty() {
            list = list.child(
                EmptyState::new("No tracks available")
                    .size(EmptySize::Large)
                    .message("This artist doesn't have any popular tracks yet.")
                    .selector("artist-tracks-empty"),
            );
        } else {
            list = list
                .relative()
                .child(self.tracks_size.probe())
                .child(render_track_header(columns, &theme, cx));
            for (index, track) in self.tracks.iter().enumerate() {
                let is_active = is_this_source && current_id == Some(track.id);
                let track_id = track.id;
                let row = render_track_row(
                    RowContent::new(index, track),
                    columns,
                    RowPlayback {
                        player: self.player.clone(),
                        is_active,
                        is_playing_here: is_active && is_playing,
                    },
                    &theme,
                    cx,
                    move |this: &mut Self, _, _, cx| this.play(Some(track_id), false, cx),
                );
                list = list.child(self.focus.render_centered_row(
                    row,
                    track_id,
                    &self.scroll.0,
                    &theme,
                ));
            }
            if self.is_loading_more {
                for _ in 0..5 {
                    list = list.child(crate::library::track_list::render_skeleton_row(
                        false, &theme, cx,
                    ));
                }
            }
        }
        let header_height = self.header_size.get().map(|size| f32::from(size.height));
        let is_collapsed =
            header_height.is_some_and(|height| is_scrolled_under(&self.scroll.0, height));
        root.relative()
            .child(
                render_page_container()
                    .child(
                        div()
                            .relative()
                            .child(
                                div()
                                    .px_8()
                                    .pt_6()
                                    .pb_4()
                                    .child(
                                        div()
                                            .mb_1()
                                            .text_size(px(32.))
                                            .line_height(px(40.))
                                            .font_weight(
                                                TypeRole::HeadlineLarge.emphasized_weight(),
                                            )
                                            .text_color(theme.text_primary)
                                            .child(TITLE),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(14.))
                                            .text_color(theme.text_muted)
                                            .child(self.artist_name.clone()),
                                    ),
                            )
                            .child(div().px_8().py_4().child(render_source_buttons(
                                "artist-tracks",
                                ("artist-tracks", &source_id),
                                &self.player,
                                cx,
                                |this: &mut Self, cx| this.play(None, false, cx),
                                |this: &mut Self, cx| this.play(None, true, cx),
                            )))
                            .child(self.header_size.probe()),
                    )
                    .child(list),
            )
            .when_some(header_height.filter(|_| is_collapsed), |this, height| {
                this.child(self.render_sticky_header(height, &theme, cx))
            })
            .children(header_height.map(|height| {
                render_collapse_probe(
                    &self.scroll.0,
                    height,
                    is_collapsed,
                    self.scroll.0.offset().y,
                )
            }))
            .into_any_element()
    }
}
