use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::{Row, SearchBar};
use crate::appearance::{DerivedTheme, TypeRole};
use crate::artwork::{to_tidal_image_url, ImageKind, TidalImage};
use crate::header::suggestions::DirectHit;
use crate::library::track_list::{
    format_artist_names, format_display_title, render_ai_badge, render_explicit_badge,
};
use crate::pages::item::artist_image;

const ROW_IMAGE_SIZE: f32 = 48.;

fn render_more_button(
    id: ElementId,
    group: SharedString,
    theme: &DerivedTheme,
) -> impl IntoElement {
    let hover_text = theme.text_primary;
    div()
        .id(id)
        .p(px(4.))
        .flex_shrink_0()
        .rounded_full()
        .text_color(theme.text_faint)
        .invisible()
        .group_hover(group, |style| style.visible())
        .cursor_pointer()
        .hover(move |style| style.text_color(hover_text))
        .child(
            svg()
                .path("icons/ellipsis.svg")
                .size(px(16.))
                .text_color(theme.text_faint),
        )
}

fn render_row_frame(index: usize, is_highlighted: bool, theme: &DerivedTheme) -> Stateful<Div> {
    let hover_bg = theme.border_subtle;
    div()
        .id(("search-row", index))
        .debug_selector(|| format!("search-row-{index}"))
        .group(SharedString::from(format!("search-row-{index}")))
        .flex()
        .items_center()
        .gap_3()
        .px_3()
        .py_3()
        .cursor_pointer()
        .when(is_highlighted, |this| this.bg(hover_bg))
        .hover(move |style| style.bg(hover_bg))
}

fn render_caption(text: String, theme: &DerivedTheme) -> Div {
    div()
        .text_size(px(11.))
        .line_height(px(16.))
        .font_weight(TypeRole::BodySmall.weight())
        .text_color(theme.text_faint)
        .truncate()
        .child(text)
}

fn render_title(text: String, size: f32, theme: &DerivedTheme) -> Div {
    div()
        .min_w_0()
        .text_size(px(size))
        .line_height(px(20.))
        .font_weight(TypeRole::BodyMedium.weight())
        .text_color(theme.text_primary)
        .truncate()
        .child(text)
}

impl SearchBar {
    pub(super) fn render_row(
        &self,
        index: usize,
        row: &Row,
        is_highlighted: bool,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let group = SharedString::from(format!("search-row-{index}"));
        let activate = row.clone();
        let frame = render_row_frame(index, is_highlighted, theme)
            .on_click(cx.listener(move |this, _, _, cx| this.activate(activate.clone(), cx)));
        match row {
            Row::History(query) => {
                let removed = query.clone();
                frame
                    .child(
                        svg()
                            .path("icons/clock.svg")
                            .size(px(15.))
                            .flex_shrink_0()
                            .text_color(theme.text_faint),
                    )
                    .child(render_title(query.clone(), 13., theme).flex_1())
                    .child(
                        div()
                            .id(("search-forget", index))
                            .p(px(2.))
                            .flex_shrink_0()
                            .child(
                                svg()
                                    .path("icons/x.svg")
                                    .size(px(14.))
                                    .text_color(theme.text_faint),
                            )
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.forget(&removed, cx);
                            })),
                    )
                    .into_any_element()
            }
            Row::Text(suggestion) => {
                let removed = suggestion.query.clone();
                frame
                    .py(px(10.))
                    .child(
                        svg()
                            .path(if suggestion.is_history {
                                "icons/clock.svg"
                            } else {
                                "icons/search.svg"
                            })
                            .size(px(15.))
                            .flex_shrink_0()
                            .text_color(theme.text_faint),
                    )
                    .child(render_title(suggestion.query.clone(), 13., theme))
                    .when(suggestion.is_history, |this| {
                        this.child(
                            div()
                                .id(("search-forget", index))
                                .ml_auto()
                                .p(px(2.))
                                .flex_shrink_0()
                                .child(
                                    svg()
                                        .path("icons/x.svg")
                                        .size(px(14.))
                                        .text_color(theme.text_faint),
                                )
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.forget(&removed, cx);
                                })),
                        )
                    })
                    .into_any_element()
            }
            Row::ViewAll => div()
                .id("search-view-all")
                .w_full()
                .py(px(10.))
                .border_t_1()
                .border_color(theme.border_subtle)
                .text_center()
                .text_size(px(12.))
                .font_weight(TypeRole::LabelMedium.emphasized_weight())
                .text_color(theme.accent)
                .cursor_pointer()
                .when(is_highlighted, |this| this.bg(theme.hl_faint))
                .hover({
                    let hover_bg = theme.hl_faint;
                    move |style| style.bg(hover_bg)
                })
                .child("View all results")
                .on_click(cx.listener(|this, _, _, cx| this.activate(Row::ViewAll, cx)))
                .into_any_element(),
            Row::Hit(hit_index) => match self.suggestions.hits.get(*hit_index) {
                Some(hit) => self.render_hit(frame, *hit_index, hit, group, theme, cx),
                None => div().into_any_element(),
            },
        }
    }

    fn render_hit(
        &self,
        frame: Stateful<Div>,
        hit_index: usize,
        hit: &DirectHit,
        group: SharedString,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let thumbnail = |image, kind, round: bool| {
            div()
                .size(px(ROW_IMAGE_SIZE))
                .flex_shrink_0()
                .overflow_hidden()
                .bg(theme.bg_surface_hover)
                .map(|this| {
                    if round {
                        this.rounded_full()
                    } else {
                        this.rounded(px(4.))
                    }
                })
                .child({
                    let image = TidalImage::new(image, kind);
                    if round {
                        image.circle()
                    } else {
                        image.rounded(px(4.))
                    }
                })
        };
        let more = render_more_button(
            ElementId::NamedInteger("search-more".into(), hit_index as u64),
            group.clone(),
            theme,
        );
        match hit {
            DirectHit::Artist { name, picture, .. } => frame
                .child(thumbnail(
                    artist_image(picture, 160),
                    ImageKind::Artist,
                    true,
                ))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(render_title(name.clone(), 14., theme))
                        .child(render_caption("Artist".to_string(), theme)),
                )
                .child(more)
                .into_any_element(),
            DirectHit::Album {
                title,
                cover,
                artist_name,
                is_ai,
                ..
            } => frame
                .child(thumbnail(
                    cover.as_deref().and_then(|id| to_tidal_image_url(id, 80)),
                    ImageKind::Album,
                    false,
                ))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.))
                                .min_w_0()
                                .child(render_title(title.clone(), 14., theme))
                                .when(*is_ai, |this| this.child(render_ai_badge(theme))),
                        )
                        .child(render_caption(
                            format!(
                                "Album \u{b7} {}",
                                artist_name.as_deref().unwrap_or("Unknown")
                            ),
                            theme,
                        )),
                )
                .child(more)
                .into_any_element(),
            DirectHit::Track {
                track, album_id, ..
            } => {
                let cover = track
                    .album
                    .as_ref()
                    .and_then(|album| album.cover.as_deref())
                    .and_then(|id| to_tidal_image_url(id, 80));
                frame
                    .when(album_id.is_none(), |this| this.cursor_default())
                    .child(
                        div()
                            .id(("search-play", hit_index))
                            .relative()
                            .size(px(ROW_IMAGE_SIZE))
                            .flex_shrink_0()
                            .rounded(px(4.))
                            .overflow_hidden()
                            .bg(theme.bg_surface_hover)
                            .child(TidalImage::new(cover, ImageKind::Album).rounded(px(4.)))
                            .child(
                                div()
                                    .absolute()
                                    .inset_0()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .bg(rgba(0x00000066))
                                    .invisible()
                                    .group_hover(group, |style| style.visible())
                                    .child(
                                        svg()
                                            .path("icons/play-filled.svg")
                                            .size(px(16.))
                                            .text_color(rgb(0xffffff)),
                                    ),
                            )
                            .on_click(cx.listener(move |this, _, _, cx| {
                                cx.stop_propagation();
                                this.play_hit(hit_index, cx);
                            })),
                    )
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(6.))
                                    .min_w_0()
                                    .child(render_title(format_display_title(track), 14., theme))
                                    .when(track.explicit == Some(true), |this| {
                                        this.child(render_explicit_badge(theme))
                                    })
                                    .when(track.ai == Some(true), |this| {
                                        this.child(render_ai_badge(theme))
                                    }),
                            )
                            .child(render_caption(
                                format!("Track \u{b7} {}", format_artist_names(track)),
                                theme,
                            )),
                    )
                    .child(more)
                    .into_any_element()
            }
            DirectHit::Playlist {
                title,
                image,
                number_of_tracks,
                ..
            } => frame
                .child(thumbnail(
                    image.as_deref().and_then(|id| to_tidal_image_url(id, 80)),
                    ImageKind::Playlist,
                    false,
                ))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(render_title(title.clone(), 14., theme))
                        .child(render_caption(
                            match number_of_tracks.filter(|count| *count > 0) {
                                Some(count) => format!("Playlist \u{b7} {count} tracks"),
                                None => "Playlist".to_string(),
                            },
                            theme,
                        )),
                )
                .child(more)
                .into_any_element(),
        }
    }
}
