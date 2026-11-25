use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::SearchView;
use crate::appearance::{DerivedTheme, TypeRole};
use crate::artwork::{to_tidal_image_url, ImageKind, TidalImage};
use crate::header::suggestions::DirectHit;
use crate::library::track_list::{
    format_artist_names, format_display_title, render_ai_badge, render_explicit_badge,
};
use crate::menu::{open_on_right_click, render_hover_more_button};
use crate::navigation::{AppView, PlaylistSummary, ViewSelected};
use crate::pages::item::resolve_artist_image;
use crate::pages::menu_target::build_hit_menu_target;
use crate::pages::play::play_single;
use crate::playback::{ContentPrefs, BLOCKED_OPACITY};

fn render_text(
    title: String,
    caption: String,
    theme: &DerivedTheme,
    badges: Vec<AnyElement>,
) -> Div {
    div()
        .flex_1()
        .min_w_0()
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .min_w_0()
                .child(
                    div()
                        .min_w_0()
                        .text_size(px(14.))
                        .line_height(px(20.))
                        .font_weight(TypeRole::BodyMedium.weight())
                        .text_color(theme.text_primary)
                        .truncate()
                        .child(title),
                )
                .children(badges),
        )
        .child(
            div()
                .text_size(px(12.))
                .line_height(px(16.))
                .text_color(theme.text_faint)
                .truncate()
                .child(caption),
        )
}

impl SearchView {
    pub(super) fn render_top_hit(
        &self,
        index: usize,
        hit: &DirectHit,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let group = SharedString::from(format!("top-hit-{index}"));
        let hover_bg = theme.border_subtle;
        let target = build_hit_menu_target(hit, cx);
        let more_button = render_hover_more_button(
            ElementId::NamedInteger("top-hit-more".into(), index as u64),
            group.clone(),
            target.clone(),
            theme,
        );
        let frame = div()
            .id(("top-hit", index))
            .debug_selector(|| format!("top-hit-{index}"))
            .group(group.clone())
            .flex()
            .items_center()
            .gap_4()
            .px_3()
            .py_3()
            .rounded_md()
            .cursor_pointer()
            .on_mouse_down(MouseButton::Right, open_on_right_click(target))
            .hover(move |style| style.bg(hover_bg));
        let thumbnail = |image: Option<SharedString>, kind: ImageKind, is_round: bool| {
            div()
                .size(px(48.))
                .flex_shrink_0()
                .overflow_hidden()
                .bg(theme.bg_surface_hover)
                .map(|this| {
                    if is_round {
                        this.rounded_full()
                    } else {
                        this.rounded(px(4.))
                    }
                })
                .child({
                    let image = TidalImage::new(image, kind);
                    if is_round {
                        image.circle()
                    } else {
                        image.rounded(px(4.))
                    }
                })
        };
        match hit {
            DirectHit::Artist { id, name, picture } => {
                let view = AppView::Artist {
                    artist_id: *id,
                    name: name.clone(),
                };
                frame
                    .child(thumbnail(
                        resolve_artist_image(picture, 160),
                        ImageKind::Artist,
                        true,
                    ))
                    .child(render_text(
                        name.clone(),
                        "Artist".to_string(),
                        theme,
                        Vec::new(),
                    ))
                    .child(more_button)
                    .on_click(cx.listener(move |_, _, _, cx| cx.emit(ViewSelected(view.clone()))))
                    .into_any_element()
            }
            DirectHit::Album {
                id,
                title,
                cover,
                artist_name,
                is_ai,
            } => {
                let view = AppView::Album {
                    album_id: *id,
                    title: title.clone(),
                };
                frame
                    .child(thumbnail(
                        cover.as_deref().and_then(|id| to_tidal_image_url(id, 80)),
                        ImageKind::Album,
                        false,
                    ))
                    .child(render_text(
                        title.clone(),
                        format!(
                            "Album \u{b7} {}",
                            artist_name.as_deref().unwrap_or("Unknown")
                        ),
                        theme,
                        if *is_ai {
                            vec![render_ai_badge(theme).into_any_element()]
                        } else {
                            Vec::new()
                        },
                    ))
                    .child(more_button)
                    .on_click(cx.listener(move |_, _, _, cx| cx.emit(ViewSelected(view.clone()))))
                    .into_any_element()
            }
            DirectHit::Playlist {
                uuid,
                title,
                image,
                number_of_tracks,
            } => {
                let view = AppView::Playlist {
                    playlist: PlaylistSummary {
                        uuid: uuid.clone(),
                        title: title.clone(),
                        image: image.clone(),
                        ..Default::default()
                    },
                    is_user_playlist: false,
                };
                let caption = match number_of_tracks.filter(|count| *count > 0) {
                    Some(count) => format!("Playlist \u{b7} {count} tracks"),
                    None => "Playlist".to_string(),
                };
                frame
                    .child(thumbnail(
                        image.as_deref().and_then(|id| to_tidal_image_url(id, 80)),
                        ImageKind::Playlist,
                        false,
                    ))
                    .child(render_text(title.clone(), caption, theme, Vec::new()))
                    .child(more_button)
                    .on_click(cx.listener(move |_, _, _, cx| cx.emit(ViewSelected(view.clone()))))
                    .into_any_element()
            }
            DirectHit::Track {
                track,
                album_id,
                album_title,
            } => {
                let view = album_id.map(|album_id| AppView::Album {
                    album_id,
                    title: album_title.clone(),
                });
                let play_track = track.clone();
                let cover = track
                    .album
                    .as_ref()
                    .and_then(|album| album.cover.as_deref())
                    .and_then(|id| to_tidal_image_url(id, 80));
                let mut badges = Vec::new();
                if track.explicit == Some(true) {
                    badges.push(render_explicit_badge(theme).into_any_element());
                }
                if track.ai == Some(true) {
                    badges.push(render_ai_badge(theme).into_any_element());
                }
                let is_blocked = ContentPrefs::current(cx).blocks(track);
                frame
                    .when(is_blocked, |this| this.opacity(BLOCKED_OPACITY))
                    .child(
                        div()
                            .id(("top-hit-play", index))
                            .relative()
                            .size(px(48.))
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
                                play_single(&this.player, (*play_track).clone(), cx);
                            })),
                    )
                    .child(render_text(
                        format_display_title(track),
                        format!("Track \u{b7} {}", format_artist_names(track)),
                        theme,
                        badges,
                    ))
                    .child(more_button)
                    .on_click(cx.listener(move |_, _, _, cx| {
                        if let Some(view) = view.clone() {
                            cx.emit(ViewSelected(view));
                        }
                    }))
                    .into_any_element()
            }
        }
    }
}
