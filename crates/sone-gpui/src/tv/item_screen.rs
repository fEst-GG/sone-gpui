use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::button::{render_button, ButtonStyle};
use super::focus::FocusRing;
use super::TvRequest;
use crate::appearance::{DerivedTheme, TypeRole};
use crate::navigation::AppView;
use crate::pages::play::{play_media, MediaTarget};
use crate::playback::Player;

pub struct TvItemScreen {
    view: AppView,
    player: Entity<Player>,
    ring: FocusRing,
}

impl EventEmitter<TvRequest> for TvItemScreen {}

impl TvItemScreen {
    pub fn new(view: AppView, player: Entity<Player>, ring: FocusRing) -> Self {
        Self { view, player, ring }
    }

    fn play(&mut self, cx: &mut Context<Self>) {
        let Some(target) = resolve_media_target(&self.view) else {
            return;
        };
        play_media(
            target,
            self.view.title().to_string(),
            self.player.clone(),
            cx,
        );
        cx.emit(TvRequest::ShowNowPlaying);
    }
}

fn resolve_media_target(view: &AppView) -> Option<MediaTarget> {
    Some(match view {
        AppView::Album { album_id, .. } => MediaTarget::Album(*album_id),
        AppView::Playlist { playlist, .. } => MediaTarget::Playlist(playlist.uuid.clone()),
        AppView::Mix { mix_id, .. } => MediaTarget::Mix(mix_id.clone()),
        AppView::Artist { artist_id, .. } => MediaTarget::Artist(*artist_id),
        AppView::Favorites => MediaTarget::LovedTracks,
        _ => return None,
    })
}

impl Render for TvItemScreen {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        let is_playable = resolve_media_target(&self.view).is_some();
        let entity = cx.entity().downgrade();
        div()
            .size_full()
            .flex()
            .flex_col()
            .justify_center()
            .gap_8()
            .px(px(96.))
            .child(
                div()
                    .text_size(px(48.))
                    .font_weight(TypeRole::DisplaySmall.emphasized_weight())
                    .child(self.view.title()),
            )
            .when(is_playable, |this| {
                this.child(
                    div().flex().child(
                        render_button(
                            &self.ring,
                            "tv-item-play",
                            Some("icons/play.svg"),
                            Some("Play".into()),
                            ButtonStyle::Primary,
                            &theme,
                        )
                        .with_default(true)
                        .on_press(move |_, cx| {
                            entity.update(cx, |screen, cx| screen.play(cx)).ok();
                        }),
                    ),
                )
            })
    }
}
