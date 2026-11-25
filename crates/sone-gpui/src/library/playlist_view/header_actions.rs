use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use sone_store::OfflineCollection;
use tidal_client::tidal_api::FavoriteKind;

use super::PlaylistView;
use crate::appearance::{DerivedTheme, TypeRole};
use crate::collection::{show_failure, toggle_favorite, Library};
use crate::menu::{MediaTarget, MenuAnchor, MenuHost, MenuTarget, PlaylistDraft};
use crate::offline::DownloadToggle;
use crate::playback::is_video;
use crate::share::{copy_share_link, ShareTarget};
use crate::toast::{ToastKind, Toaster};

pub(crate) struct HeaderAction {
    pub(crate) icon: &'static str,
    pub(crate) label: &'static str,
    pub(crate) tooltip: SharedString,
    pub(crate) is_active: bool,
}

impl HeaderAction {
    pub(crate) fn render(self, theme: &DerivedTheme) -> Stateful<Div> {
        let hover_text = theme.text_primary;
        let color = if self.is_active {
            theme.accent
        } else {
            theme.text_muted
        };
        let tooltip = self.tooltip;
        div()
            .id(self.label)
            .debug_selector(|| format!("playlist-{}", self.label))
            .group(self.label)
            .flex()
            .flex_col()
            .items_center()
            .gap(px(6.))
            .cursor_pointer()
            .text_color(color)
            .tooltip(move |window, cx| Tooltip::new(tooltip.clone()).build(window, cx))
            .when(!self.is_active, |this| {
                this.hover(move |style| style.text_color(hover_text))
            })
            .child(
                svg()
                    .path(self.icon)
                    .size(px(22.))
                    .text_color(color)
                    .when(!self.is_active, |this| {
                        this.group_hover(self.label, move |style| style.text_color(hover_text))
                    }),
            )
            .child(
                div()
                    .text_size(px(11.))
                    .line_height(px(16.5))
                    .font_weight(TypeRole::LabelSmall.weight())
                    .child(self.label),
            )
    }
}

impl PlaylistView {
    pub(super) fn render_actions(&self, theme: &DerivedTheme, cx: &mut Context<Self>) -> Div {
        let actions = div().flex().items_end().gap_6();
        let actions = if self.is_user_playlist {
            actions
                .child(
                    HeaderAction {
                        icon: "icons/pencil.svg",
                        label: "Edit",
                        tooltip: "Edit playlist".into(),
                        is_active: false,
                    }
                    .render(theme)
                    .on_click(cx.listener(|this, _, window, cx| {
                        let draft = PlaylistDraft::Existing(this.playlist.clone());
                        MenuHost::open_playlist_dialog(draft, window, cx);
                    })),
                )
                .child(self.render_access(theme, cx))
        } else {
            actions.child(self.render_favorite(theme, cx))
        };
        actions
            .child(self.render_download())
            .child(
                HeaderAction {
                    icon: "icons/share.svg",
                    label: "Share",
                    tooltip: "Copy share link".into(),
                    is_active: false,
                }
                .render(theme)
                .on_click(cx.listener(|this, _, _, cx| {
                    copy_share_link(ShareTarget::Playlist(&this.playlist.uuid), cx);
                })),
            )
            .child(
                HeaderAction {
                    icon: "icons/ellipsis.svg",
                    label: "More",
                    tooltip: "More options".into(),
                    is_active: false,
                }
                .render(theme)
                .on_click(cx.listener(|this, event: &ClickEvent, window, cx| {
                    let target = MenuTarget::Media(MediaTarget::Playlist {
                        playlist: this.playlist.clone(),
                        is_user_playlist: this.is_user_playlist,
                    });
                    MenuHost::open(target, MenuAnchor::Cursor(event.position()), window, cx);
                })),
            )
    }

    fn render_download(&self) -> DownloadToggle {
        let tracks = self.tracks.iter().filter(|track| !is_video(track));
        DownloadToggle::for_header(
            OfflineCollection::Playlist(self.playlist.uuid.clone()),
            self.playlist.title.clone(),
            (!self.is_loading && self.error.is_none())
                .then(|| tracks.map(|track| track.id).collect()),
        )
    }

    fn render_favorite(&self, theme: &DerivedTheme, cx: &mut Context<Self>) -> Stateful<Div> {
        let is_favorite = Library::global(cx)
            .read(cx)
            .is_favorite(FavoriteKind::Playlist, &self.playlist.uuid);
        let action = if is_favorite {
            HeaderAction {
                icon: "icons/heart-filled.svg",
                label: "Added",
                tooltip: "Remove from favorites".into(),
                is_active: true,
            }
        } else {
            HeaderAction {
                icon: "icons/heart.svg",
                label: "Add",
                tooltip: "Add to favorites".into(),
                is_active: false,
            }
        };
        action.render(theme).on_click(cx.listener(|this, _, _, cx| {
            toggle_favorite(
                FavoriteKind::Playlist,
                &this.playlist.uuid,
                None,
                "Failed to update library",
                cx,
            );
        }))
    }

    fn render_access(&self, theme: &DerivedTheme, cx: &mut Context<Self>) -> Stateful<Div> {
        let action = if self.playlist.is_public {
            HeaderAction {
                icon: "icons/lock-open.svg",
                label: "Public",
                tooltip: "Make private".into(),
                is_active: true,
            }
        } else {
            HeaderAction {
                icon: "icons/lock.svg",
                label: "Private",
                tooltip: "Make public".into(),
                is_active: false,
            }
        };
        action
            .render(theme)
            .on_click(cx.listener(|this, _, _, cx| this.toggle_access(cx)))
    }

    fn toggle_access(&mut self, cx: &mut Context<Self>) {
        let is_public = !self.playlist.is_public;
        self.playlist.is_public = is_public;
        cx.notify();
        let playlist = self.playlist.clone();
        let edit = Library::global(cx).read(cx).run_edit(
            move |collection| async move {
                collection
                    .update_playlist(
                        &playlist.uuid,
                        &playlist.title,
                        playlist.description.as_deref().unwrap_or_default(),
                        is_public,
                    )
                    .await
            },
            cx,
        );
        cx.spawn(async move |this, cx| {
            let result = edit.await;
            cx.update(|cx| match result {
                Ok(()) => {
                    let message = if is_public {
                        "Playlist is now public"
                    } else {
                        "Playlist is now private"
                    };
                    Toaster::show(message, ToastKind::Success, cx);
                }
                Err(kind) => show_failure(kind, "Failed to update playlist", cx),
            });
            if result.is_err() {
                this.update(cx, |this, cx| {
                    this.playlist.is_public = !is_public;
                    cx.notify();
                })
                .ok();
            }
        })
        .detach();
    }
}
