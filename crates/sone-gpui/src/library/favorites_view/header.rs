use gpui_kit::*;
use sone_store::OfflineCollection;

use super::{FavoritesTab, FavoritesView, TRACKS_SOURCE_ID, VIDEOS_SOURCE_ID};
use crate::appearance::{render_loved_icon, render_tracked_text, DerivedTheme, TypeRole};
use crate::library::filter_input::FILTER_HEIGHT;
use crate::library::sort_menu::render_sort_menu;
use crate::library::track_list::render_page_column;
use crate::library::track_sort::TrackSort;
use crate::offline::DownloadToggle;
use crate::pages::controls::render_source_buttons;
use crate::pages::detail_header::{DetailHeader, HeaderMetrics};
use crate::pages::page::page_side_padding;
use crate::tab::Tab;
use crate::window_layout::AdaptiveLayout;

pub(super) const HEADER_HEIGHT: f32 = 430.;
const TABS_HEIGHT: f32 = 31.;
pub(super) const COLUMN_HEADER_HEIGHT: f32 = 51.;

pub(super) fn measure_header(metrics: HeaderMetrics) -> f32 {
    metrics.measure_height(HEADER_HEIGHT, measure_filter_row(metrics))
}

pub(super) fn measure_filter_row(metrics: HeaderMetrics) -> f32 {
    FILTER_HEIGHT + metrics.row_bottom()
}

pub(super) fn measure_tabs(metrics: HeaderMetrics) -> f32 {
    TABS_HEIGHT + metrics.row_bottom()
}

impl FavoritesView {
    pub(super) fn render_header(
        &self,
        is_collapsed: bool,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let metrics = HeaderMetrics::LOVED_TRACKS.resolve(cx);
        let buttons = self.render_buttons("favorites", cx);
        let count = self.tracks.loved_positions.len();
        let plural = if count == 1 { "" } else { "S" };
        let cover = div()
            .relative()
            .size_full()
            .rounded_lg()
            .overflow_hidden()
            .shadow_2xl()
            .child(render_loved_icon(
                metrics.scale_to_cover(80.),
                Corners::all(px(8.)),
            ));
        let header = DetailHeader::new(
            cover.into_any_element(),
            "Collection",
            "Loved Tracks",
            buttons.into_any_element(),
            theme,
        )
        .metrics(metrics);
        let header = match metrics.is_stacked() {
            true => header.with_measured_size(self.header_size.clone()),
            false => header.height(measure_header(metrics)),
        };
        header
            .banner(self.banner.clone())
            .details([div()
                .mt(px(9.))
                .text_size(px(12.))
                .font_weight(TypeRole::LabelMedium.weight())
                .text_color(theme.text_muted)
                .line_height(px(18.))
                .child(render_tracked_text(
                    &format!("{count} TRACK{plural}"),
                    12.,
                    0.025,
                ))
                .into_any_element()])
            .footer(match is_collapsed {
                true => div().h(px(measure_filter_row(metrics))),
                false => self.render_filter_row(cx),
            })
            .into_any_element()
    }

    pub(super) fn source_id(&self) -> &'static str {
        match self.tab {
            FavoritesTab::Tracks => TRACKS_SOURCE_ID,
            FavoritesTab::Videos => VIDEOS_SOURCE_ID,
        }
    }

    pub(super) fn render_buttons(&self, prefix: &'static str, cx: &mut Context<Self>) -> Div {
        render_source_buttons(
            prefix,
            ("favorites", self.source_id()),
            &self.player,
            cx,
            |this: &mut Self, cx| this.play_all(cx),
            |this: &mut Self, cx| this.play_shuffled(cx),
        )
        .children(self.render_download())
    }

    pub(super) fn render_filter_row(&self, cx: &mut Context<Self>) -> Div {
        let metrics = HeaderMetrics::LOVED_TRACKS.resolve(cx);
        let row = div().px(page_side_padding(cx)).pb(px(metrics.row_bottom()));
        if !AdaptiveLayout::uses_mobile_shell(cx) || self.tab != FavoritesTab::Tracks {
            return row.child(self.filter.clone());
        }
        let sort = Some(self.sort).filter(|sort| *sort != TrackSort::default());
        row.child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(div().flex_1().min_w_0().child(self.filter.clone()))
                .child(render_sort_menu(
                    &self.sort_menu,
                    sort,
                    true,
                    |this: &mut Self| &mut this.sort_menu,
                    Self::choose_sort,
                    cx,
                )),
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

    pub(super) fn render_tabs(&self, cx: &mut Context<Self>) -> AnyElement {
        let metrics = HeaderMetrics::LOVED_TRACKS.resolve(cx);
        let tabs: Vec<Tab> = FavoritesTab::ALL
            .into_iter()
            .map(|tab| {
                Tab::new(tab.label(), tab.label())
                    .selector(format!("favorites-{tab:?}"))
                    .active(self.tab == tab)
                    .on_click(cx.listener(move |this, _, _, cx| this.select_tab(tab, cx)))
            })
            .collect();
        render_page_column()
            .px(page_side_padding(cx))
            .pb(px(metrics.row_bottom()))
            .h(px(measure_tabs(metrics)))
            .flex()
            .items_center()
            .gap_2()
            .children(tabs)
            .into_any_element()
    }
}
