use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::PlaylistView;
use crate::appearance::{render_tracked_text, DerivedTheme, TypeRole};
use crate::artwork::{to_tidal_image_url, ImageKind, TidalImage};
use crate::format::format_total_duration;
use crate::library::track_list::{render_page_column, HEADER_HEIGHT};
use crate::navigation::{format_playlist_count, resolve_creator_name};

const LONG_DESCRIPTION_LENGTH: usize = 120;

impl PlaylistView {
    pub(super) fn render_header(&self, theme: &DerivedTheme, cx: &mut Context<Self>) -> AnyElement {
        render_page_column()
            .h(px(HEADER_HEIGHT))
            .child(self.render_summary(theme))
            .child(self.render_controls(theme, cx))
            .into_any_element()
    }

    fn render_summary(&self, theme: &DerivedTheme) -> Div {
        let creator = if self.is_user_playlist {
            Some("You".to_string())
        } else {
            resolve_creator_name(&self.playlist)
        };
        let track_count = if self.is_loading {
            self.playlist.number_of_tracks
        } else {
            Some(self.tracks.len() as u32)
        };
        let count = format_playlist_count(track_count, self.playlist.number_of_videos);
        let count = match self.playlist.duration.filter(|duration| *duration > 0) {
            Some(duration) => format!("{count} ({})", format_total_duration(duration)),
            None => count,
        };
        let description = self.playlist.description.clone();
        let is_long_description = description
            .as_ref()
            .is_some_and(|text| text.chars().count() > LONG_DESCRIPTION_LENGTH);
        div()
            .px_8()
            .pt_8()
            .pb_8()
            .flex()
            .items_end()
            .gap(px(28.))
            .child(
                div()
                    .size(px(232.))
                    .flex_shrink_0()
                    .rounded_lg()
                    .overflow_hidden()
                    .bg(theme.bg_surface_hover)
                    .shadow_2xl()
                    .child(TidalImage::new(
                        self.playlist
                            .image
                            .as_deref()
                            .and_then(|id| to_tidal_image_url(id, 640)),
                        ImageKind::Playlist,
                    )),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .pb_1()
                    .min_w_0()
                    .max_h(px(232.))
                    .overflow_hidden()
                    .child(
                        div()
                            .text_size(px(12.))
                            .font_weight(TypeRole::LabelMedium.emphasized_weight())
                            .text_color(theme.text_secondary)
                            .child(render_tracked_text("PLAYLIST", 12., 0.1)),
                    )
                    .child(
                        div()
                            .text_size(px(42.))
                            .line_height(px(52.5))
                            .font_weight(TypeRole::DisplayMedium.emphasized_weight())
                            .text_color(theme.text_primary)
                            .line_clamp(2)
                            .child(self.playlist.title.clone()),
                    )
                    .when_some(creator, |this, creator| {
                        this.child(
                            div()
                                .mt_2()
                                .text_size(px(14.))
                                .font_weight(TypeRole::TitleSmall.emphasized_weight())
                                .text_color(theme.text_primary)
                                .truncate()
                                .child(creator),
                        )
                    })
                    .when_some(description, |this, description| {
                        this.child(
                            div()
                                .mt_1()
                                .max_w(px(800.))
                                .child(
                                    div()
                                        .text_size(px(14.))
                                        .line_height(px(20.))
                                        .font_weight(TypeRole::BodyMedium.weight())
                                        .text_color(theme.text_muted)
                                        .line_clamp(2)
                                        .child(description),
                                )
                                .when(is_long_description, |this| {
                                    this.child(
                                        div()
                                            .mt_1()
                                            .text_size(px(13.))
                                            .font_weight(TypeRole::LabelLarge.emphasized_weight())
                                            .text_color(theme.text_primary)
                                            .child("Read more"),
                                    )
                                }),
                        )
                    })
                    .child(
                        div()
                            .mt_2()
                            .text_size(px(12.))
                            .font_weight(TypeRole::LabelMedium.weight())
                            .text_color(theme.text_muted)
                            .child(render_tracked_text(&count.to_uppercase(), 12., 0.025)),
                    ),
            )
    }

    fn render_controls(&self, theme: &DerivedTheme, cx: &mut Context<Self>) -> Div {
        let player = self.player.read(cx);
        let is_this_source = player
            .source()
            .is_some_and(|source| source.id == self.playlist.uuid);
        let (play_icon, play_label) = match (is_this_source, player.is_playing()) {
            (true, true) => ("icons/pause-filled.svg", "Pause"),
            (true, false) => ("icons/play-filled.svg", "Resume"),
            (false, _) => ("icons/play-filled.svg", "Play"),
        };
        let button_hover = theme.bg_button.alpha(0.6);
        div()
            .px_8()
            .py_5()
            .flex()
            .items_center()
            .justify_between()
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(
                        div()
                            .id("playlist-play")
                            .flex()
                            .items_center()
                            .gap_2()
                            .px_6()
                            .py(px(10.))
                            .rounded_full()
                            .bg(theme.accent)
                            .shadow_lg()
                            .cursor_pointer()
                            .text_size(px(14.))
                            .font_weight(TypeRole::LabelLarge.emphasized_weight())
                            .text_color(theme.on_accent)
                            .child(
                                svg()
                                    .path(play_icon)
                                    .size(px(18.))
                                    .text_color(theme.on_accent),
                            )
                            .child(play_label)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if is_this_source {
                                    this.player.update(cx, |player, cx| player.toggle_play(cx));
                                } else {
                                    this.play_first(cx);
                                }
                            })),
                    )
                    .child(
                        div()
                            .id("playlist-shuffle")
                            .flex()
                            .items_center()
                            .gap_2()
                            .px_6()
                            .py(px(10.))
                            .rounded_full()
                            .bg(theme.bg_button.alpha(0.4))
                            .hover(move |style| style.bg(button_hover))
                            .cursor_pointer()
                            .text_size(px(14.))
                            .font_weight(TypeRole::LabelLarge.emphasized_weight())
                            .text_color(theme.text_primary)
                            .child(
                                svg()
                                    .path("icons/shuffle.svg")
                                    .size(px(18.))
                                    .text_color(theme.text_primary),
                            )
                            .child("Shuffle"),
                    ),
            )
            .child(self.render_actions(theme))
    }

    fn render_actions(&self, theme: &DerivedTheme) -> Div {
        let mut actions = Vec::new();
        if self.is_user_playlist {
            actions.push(("icons/pencil.svg", "Edit", false));
            actions.push(if self.playlist.is_public {
                ("icons/lock-open.svg", "Public", true)
            } else {
                ("icons/lock.svg", "Private", false)
            });
        } else {
            actions.push(("icons/heart.svg", "Add", false));
        }
        actions.push(("icons/share.svg", "Share", false));
        actions.push(("icons/ellipsis.svg", "More", false));
        let hover_text = theme.text_primary;
        div()
            .flex()
            .items_end()
            .gap_6()
            .children(actions.into_iter().map(|(icon, label, is_active)| {
                let color = if is_active {
                    theme.accent
                } else {
                    theme.text_muted
                };
                div()
                    .id(label)
                    .flex()
                    .flex_col()
                    .items_center()
                    .gap(px(6.))
                    .cursor_pointer()
                    .text_color(color)
                    .when(!is_active, |this| {
                        this.hover(move |style| style.text_color(hover_text))
                    })
                    .child(svg().path(icon).size(px(22.)).text_color(color))
                    .child(
                        div()
                            .text_size(px(11.))
                            .font_weight(TypeRole::LabelSmall.weight())
                            .child(label),
                    )
            }))
    }
}
