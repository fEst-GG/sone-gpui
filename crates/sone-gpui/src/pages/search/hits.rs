use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::SearchView;
use crate::appearance::DerivedTheme;
use crate::artwork::{to_tidal_image_url, ImageKind, TidalImage};
use crate::header::suggestions::DirectHit;
use crate::library::track_list::{
    format_artist_names, format_display_title, render_ai_badge, render_explicit_badge,
};
use crate::media_row::{MediaRow, RowStyle};
use crate::menu::{open_on_right_click, render_hover_more_button};
use crate::navigation::{AppView, PlaylistSummary, ViewSelected};
use crate::pages::item::resolve_artist_image;
use crate::pages::menu_target::build_hit_menu_target;
use crate::pages::play::play_single;
use crate::playback::ContentPrefs;

impl SearchView {
    pub(super) fn render_top_hit(
        &self,
        index: usize,
        hit: &DirectHit,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let group = SharedString::from(format!("top-hit-{index}"));
        let target = build_hit_menu_target(hit, cx);
        let more_button = render_hover_more_button(
            ElementId::NamedInteger("top-hit-more".into(), index as u64),
            group.clone(),
            target.clone(),
            theme,
        );
        let image = |image, kind| TidalImage::new(image, kind).rounded(px(4.));
        let mut badges = Vec::new();
        let (cover, title, subtitle, view) = match hit {
            DirectHit::Artist { id, name, picture } => (
                TidalImage::new(resolve_artist_image(picture, 160), ImageKind::Artist)
                    .circle()
                    .into_any_element(),
                name.clone(),
                "Artist".to_string(),
                Some(AppView::Artist {
                    artist_id: *id,
                    name: name.clone(),
                }),
            ),
            DirectHit::Album {
                id,
                title,
                cover,
                artist_name,
                is_ai,
            } => {
                if *is_ai {
                    badges.push(render_ai_badge(theme).into_any_element());
                }
                (
                    image(
                        cover.as_deref().and_then(|id| to_tidal_image_url(id, 80)),
                        ImageKind::Album,
                    )
                    .into_any_element(),
                    title.clone(),
                    format!(
                        "Album \u{b7} {}",
                        artist_name.as_deref().unwrap_or("Unknown")
                    ),
                    Some(AppView::Album {
                        album_id: *id,
                        title: title.clone(),
                    }),
                )
            }
            DirectHit::Playlist {
                uuid,
                title,
                image: cover,
                number_of_tracks,
            } => (
                image(
                    cover.as_deref().and_then(|id| to_tidal_image_url(id, 80)),
                    ImageKind::Playlist,
                )
                .into_any_element(),
                title.clone(),
                match number_of_tracks.filter(|count| *count > 0) {
                    Some(count) => format!("Playlist \u{b7} {count} tracks"),
                    None => "Playlist".to_string(),
                },
                Some(AppView::Playlist {
                    playlist: PlaylistSummary {
                        uuid: uuid.clone(),
                        title: title.clone(),
                        image: cover.clone(),
                        ..Default::default()
                    },
                    is_user_playlist: false,
                }),
            ),
            DirectHit::Track {
                track,
                album_id,
                album_title,
            } => {
                if track.explicit == Some(true) {
                    badges.push(render_explicit_badge(theme).into_any_element());
                }
                if track.ai == Some(true) {
                    badges.push(render_ai_badge(theme).into_any_element());
                }
                let cover = track
                    .album
                    .as_ref()
                    .and_then(|album| album.cover.as_deref())
                    .and_then(|id| to_tidal_image_url(id, 80));
                (
                    image(cover, ImageKind::Album).into_any_element(),
                    format_display_title(track),
                    format!("Track \u{b7} {}", format_artist_names(track)),
                    album_id.map(|album_id| {
                        AppView::focus_track(album_id, album_title.clone(), track.id)
                    }),
                )
            }
        };
        let (play_track, is_blocked) = match hit {
            DirectHit::Track { track, .. } => {
                (Some(track.clone()), ContentPrefs::current(cx).blocks(track))
            }
            _ => (None, false),
        };
        let player = self.player.clone();
        let row = MediaRow::new(("top-hit", index), RowStyle::TopHit, cover, title)
            .hover_group(group)
            .selector(format!("top-hit-{index}"))
            .cover_selector(format!("top-hit-cover-{index}"))
            .subtitle(subtitle)
            .with_round_cover(matches!(hit, DirectHit::Artist { .. }))
            .with_blocked(is_blocked)
            .when_some(play_track, |this, track| {
                this.on_play(move |_, cx| play_single(&player, (*track).clone(), cx))
            })
            .on_click(cx.listener(move |_, _, _, cx| {
                if let Some(view) = view.clone() {
                    cx.emit(ViewSelected(view));
                }
            }))
            .on_mouse_down(MouseButton::Right, open_on_right_click(target));
        badges
            .into_iter()
            .fold(row, |row, badge| row.badge(badge))
            .child(more_button)
            .into_any_element()
    }
}
