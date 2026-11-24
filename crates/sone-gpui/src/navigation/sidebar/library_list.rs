use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::Sidebar;
use crate::appearance::{DerivedTheme, TypeRole};
use crate::artwork::{to_tidal_image_url, ImageKind, TidalImage};
use crate::navigation::library_items::{
    format_folder_subtitle, format_playlist_subtitle, is_own_playlist, LibraryItem,
};
use crate::navigation::{AppView, LibraryFilter};

const LOVED_TRACKS_GRADIENT_START: u32 = 0x450af5;
const LOVED_TRACKS_GRADIENT_MIDDLE: u32 = 0x8e2de2;
const LOVED_TRACKS_GRADIENT_END: u32 = 0x00d2ff;

impl Sidebar {
    fn render_row(
        &self,
        id: ElementId,
        thumbnail: AnyElement,
        title: SharedString,
        subtitle: SharedString,
        is_active: bool,
        theme: &DerivedTheme,
    ) -> Stateful<Div> {
        let hover_bg = theme.border_subtle;
        let selector = format!("sidebar-{id}");
        div()
            .id(id)
            .debug_selector(|| selector)
            .w_full()
            .flex()
            .items_center()
            .gap(px(10.))
            .px(px(6.))
            .py_2()
            .rounded_md()
            .cursor_pointer()
            .when(self.is_collapsed, |this| this.justify_center())
            .map(|this| {
                if is_active {
                    this.bg(theme.hl_med)
                } else {
                    this.hover(move |style| style.bg(hover_bg))
                }
            })
            .child(
                div()
                    .size(px(40.))
                    .flex_shrink_0()
                    .rounded(px(4.))
                    .overflow_hidden()
                    .child(thumbnail),
            )
            .when(!self.is_collapsed, |this| {
                this.child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .child(
                            div()
                                .text_size(px(14.))
                                .line_height(px(19.25))
                                .font_weight(TypeRole::TitleSmall.weight())
                                .text_color(theme.text_primary)
                                .truncate()
                                .child(title),
                        )
                        .child(
                            div()
                                .mt(px(2.))
                                .text_size(px(12.))
                                .line_height(px(16.5))
                                .font_weight(TypeRole::BodySmall.weight())
                                .text_color(theme.text_faint)
                                .truncate()
                                .child(subtitle),
                        ),
                )
            })
    }

    pub(super) fn render_library_items(&self, theme: &DerivedTheme, cx: &mut Context<Self>) -> Div {
        let list = div().flex().flex_col().gap(px(1.));
        if self.active_filter != LibraryFilter::Playlists {
            return list;
        }
        if self.is_loading {
            return list.children((0..5).map(|_| render_skeleton_row(theme)));
        }
        if self.items.is_empty() {
            return list.when(!self.is_collapsed, |this| {
                this.child(
                    div()
                        .px_3()
                        .py_8()
                        .text_center()
                        .text_size(px(14.))
                        .font_weight(TypeRole::BodyMedium.weight())
                        .text_color(theme.text_muted)
                        .child("Create your first playlist"),
                )
            });
        }

        let loved_tracks = self
            .render_row(
                "loved-tracks".into(),
                div()
                    .relative()
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(linear_gradient(
                        135.,
                        linear_color_stop(rgb(LOVED_TRACKS_GRADIENT_MIDDLE), 0.5),
                        linear_color_stop(rgb(LOVED_TRACKS_GRADIENT_END), 1.),
                    ))
                    .child(div().absolute().inset_0().bg(linear_gradient(
                        135.,
                        linear_color_stop(rgb(LOVED_TRACKS_GRADIENT_START), 0.),
                        linear_color_stop(rgb(LOVED_TRACKS_GRADIENT_MIDDLE).alpha(0.), 0.5),
                    )))
                    .child(
                        svg()
                            .path("icons/heart-filled.svg")
                            .size(px(15.))
                            .text_color(white()),
                    )
                    .into_any_element(),
                "Loved Tracks".into(),
                "Collection".into(),
                self.current_view == AppView::Favorites,
                theme,
            )
            .on_click(cx.listener(|this, _, _, cx| this.navigate(AppView::Favorites, cx)));

        let rows = self.items.iter().map(|item| match item {
            LibraryItem::Folder(folder) => {
                let view = AppView::PlaylistFolder(folder.clone());
                self.render_row(
                    SharedString::from(format!("folder-{}", folder.id)).into(),
                    div()
                        .size_full()
                        .flex()
                        .items_center()
                        .justify_center()
                        .bg(theme.bg_surface_hover)
                        .child(
                            svg()
                                .path("icons/folder-open.svg")
                                .size(px(18.))
                                .text_color(theme.text_faint),
                        )
                        .into_any_element(),
                    folder.name.clone().into(),
                    format_folder_subtitle(folder.total_number_of_items).into(),
                    self.current_view == view,
                    theme,
                )
                .on_click(cx.listener(move |this, _, _, cx| this.navigate(view.clone(), cx)))
            }
            LibraryItem::Playlist(playlist) => {
                let is_active = matches!(
                    &self.current_view,
                    AppView::Playlist { playlist: current, .. } if current.uuid == playlist.uuid
                );
                let view = AppView::Playlist {
                    playlist: playlist.clone(),
                    is_user_playlist: is_own_playlist(playlist, self.user_id),
                };
                self.render_row(
                    SharedString::from(format!("playlist-{}", playlist.uuid)).into(),
                    div()
                        .size_full()
                        .bg(theme.bg_surface_hover)
                        .child(TidalImage::new(
                            playlist
                                .image
                                .as_deref()
                                .and_then(|id| to_tidal_image_url(id, 80)),
                            ImageKind::Playlist,
                        ))
                        .into_any_element(),
                    playlist.title.clone().into(),
                    format_playlist_subtitle(playlist, self.user_id).into(),
                    is_active,
                    theme,
                )
                .on_click(cx.listener(move |this, _, _, cx| this.navigate(view.clone(), cx)))
            }
        });

        list.child(loved_tracks).children(rows)
    }
}

fn render_skeleton_row(theme: &DerivedTheme) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .gap(px(10.))
        .px(px(6.))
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
                .flex()
                .flex_col()
                .gap(px(6.))
                .child(div().h(px(14.)).w_3_4().rounded(px(4.)).bg(theme.hl_med))
                .child(div().h(px(12.)).w_1_2().rounded(px(4.)).bg(theme.hl_med)),
        )
}
