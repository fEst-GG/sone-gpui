use gpui_kit::*;

use super::item_grid::ItemGrid;
use super::page::{render_page_container, render_page_root};
use super::profile::build_playlist_card_item;
use crate::appearance::{render_tracked_text, DerivedTheme, TypeRole};
use crate::empty_state::EmptyState;
use crate::navigation::{ProfilePlaylistSummary, ViewSelected};
use crate::playback::Player;

pub struct ProfilePlaylistsView {
    count: usize,
    grid: Entity<ItemGrid>,
    _subscription: Subscription,
}

impl EventEmitter<ViewSelected> for ProfilePlaylistsView {}

impl ProfilePlaylistsView {
    pub fn new(
        playlists: Vec<ProfilePlaylistSummary>,
        profile_name: String,
        player: Entity<Player>,
        cx: &mut Context<Self>,
    ) -> Self {
        let items = playlists
            .iter()
            .map(|playlist| build_playlist_card_item(playlist, &profile_name))
            .collect();
        let grid = cx.new(|_| {
            ItemGrid::new("profile-playlists", "Public playlists", items, None, player)
                .without_play_buttons()
        });
        let subscription = cx.subscribe(&grid, |_, _, event: &ViewSelected, cx| {
            cx.emit(ViewSelected(event.0.clone()))
        });
        Self {
            count: playlists.len(),
            grid,
            _subscription: subscription,
        }
    }
}

impl Render for ProfilePlaylistsView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        let noun = if self.count == 1 {
            "playlist"
        } else {
            "playlists"
        };
        render_page_root(&theme).child(
            render_page_container()
                .child(
                    div()
                        .px_8()
                        .pt_10()
                        .pb_6()
                        .child(
                            div()
                                .line_height(px(40.))
                                .font_weight(TypeRole::HeadlineLarge.emphasized_weight())
                                .text_color(theme.text_primary)
                                .child(render_tracked_text("Public playlists", 32., -0.025)),
                        )
                        .child(
                            div()
                                .mt_1()
                                .text_size(px(14.))
                                .text_color(theme.text_muted)
                                .child(format!("{} {noun}", self.count)),
                        ),
                )
                .child(div().px_8().pb_8().child(if self.count == 0 {
                    EmptyState::new("No public playlists").into_any_element()
                } else {
                    self.grid.clone().into_any_element()
                })),
        )
    }
}
