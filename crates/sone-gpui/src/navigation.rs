use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use serde_json::Value;

use crate::appearance::{DerivedTheme, TypeRole};
use crate::artwork::{to_tidal_image_url, ImageKind, TidalImage};
use crate::backend::AppState;

const PAGE_SIZE: u32 = 50;
const MAX_PAGES: usize = 40;
const LOVED_TRACKS_GRADIENT_START: u32 = 0x450af5;
const LOVED_TRACKS_GRADIENT_END: u32 = 0x00d2ff;

#[derive(Debug, Clone, PartialEq)]
pub struct PlaylistSummary {
    pub uuid: String,
    pub title: String,
    pub image: Option<String>,
    pub number_of_tracks: Option<u32>,
    pub number_of_videos: Option<u32>,
    pub creator_id: Option<u64>,
    pub creator_name: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PlaylistFolder {
    pub id: String,
    pub name: String,
    pub total_number_of_items: Option<u32>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum LibraryItem {
    Folder(PlaylistFolder),
    Playlist(PlaylistSummary),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LibraryFilter {
    Playlists,
    Albums,
    Artists,
    Mixes,
}

impl LibraryFilter {
    const ALL: [LibraryFilter; 4] = [
        LibraryFilter::Playlists,
        LibraryFilter::Albums,
        LibraryFilter::Artists,
        LibraryFilter::Mixes,
    ];

    pub fn label(self) -> &'static str {
        match self {
            LibraryFilter::Playlists => "Playlists",
            LibraryFilter::Albums => "Albums",
            LibraryFilter::Artists => "Artists",
            LibraryFilter::Mixes => "Mixes",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum AppView {
    Home,
    Explore,
    Feed,
    Favorites,
    Playlist {
        playlist: PlaylistSummary,
        is_user_playlist: bool,
    },
    PlaylistFolder(PlaylistFolder),
    LibraryViewAll(LibraryFilter),
}

impl AppView {
    pub fn title(&self) -> SharedString {
        match self {
            AppView::Home => "Home".into(),
            AppView::Explore => "Explore".into(),
            AppView::Feed => "Feed".into(),
            AppView::Favorites => "Loved Tracks".into(),
            AppView::Playlist { playlist, .. } => playlist.title.clone().into(),
            AppView::PlaylistFolder(folder) => folder.name.clone().into(),
            AppView::LibraryViewAll(filter) => filter.label().into(),
        }
    }
}

pub struct ViewSelected(pub AppView);

pub struct Sidebar {
    current_view: AppView,
    is_collapsed: bool,
    active_filter: LibraryFilter,
    items: Vec<LibraryItem>,
    is_loading: bool,
    user_id: Option<u64>,
    _load_task: Task<()>,
}

impl EventEmitter<ViewSelected> for Sidebar {}

impl Sidebar {
    pub fn new(current_view: AppView, cx: &mut Context<Self>) -> Self {
        let load_task = cx.spawn(async move |this, cx| {
            let mut cursor = String::new();
            let mut offset = 0;
            for _ in 0..MAX_PAGES {
                let page = cx.read_global(|state: &AppState, _| {
                    let client = state.tidal_client.clone();
                    let cursor = cursor.clone();
                    state.spawn(async move {
                        let mut client = client.lock().await;
                        let user_id = client.tokens.as_ref().and_then(|t| t.user_id);
                        client
                            .get_playlist_folders(
                                "root",
                                "",
                                offset,
                                PAGE_SIZE,
                                "DATE_UPDATED",
                                "DESC",
                                &cursor,
                            )
                            .await
                            .map(|body| (user_id, body))
                    })
                });
                let (user_id, body) = match page.await {
                    Ok(Ok(page)) => page,
                    Ok(Err(e)) => {
                        log::warn!("[sidebar] playlists failed to load: {e}");
                        break;
                    }
                    Err(message) => {
                        log::warn!("[sidebar] playlists failed to load: {message}");
                        break;
                    }
                };
                let (items, next_cursor) = parse_folder_page(&body);
                let is_empty_page = items.is_empty();
                offset += items.len() as u32;
                let is_updated = this
                    .update(cx, |this, cx| {
                        this.user_id = user_id;
                        this.items.extend(items);
                        this.is_loading = false;
                        cx.notify();
                    })
                    .is_ok();
                match next_cursor {
                    Some(next) if is_updated && !is_empty_page => cursor = next,
                    _ => break,
                }
            }
            this.update(cx, |this, cx| {
                this.is_loading = false;
                cx.notify();
            })
            .ok();
        });
        Self {
            current_view,
            is_collapsed: false,
            active_filter: LibraryFilter::Playlists,
            items: Vec::new(),
            is_loading: true,
            user_id: None,
            _load_task: load_task,
        }
    }

    pub fn set_current_view(&mut self, view: AppView, cx: &mut Context<Self>) {
        self.current_view = view;
        cx.notify();
    }

    fn navigate(&mut self, view: AppView, cx: &mut Context<Self>) {
        cx.emit(ViewSelected(view));
    }

    fn render_nav_button(
        &self,
        id: &'static str,
        icon: &'static str,
        label: &'static str,
        view: AppView,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let is_active = std::mem::discriminant(&self.current_view) == std::mem::discriminant(&view);
        let hover_bg = theme.border_subtle;
        let hover_text = theme.text_primary;
        div()
            .id(id)
            .w_full()
            .flex()
            .items_center()
            .gap_3()
            .px(px(10.))
            .py(px(10.))
            .rounded_md()
            .cursor_pointer()
            .when(self.is_collapsed, |this| this.justify_center().px_0())
            .map(|this| {
                if is_active {
                    this.text_color(theme.text_primary).bg(theme.hl_med)
                } else {
                    this.text_color(theme.text_secondary)
                        .hover(move |style| style.text_color(hover_text).bg(hover_bg))
                }
            })
            .child(svg().path(icon).size(px(20.)).text_color(if is_active {
                theme.text_primary
            } else {
                theme.text_secondary
            }))
            .when(!self.is_collapsed, |this| {
                this.child(
                    div()
                        .text_size(px(14.))
                        .line_height(px(20.))
                        .font_weight(if is_active {
                            TypeRole::LabelLarge.emphasized_weight()
                        } else {
                            TypeRole::LabelLarge.weight()
                        })
                        .child(label),
                )
            })
            .on_click(cx.listener(move |this, _, _, cx| this.navigate(view.clone(), cx)))
    }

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
        div()
            .id(id)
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

    fn render_library_items(&self, theme: &DerivedTheme, cx: &mut Context<Self>) -> Div {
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
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(linear_gradient(
                        135.,
                        linear_color_stop(rgb(LOVED_TRACKS_GRADIENT_START), 0.),
                        linear_color_stop(rgb(LOVED_TRACKS_GRADIENT_END), 1.),
                    ))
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

impl Render for Sidebar {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        let library_hover = theme.text_primary;
        let show_all_hover = theme.text_primary;
        div()
            .h_full()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .w(px(if self.is_collapsed { 60. } else { 280. }))
            .bg(theme.bg_sidebar)
            .border_r_1()
            .border_color(theme.border_subtle)
            .child(
                div()
                    .px_2()
                    .pt_3()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .child(self.render_nav_button(
                        "nav-home",
                        "icons/house.svg",
                        "Home",
                        AppView::Home,
                        &theme,
                        cx,
                    ))
                    .child(self.render_nav_button(
                        "nav-explore",
                        "icons/compass.svg",
                        "Explore",
                        AppView::Explore,
                        &theme,
                        cx,
                    ))
                    .child(self.render_nav_button(
                        "nav-feed",
                        "icons/bell.svg",
                        "Feed",
                        AppView::Feed,
                        &theme,
                        cx,
                    )),
            )
            .child(
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .min_h_0()
                    .child(
                        div()
                            .px_2()
                            .py(px(6.))
                            .flex()
                            .items_center()
                            .map(|this| {
                                if self.is_collapsed {
                                    this.justify_center()
                                } else {
                                    this.justify_between()
                                }
                            })
                            .child(
                                div()
                                    .id("library-toggle")
                                    .flex()
                                    .items_center()
                                    .gap_3()
                                    .px(px(10.))
                                    .py_2()
                                    .cursor_pointer()
                                    .text_color(theme.text_secondary)
                                    .hover(move |style| style.text_color(library_hover))
                                    .when(self.is_collapsed, |this| {
                                        this.justify_center().w_full().px_0()
                                    })
                                    .child(
                                        svg()
                                            .path("icons/library.svg")
                                            .size(px(20.))
                                            .text_color(theme.text_secondary),
                                    )
                                    .when(!self.is_collapsed, |this| {
                                        this.child(
                                            div()
                                                .text_size(px(14.))
                                                .line_height(px(20.))
                                                .font_weight(
                                                    TypeRole::TitleSmall.emphasized_weight(),
                                                )
                                                .child("Your Library"),
                                        )
                                    })
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.is_collapsed = !this.is_collapsed;
                                        cx.notify();
                                    })),
                            )
                            .when(!self.is_collapsed, |this| {
                                let filter = self.active_filter;
                                this.child(
                                    div()
                                        .id("library-show-all")
                                        .px(px(10.))
                                        .text_size(px(12.))
                                        .line_height(px(16.))
                                        .font_weight(TypeRole::LabelMedium.weight())
                                        .text_color(theme.text_muted)
                                        .hover(move |style| style.text_color(show_all_hover))
                                        .cursor_pointer()
                                        .child("Show all")
                                        .on_click(cx.listener(move |this, _, _, cx| {
                                            this.navigate(AppView::LibraryViewAll(filter), cx)
                                        })),
                                )
                            }),
                    )
                    .when(!self.is_collapsed, |this| {
                        this.child(
                            div().px_2().pb_2().flex().gap(px(6.)).children(
                                LibraryFilter::ALL
                                    .into_iter()
                                    .map(|filter| self.render_filter_pill(filter, &theme, cx)),
                            ),
                        )
                    })
                    .child(
                        div()
                            .id("library-list")
                            .flex_1()
                            .min_h_0()
                            .overflow_y_scroll()
                            .px(px(6.))
                            .pb_2()
                            .child(self.render_library_items(&theme, cx)),
                    ),
            )
    }
}

impl Sidebar {
    fn render_filter_pill(
        &self,
        filter: LibraryFilter,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let is_active = self.active_filter == filter;
        let hover_bg = theme.bg_inset;
        div()
            .id(filter.label())
            .px(px(10.))
            .py_1()
            .rounded_full()
            .text_size(px(12.))
            .line_height(px(16.))
            .font_weight(if is_active {
                TypeRole::LabelMedium.emphasized_weight()
            } else {
                TypeRole::LabelMedium.weight()
            })
            .whitespace_nowrap()
            .cursor_pointer()
            .map(|this| {
                if is_active {
                    this.bg(theme.accent.alpha(0.15)).text_color(theme.accent)
                } else {
                    this.bg(theme.hl_med)
                        .text_color(theme.text_secondary)
                        .hover(move |style| style.bg(hover_bg))
                }
            })
            .child(filter.label())
            .on_click(cx.listener(move |this, _, _, cx| {
                this.active_filter = filter;
                cx.notify();
            }))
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

pub fn parse_folder_page(body: &Value) -> (Vec<LibraryItem>, Option<String>) {
    let items = body
        .get("items")
        .and_then(Value::as_array)
        .map(|items| items.iter().filter_map(parse_folder_item).collect())
        .unwrap_or_default();
    let cursor = body
        .get("cursor")
        .and_then(Value::as_str)
        .filter(|cursor| !cursor.is_empty())
        .map(str::to_string);
    (items, cursor)
}

fn parse_folder_item(item: &Value) -> Option<LibraryItem> {
    let data = item.get("data")?;
    let read_text =
        |value: &Value, key: &str| value.get(key).and_then(Value::as_str).map(str::to_string);
    let read_count = |key: &str| data.get(key).and_then(Value::as_u64).map(|n| n as u32);
    if item.get("itemType").and_then(Value::as_str) == Some("FOLDER") {
        let trn = read_text(item, "trn").unwrap_or_default();
        return Some(LibraryItem::Folder(PlaylistFolder {
            id: trn.trim_start_matches("trn:folder:").to_string(),
            name: read_text(item, "name").unwrap_or_default(),
            total_number_of_items: read_count("totalNumberOfItems"),
        }));
    }
    let creator = data.get("creator");
    Some(LibraryItem::Playlist(PlaylistSummary {
        uuid: read_text(data, "uuid")?,
        title: read_text(data, "title").unwrap_or_default(),
        image: read_text(data, "squareImage")
            .filter(|id| !id.is_empty())
            .or_else(|| read_text(data, "image")),
        number_of_tracks: read_count("numberOfTracks"),
        number_of_videos: read_count("numberOfVideos"),
        creator_id: creator.and_then(|c| c.get("id")).and_then(Value::as_u64),
        creator_name: creator.and_then(|c| read_text(c, "name")),
    }))
}

pub fn format_playlist_count(
    number_of_tracks: Option<u32>,
    number_of_videos: Option<u32>,
) -> String {
    let tracks = number_of_tracks.unwrap_or(0);
    let videos = number_of_videos.unwrap_or(0);
    let mut parts = Vec::new();
    if videos > 0 {
        parts.push(format!(
            "{videos} Video{}",
            if videos == 1 { "" } else { "s" }
        ));
    }
    if tracks > 0 {
        parts.push(format!(
            "{tracks} Track{}",
            if tracks == 1 { "" } else { "s" }
        ));
    }
    if parts.is_empty() {
        parts.push("0 Tracks".to_string());
    }
    parts.join(" · ")
}

pub fn format_folder_subtitle(count: Option<u32>) -> String {
    match count {
        None => "Folder".to_string(),
        Some(1) => "1 playlist".to_string(),
        Some(n) => format!("{n} playlists"),
    }
}

pub fn is_own_playlist(playlist: &PlaylistSummary, user_id: Option<u64>) -> bool {
    match user_id {
        None => true,
        Some(user_id) => playlist.creator_id == Some(user_id),
    }
}

pub fn resolve_creator_name(playlist: &PlaylistSummary) -> Option<String> {
    match (&playlist.creator_name, playlist.creator_id) {
        (Some(name), _) if !name.is_empty() => Some(name.clone()),
        (_, Some(0)) => Some("TIDAL".to_string()),
        _ => None,
    }
}

fn format_playlist_subtitle(playlist: &PlaylistSummary, user_id: Option<u64>) -> String {
    let creator = if is_own_playlist(playlist, user_id) {
        Some("You".to_string())
    } else {
        resolve_creator_name(playlist)
    };
    let count = playlist
        .number_of_tracks
        .map(|_| format_playlist_count(playlist.number_of_tracks, playlist.number_of_videos));
    let subtitle = [creator, count]
        .into_iter()
        .flatten()
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join(" · ");
    if subtitle.is_empty() {
        "Playlist".to_string()
    } else {
        subtitle
    }
}

#[cfg(test)]
mod tests {
    use super::{
        format_folder_subtitle, format_playlist_count, format_playlist_subtitle, parse_folder_page,
        LibraryItem, PlaylistFolder, PlaylistSummary,
    };
    use serde_json::json;

    fn make_summary(creator_id: Option<u64>, creator_name: Option<&str>) -> PlaylistSummary {
        PlaylistSummary {
            uuid: "uuid".into(),
            title: "Mix".into(),
            image: None,
            number_of_tracks: Some(3),
            number_of_videos: None,
            creator_id,
            creator_name: creator_name.map(str::to_string),
        }
    }

    #[test]
    fn a_folder_page_yields_folders_playlists_and_the_next_cursor() {
        let body = json!({
            "items": [
                {
                    "itemType": "FOLDER",
                    "trn": "trn:folder:abc",
                    "name": "Road",
                    "data": { "totalNumberOfItems": 4 }
                },
                {
                    "itemType": "PLAYLIST",
                    "data": {
                        "uuid": "p1",
                        "title": "Morning",
                        "squareImage": "sq-id",
                        "image": "wide-id",
                        "numberOfTracks": 12,
                        "creator": { "id": 7, "name": null }
                    }
                }
            ],
            "cursor": "next"
        });

        let (items, cursor) = parse_folder_page(&body);

        assert_eq!(cursor.as_deref(), Some("next"));
        assert_eq!(
            items,
            vec![
                LibraryItem::Folder(PlaylistFolder {
                    id: "abc".into(),
                    name: "Road".into(),
                    total_number_of_items: Some(4),
                }),
                LibraryItem::Playlist(PlaylistSummary {
                    uuid: "p1".into(),
                    title: "Morning".into(),
                    image: Some("sq-id".into()),
                    number_of_tracks: Some(12),
                    number_of_videos: None,
                    creator_id: Some(7),
                    creator_name: None,
                }),
            ]
        );
    }

    #[test]
    fn an_empty_cursor_ends_the_pages() {
        let (items, cursor) = parse_folder_page(&json!({ "items": [], "cursor": "" }));
        assert!(items.is_empty());
        assert!(cursor.is_none());
    }

    #[test]
    fn count_labels_match_the_web_wording() {
        assert_eq!(format_playlist_count(Some(1), None), "1 Track");
        assert_eq!(
            format_playlist_count(Some(12), Some(2)),
            "2 Videos · 12 Tracks"
        );
        assert_eq!(format_playlist_count(None, None), "0 Tracks");
        assert_eq!(format_folder_subtitle(None), "Folder");
        assert_eq!(format_folder_subtitle(Some(1)), "1 playlist");
        assert_eq!(format_folder_subtitle(Some(0)), "0 playlists");
    }

    #[test]
    fn subtitles_name_the_creator_unless_the_playlist_is_yours() {
        assert_eq!(
            format_playlist_subtitle(&make_summary(Some(7), None), Some(7)),
            "You · 3 Tracks"
        );
        assert_eq!(
            format_playlist_subtitle(&make_summary(Some(0), None), Some(7)),
            "TIDAL · 3 Tracks"
        );
        assert_eq!(
            format_playlist_subtitle(&make_summary(Some(9), Some("Ana")), Some(7)),
            "Ana · 3 Tracks"
        );
        let mut unknown_count = make_summary(Some(9), None);
        unknown_count.number_of_tracks = None;
        assert_eq!(
            format_playlist_subtitle(&unknown_count, Some(7)),
            "Playlist"
        );
    }
}
