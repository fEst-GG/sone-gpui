use gpui_kit::*;

use super::{SearchResults, SearchView, PREVIEW_TRACKS, TAB_ORDER};
use crate::appearance::{render_tracked_line, DerivedTheme, TypeRole};
use crate::library::track_rows::{
    render_track_header, render_track_row, RowContent, RowPlayback, TrackColumns,
};
use crate::navigation::SearchTab;
use crate::pages::detail::render_go_back;
use crate::pages::item_grid::render_grid_skeleton;
use crate::pages::loading::LoadState;
use crate::pages::page::{page_container, page_root, pulse};

fn render_empty_state(title: &str, hint: &str, theme: &DerivedTheme) -> Div {
    div()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .py_20()
        .child(
            svg()
                .path("icons/search.svg")
                .size(px(48.))
                .mb_4()
                .text_color(theme.text_disabled),
        )
        .child(
            div()
                .mb_1()
                .text_size(px(18.))
                .font_weight(TypeRole::TitleMedium.emphasized_weight())
                .text_color(theme.text_primary)
                .child(title.to_string()),
        )
        .child(
            div()
                .text_size(px(14.))
                .text_color(theme.text_disabled)
                .child(hint.to_string()),
        )
}

impl SearchView {
    fn render_tabs(&self, theme: &DerivedTheme, cx: &mut Context<Self>) -> Div {
        let hover_bg = theme.bg_inset;
        div()
            .pb_6()
            .flex()
            .items_center()
            .gap_2()
            .children(TAB_ORDER.iter().map(|(tab, label)| {
                let tab = *tab;
                let pill = div()
                    .id(label.to_string())
                    .px_4()
                    .py(px(6.))
                    .rounded_full()
                    .cursor_pointer()
                    .text_size(px(13.))
                    .font_weight(TypeRole::LabelLarge.weight())
                    .child(*label)
                    .on_click(cx.listener(move |this, _, _, cx| this.set_tab(tab, cx)));
                if self.tab == tab {
                    pill.bg(theme.text_primary).text_color(theme.bg_base)
                } else {
                    pill.bg(theme.hl_med)
                        .text_color(theme.text_secondary)
                        .hover(move |style| style.bg(hover_bg))
                }
            }))
    }

    fn render_section_header(
        &self,
        title: &'static str,
        tab: SearchTab,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> Div {
        let hover_text = theme.text_primary;
        div()
            .flex()
            .items_center()
            .justify_between()
            .mb_3()
            .child(
                div()
                    .text_size(px(16.))
                    .font_weight(TypeRole::TitleMedium.emphasized_weight())
                    .text_color(theme.text_primary)
                    .child(title),
            )
            .child(
                div()
                    .id(SharedString::from(format!("search-view-all-{title}")))
                    .text_size(px(13.))
                    .font_weight(TypeRole::LabelLarge.emphasized_weight())
                    .text_color(theme.text_muted)
                    .cursor_pointer()
                    .hover(move |style| style.text_color(hover_text))
                    .child(render_tracked_line("VIEW ALL", 13., 0.05))
                    .on_click(cx.listener(move |this, _, _, cx| this.set_tab(tab, cx))),
            )
    }

    fn render_tracks(
        &self,
        results: &SearchResults,
        limit: usize,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> Div {
        let player = self.player.read(cx);
        let current_id = player.current_track().map(|track| track.id);
        let is_playing = player.is_playing();
        let is_this_source = player
            .source()
            .is_some_and(|source| source.id == format!("search:{}", self.query));
        let columns = TrackColumns::PLAYLIST;
        let mut list = div()
            .flex()
            .flex_col()
            .child(render_track_header(columns, theme));
        for (index, track) in results.tracks.iter().take(limit).enumerate() {
            let is_active = is_this_source && current_id == Some(track.id);
            let track_id = track.id;
            list = list.child(render_track_row(
                RowContent::new(index, track),
                columns,
                RowPlayback {
                    is_active,
                    is_playing_here: is_active && is_playing,
                },
                theme,
                cx,
                move |this: &mut Self, _, _, cx| this.play_track(track_id, cx),
            ));
        }
        list
    }

    fn render_all(
        &self,
        results: &SearchResults,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> Div {
        let grids = &results.grids;
        let mut sections = div().flex().flex_col().gap_8();
        if !results.tracks.is_empty() {
            sections = sections.child(
                div()
                    .child(self.render_section_header("Tracks", SearchTab::Tracks, theme, cx))
                    .child(self.render_tracks(results, PREVIEW_TRACKS, theme, cx)),
            );
        }
        let previews = [
            (
                "Videos",
                SearchTab::Videos,
                &grids.videos_preview,
                grids.counts[0],
            ),
            (
                "Playlists",
                SearchTab::Playlists,
                &grids.playlists_preview,
                grids.counts[1],
            ),
            (
                "Albums",
                SearchTab::Albums,
                &grids.albums_preview,
                grids.counts[2],
            ),
            (
                "Artists",
                SearchTab::Artists,
                &grids.artists_preview,
                grids.counts[3],
            ),
        ];
        for (title, tab, grid, count) in previews {
            if count > 0 {
                sections = sections.child(
                    div()
                        .child(self.render_section_header(title, tab, theme, cx))
                        .child(grid.clone()),
                );
            }
        }
        sections
    }

    fn render_tab_body(
        &self,
        results: &SearchResults,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let grids = &results.grids;
        match self.tab {
            SearchTab::All => self.render_all(results, theme, cx).into_any_element(),
            SearchTab::TopHits if results.top_hits.is_empty() => {
                render_empty_state("No top hits", "Try the other tabs for more results", theme)
                    .into_any_element()
            }
            SearchTab::TopHits => div()
                .flex()
                .flex_col()
                .children(
                    results
                        .top_hits
                        .iter()
                        .enumerate()
                        .map(|(index, hit)| self.render_top_hit(index, hit, theme, cx)),
                )
                .into_any_element(),
            SearchTab::Tracks => self
                .render_tracks(results, usize::MAX, theme, cx)
                .into_any_element(),
            SearchTab::Videos => grids.videos.clone().into_any_element(),
            SearchTab::Playlists => grids.playlists.clone().into_any_element(),
            SearchTab::Albums => grids.albums.clone().into_any_element(),
            SearchTab::Artists => grids.artists.clone().into_any_element(),
        }
    }
}

impl Render for SearchView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        let root = page_root(&theme);
        match &self.state {
            LoadState::Loading => {
                return root
                    .child(
                        page_container().px_6().py_6().child(
                            div()
                                .child(div().pb_6().flex().gap_2().children((0..7).map(|_| {
                                    pulse(
                                        div()
                                            .w(px(88.))
                                            .h(px(30.))
                                            .rounded_full()
                                            .bg(theme.bg_surface_hover),
                                    )
                                })))
                                .child(render_grid_skeleton(1000., &theme)),
                        ),
                    )
                    .into_any_element()
            }
            LoadState::Failed(error) => {
                return root
                    .h_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .items_center()
                            .gap_4()
                            .px_8()
                            .text_center()
                            .child(
                                svg()
                                    .path("icons/search.svg")
                                    .size(px(48.))
                                    .text_color(theme.text_disabled),
                            )
                            .child(
                                div()
                                    .text_size(px(18.))
                                    .font_weight(TypeRole::TitleMedium.emphasized_weight())
                                    .text_color(theme.text_primary)
                                    .child("Search failed"),
                            )
                            .child(
                                div()
                                    .max_w(px(448.))
                                    .text_size(px(14.))
                                    .text_color(theme.text_muted)
                                    .child(error.message.clone()),
                            )
                            .child(render_go_back(&theme, cx)),
                    )
                    .into_any_element()
            }
            LoadState::Ready(_) => {}
        }
        let LoadState::Ready(results) = &self.state else {
            return div().into_any_element();
        };
        let body = if results.has_results {
            div()
                .pb_8()
                .child(self.render_tab_body(results, &theme, cx))
                .into_any_element()
        } else {
            render_empty_state("No results found", "Try a different search term", &theme)
                .into_any_element()
        };
        root.child(
            page_container()
                .px_6()
                .py_6()
                .child(div().child(self.render_tabs(&theme, cx)).child(body)),
        )
        .into_any_element()
    }
}
