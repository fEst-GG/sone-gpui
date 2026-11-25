use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use serde_json::Value;
use sone_store::Favorite;
use tidal_client::tidal_api::FavoriteKind;

use super::library_list::{open_menu_on_press, render_list};
use super::row::RowLabels;
use super::Sidebar;
use crate::appearance::DerivedTheme;
use crate::artwork::{to_tidal_image_url, ImageKind, TidalImage};
use crate::collection::Library;
use crate::menu::{MediaTarget, MenuTarget};
use crate::navigation::{AppView, LibraryFilter, MixInfo};

fn read_text<'a>(item: &'a Value, path: &str) -> Option<&'a str> {
    item.pointer(path)
        .and_then(Value::as_str)
        .filter(|text| !text.is_empty())
}

fn format_artists(item: &Value) -> String {
    let names: Vec<&str> = item
        .get("artists")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|artist| read_text(artist, "/name"))
        .collect();
    if names.is_empty() {
        return read_text(item, "/artist/name")
            .unwrap_or("Unknown Artist")
            .to_string();
    }
    names.join(", ")
}

impl Sidebar {
    fn render_thumbnail(
        &self,
        image_url: Option<SharedString>,
        kind: ImageKind,
        fallback_icon: &'static str,
        theme: &DerivedTheme,
    ) -> AnyElement {
        let is_artist = kind == ImageKind::Artist;
        let frame = div()
            .size_full()
            .bg(theme.bg_surface_hover)
            .when(is_artist, |this| this.rounded_full());
        let image = TidalImage::new(image_url.clone(), kind);
        let image = if is_artist {
            image.circle()
        } else {
            image.rounded(px(4.))
        };
        match image_url {
            Some(_) => frame.child(image),
            None => frame.flex().items_center().justify_center().child(
                svg()
                    .path(fallback_icon)
                    .size(px(16.))
                    .text_color(theme.text_faint),
            ),
        }
        .into_any_element()
    }

    pub(super) fn render_albums(&self, theme: &DerivedTheme, cx: &mut Context<Self>) -> Div {
        let mut favorites = Library::global(cx)
            .read(cx)
            .favorites(FavoriteKind::Album)
            .to_vec();
        if favorites.is_empty() {
            return self.render_empty_list("No favorite albums yet", theme);
        }
        self.sort_of(LibraryFilter::Albums, cx)
            .sort_favorites(&mut favorites);
        let rows: Vec<Stateful<Div>> = favorites
            .iter()
            .filter_map(|favorite| self.render_album(favorite, theme, cx))
            .collect();
        render_list().children(rows)
    }

    fn render_album(
        &self,
        favorite: &Favorite,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> Option<Stateful<Div>> {
        let item = &favorite.item;
        let album_id = favorite.id.parse().ok()?;
        let title = read_text(item, "/title")?.to_string();
        let is_active = matches!(
            &self.current_view,
            AppView::Album { album_id: current_id, .. } if *current_id == album_id
        );
        let view = AppView::Album {
            album_id,
            title: title.clone(),
        };
        let cover = read_text(item, "/cover").and_then(|id| to_tidal_image_url(id, 80));
        let row = self.render_row(
            SharedString::from(format!("album-{album_id}")).into(),
            self.render_thumbnail(cover, ImageKind::Album, "icons/music.svg", theme),
            RowLabels::new(title, format_artists(item)),
            is_active,
            theme,
        );
        Some(row.on_click(cx.listener(move |this, _, _, cx| this.navigate(view.clone(), cx))))
    }

    pub(super) fn render_artists(&self, theme: &DerivedTheme, cx: &mut Context<Self>) -> Div {
        let mut favorites = Library::global(cx)
            .read(cx)
            .favorites(FavoriteKind::Artist)
            .to_vec();
        if favorites.is_empty() {
            return self.render_empty_list("No followed artists yet", theme);
        }
        self.sort_of(LibraryFilter::Artists, cx)
            .sort_favorites(&mut favorites);
        let rows: Vec<Stateful<Div>> = favorites
            .iter()
            .filter_map(|favorite| self.render_artist(favorite, theme, cx))
            .collect();
        render_list().children(rows)
    }

    fn render_artist(
        &self,
        favorite: &Favorite,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> Option<Stateful<Div>> {
        let item = &favorite.item;
        let artist_id = favorite.id.parse().ok()?;
        let name = read_text(item, "/name")?.to_string();
        let is_active = matches!(
            &self.current_view,
            AppView::Artist { artist_id: current_id, .. } if *current_id == artist_id
        );
        let view = AppView::Artist {
            artist_id,
            name: name.clone(),
        };
        let picture = read_text(item, "/picture")
            .or_else(|| read_text(item, "/selectedAlbumCoverFallback"))
            .and_then(|id| to_tidal_image_url(id, 160));
        let row = self
            .render_row(
                SharedString::from(format!("artist-{artist_id}")).into(),
                self.render_thumbnail(picture, ImageKind::Artist, "icons/user.svg", theme),
                RowLabels::new(name.clone(), "Artist"),
                is_active,
                theme,
            )
            .on_mouse_down(
                MouseButton::Right,
                open_menu_on_press(MenuTarget::Media(MediaTarget::Artist { artist_id, name })),
            );
        Some(row.on_click(cx.listener(move |this, _, _, cx| this.navigate(view.clone(), cx))))
    }

    pub(super) fn render_mixes(&self, theme: &DerivedTheme, cx: &mut Context<Self>) -> Div {
        let mut favorites = Library::global(cx)
            .read(cx)
            .favorites(FavoriteKind::Mix)
            .to_vec();
        if favorites.is_empty() {
            return self.render_empty_list("No favorite mixes yet", theme);
        }
        self.sort_of(LibraryFilter::Mixes, cx)
            .sort_favorites(&mut favorites);
        let rows: Vec<Stateful<Div>> = favorites
            .iter()
            .map(|favorite| self.render_mix(favorite, theme, cx))
            .collect();
        render_list().children(rows)
    }

    fn render_mix(
        &self,
        favorite: &Favorite,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let item = &favorite.item;
        let read = |path: &str| read_text(item, path).map(str::to_string);
        let mix_id = favorite.id.clone();
        let is_active = matches!(
            &self.current_view,
            AppView::Mix { mix_id: current_id, .. } if *current_id == mix_id
        );
        let info = MixInfo {
            title: read("/title").unwrap_or_default(),
            image: read("/images/MEDIUM/url"),
            subtitle: read("/subTitle"),
            mix_type: read("/mixType"),
            ..MixInfo::default()
        };
        let row = self
            .render_row(
                SharedString::from(format!("mix-{mix_id}")).into(),
                self.render_thumbnail(
                    read("/images/SMALL/url").map(Into::into),
                    ImageKind::Album,
                    "icons/music.svg",
                    theme,
                ),
                RowLabels::new(
                    info.title.clone(),
                    info.subtitle.clone().unwrap_or_else(|| "Mix".into()),
                ),
                is_active,
                theme,
            )
            .on_mouse_down(
                MouseButton::Right,
                open_menu_on_press(MenuTarget::Media(MediaTarget::Mix {
                    mix_id: mix_id.clone(),
                    info: info.clone(),
                })),
            );
        let view = AppView::Mix {
            mix_id,
            info: Some(info),
        };
        row.on_click(cx.listener(move |this, _, _, cx| this.navigate(view.clone(), cx)))
    }
}
