use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::{SearchResults, SearchView, PREVIEW_TRACKS, TAB_ORDER};
use crate::appearance::DerivedTheme;
use crate::empty_state::{EmptySize, EmptyState};
use crate::library::track_rows::{
    render_track_header, render_track_row, RowContent, RowPlayback, TrackColumns,
};
use crate::navigation::SearchTab;
use crate::pages::detail::render_secondary_go_back;
use crate::pages::detail_header::{is_scrolled_under, render_collapse_probe};
use crate::pages::load_error::render_load_error;
use crate::pages::loading::LoadState;
use crate::pages::page::{mobile_row_inset, render_page_container, render_page_root};
use crate::pages::skeleton::render_search_skeleton;
use crate::section_header::{HeaderSize, SectionHeader, ViewAll, ViewAllStyle};
use crate::tab::Tab;

fn render_empty_state(title: &'static str, hint: &'static str) -> EmptyState {
    EmptyState::new(title)
        .size(EmptySize::Large)
        .icon("icons/search.svg")
        .message(hint)
}

impl SearchView {
    pub(super) fn render_tabs(&self, selector_prefix: &'static str, cx: &mut Context<Self>) -> Div {
        div()
            .flex()
            .items_center()
            .gap_2()
            .children(TAB_ORDER.iter().map(|(tab, label)| {
                let tab = *tab;
                Tab::new(label.to_string(), *label)
                    .selector(format!("{selector_prefix}-{label}"))
                    .active(self.tab == tab)
                    .on_click(cx.listener(move |this, _, _, cx| this.set_tab(tab, cx)))
            }))
    }

    fn render_section_header(
        &self,
        title: &'static str,
        tab: SearchTab,
        cx: &mut Context<Self>,
    ) -> SectionHeader {
        SectionHeader::new(title)
            .size(HeaderSize::Small)
            .view_all(ViewAll::new(
                SharedString::from(format!("search-view-all-{title}")),
                ViewAllStyle::Uppercase,
                cx.listener(move |this, _, _, cx| this.set_tab(tab, cx)),
            ))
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
            .is_some_and(|source| source.is_from("search", &self.query));
        let columns = TrackColumns::PLAYLIST;
        let mut list = div()
            .relative()
            .flex()
            .flex_col()
            .px(mobile_row_inset(cx))
            .child(self.tracks_size.probe())
            .child(render_track_header(columns, theme, cx));
        for (index, track) in results.tracks.iter().take(limit).enumerate() {
            let is_active = is_this_source && current_id == Some(track.id);
            let track_id = track.id;
            list = list.child(render_track_row(
                RowContent::new(index, track),
                columns,
                RowPlayback {
                    player: self.player.clone(),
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
                    .child(self.render_section_header("Tracks", SearchTab::Tracks, cx))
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
                        .child(self.render_section_header(title, tab, cx))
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
                render_empty_state("No top hits", "Try the other tabs for more results")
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
        let root = render_page_root(&theme);
        if self.query.trim().is_empty() {
            return root
                .h_full()
                .child(
                    render_empty_state(
                        "Find your music",
                        "Search for artists, tracks, albums and playlists",
                    )
                    .fill(),
                )
                .into_any_element();
        }
        match &self.state {
            LoadState::Loading => return render_search_skeleton(&theme).into_any_element(),
            LoadState::Failed(error) => {
                let back = render_secondary_go_back(cx).into_any_element();
                return root
                    .h_full()
                    .child(
                        render_load_error(
                            "Search failed",
                            &error.message,
                            "retry",
                            Some(back),
                            cx,
                            |this, cx| this.retry(cx),
                        )
                        .fill(),
                    )
                    .into_any_element();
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
            render_empty_state("No results found", "Try a different search term").into_any_element()
        };
        let header_height = self.header_size.get().map(|size| f32::from(size.height));
        let is_collapsed =
            header_height.is_some_and(|height| is_scrolled_under(&self.scroll.0, height));
        root.relative()
            .child(
                render_page_container().px_6().pb_6().child(
                    div()
                        .child(
                            div()
                                .relative()
                                .py_6()
                                .child(self.render_tabs("search-tab", cx))
                                .child(self.header_size.probe()),
                        )
                        .child(body),
                ),
            )
            .when_some(header_height.filter(|_| is_collapsed), |this, height| {
                this.child(self.render_sticky_header(height, &theme, cx))
            })
            .children(header_height.map(|height| {
                render_collapse_probe(
                    &self.scroll.0,
                    height,
                    is_collapsed,
                    self.scroll.0.offset().y,
                )
            }))
            .into_any_element()
    }
}
