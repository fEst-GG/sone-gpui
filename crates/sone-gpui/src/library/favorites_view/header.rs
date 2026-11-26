use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use sone_store::OfflineCollection;

use super::{FavoritesTab, FavoritesView, TRACKS_SOURCE_ID, VIDEOS_SOURCE_ID};
use crate::appearance::{render_loved_icon, render_tracked_text, DerivedTheme, TypeRole};
use crate::library::track_list::render_page_column;
use crate::offline::DownloadToggle;
use crate::pages::controls::render_source_buttons;

pub(super) const HEADER_HEIGHT: f32 = 430.;
pub(super) const TABS_HEIGHT: f32 = 47.;
pub(super) const COLUMN_HEADER_HEIGHT: f32 = 51.;

impl FavoritesView {
    pub(super) fn render_header(&self, theme: &DerivedTheme, cx: &mut Context<Self>) -> AnyElement {
        div()
            .relative()
            .h(px(HEADER_HEIGHT))
            .child(self.banner.clone())
            .child(
                render_page_column()
                    .relative()
                    .child(self.render_summary(theme))
                    .child(self.render_controls(theme, cx))
                    .child(div().px_8().pb_4().child(self.filter.clone())),
            )
            .into_any_element()
    }

    fn render_summary(&self, theme: &DerivedTheme) -> Div {
        let count = self.tracks.loved_positions.len();
        let plural = if count == 1 { "" } else { "S" };
        div()
            .p_8()
            .flex()
            .items_end()
            .gap(px(28.))
            .child(
                div()
                    .relative()
                    .size(px(232.))
                    .flex_shrink_0()
                    .rounded_lg()
                    .overflow_hidden()
                    .shadow_2xl()
                    .child(render_loved_icon(80., Corners::all(px(8.)))),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .pb(px(2.))
                    .min_w_0()
                    .child(
                        div()
                            .text_size(px(12.))
                            .font_weight(TypeRole::LabelMedium.emphasized_weight())
                            .text_color(theme.text_secondary)
                            .line_height(px(18.))
                            .child(render_tracked_text("COLLECTION", 12., 0.1)),
                    )
                    .child(
                        div()
                            .mt(px(-1.))
                            .text_size(px(42.))
                            .line_height(px(42.))
                            .font_weight(TypeRole::DisplayMedium.emphasized_weight())
                            .text_color(theme.text_primary)
                            .child("Loved Tracks"),
                    )
                    .child(
                        div()
                            .mt(px(9.))
                            .text_size(px(12.))
                            .font_weight(TypeRole::LabelMedium.weight())
                            .text_color(theme.text_muted)
                            .line_height(px(18.))
                            .child(render_tracked_text(
                                &format!("{count} TRACK{plural}"),
                                12.,
                                0.025,
                            )),
                    ),
            )
    }

    fn render_controls(&self, theme: &DerivedTheme, cx: &mut Context<Self>) -> Div {
        let source_id = match self.tab {
            FavoritesTab::Tracks => TRACKS_SOURCE_ID,
            FavoritesTab::Videos => VIDEOS_SOURCE_ID,
        };
        div().px_8().pt_5().pb(px(19.)).child(
            render_source_buttons(
                "favorites",
                ("favorites", source_id),
                &self.player,
                theme,
                cx,
                |this: &mut Self, cx| {
                    if this.tab == FavoritesTab::Tracks {
                        this.play_all(cx);
                    }
                },
                |this: &mut Self, cx| {
                    if this.tab == FavoritesTab::Tracks {
                        this.play_shuffled(cx);
                    }
                },
            )
            .children(self.render_download()),
        )
    }

    fn render_download(&self) -> Option<DownloadToggle> {
        let tracks = self.tracks.loved_positions.iter();
        (self.tab == FavoritesTab::Tracks).then(|| {
            DownloadToggle::for_pill(
                OfflineCollection::LovedTracks,
                "Loved Tracks",
                self.tracks.is_parsed.then(|| {
                    tracks
                        .map(|position| self.tracks.tracks[*position].id)
                        .collect()
                }),
            )
        })
    }

    pub(super) fn render_tabs(&self, theme: &DerivedTheme, cx: &mut Context<Self>) -> AnyElement {
        let hover_bg = theme.bg_inset;
        let tabs: Vec<Stateful<Div>> = FavoritesTab::ALL
            .into_iter()
            .map(|tab| {
                div()
                    .id(tab.label())
                    .debug_selector(|| format!("favorites-{tab:?}"))
                    .px_4()
                    .py(px(6.))
                    .rounded_full()
                    .cursor_pointer()
                    .text_size(px(13.))
                    .font_weight(TypeRole::LabelLarge.weight())
                    .map(|this| match self.tab == tab {
                        true => this.bg(theme.text_primary).text_color(theme.bg_base),
                        false => this
                            .bg(theme.hl_med)
                            .text_color(theme.text_secondary)
                            .hover(move |style| style.bg(hover_bg)),
                    })
                    .child(tab.label())
                    .on_click(cx.listener(move |this, _, _, cx| this.select_tab(tab, cx)))
            })
            .collect();
        render_page_column()
            .px_8()
            .pb_4()
            .h(px(TABS_HEIGHT))
            .flex()
            .items_center()
            .gap_2()
            .children(tabs)
            .into_any_element()
    }
}
