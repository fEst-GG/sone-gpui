use gpui_kit::component::input::Input;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use sone_store::OfflineCollection;

use super::{FavoritesTab, FavoritesView, TRACKS_SOURCE_ID, VIDEOS_SOURCE_ID};
use crate::appearance::{DerivedTheme, TypeRole};
use crate::library::track_list::render_page_column;
use crate::offline::DownloadToggle;

pub(super) const HEADER_HEIGHT: f32 = 433.;
pub(super) const TABS_HEIGHT: f32 = 48.;
const GRADIENT_START: u32 = 0x450af5;
const GRADIENT_MIDDLE: u32 = 0x8e2de2;
const GRADIENT_END: u32 = 0x00d2ff;

impl FavoritesView {
    pub(super) fn render_header(
        &self,
        theme: &DerivedTheme,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let filter = self.render_filter(theme, window, cx);
        div()
            .relative()
            .h(px(HEADER_HEIGHT))
            .child(self.banner.clone())
            .child(
                render_page_column()
                    .relative()
                    .child(self.render_summary(theme))
                    .child(self.render_controls(theme, cx))
                    .child(filter),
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
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(linear_gradient(
                        135.,
                        linear_color_stop(rgb(GRADIENT_MIDDLE), 0.5),
                        linear_color_stop(rgb(GRADIENT_END), 1.),
                    ))
                    .child(div().absolute().inset_0().rounded_lg().bg(linear_gradient(
                        135.,
                        linear_color_stop(rgb(GRADIENT_START), 0.),
                        linear_color_stop(rgb(GRADIENT_MIDDLE).alpha(0.), 0.5),
                    )))
                    .child(
                        svg()
                            .path("icons/heart-filled.svg")
                            .size(px(80.))
                            .text_color(white()),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap_2()
                    .pb_1()
                    .min_w_0()
                    .child(
                        div()
                            .text_size(px(12.))
                            .font_weight(TypeRole::LabelMedium.emphasized_weight())
                            .text_color(theme.text_secondary)
                            .child("COLLECTION"),
                    )
                    .child(
                        div()
                            .text_size(px(42.))
                            .line_height(px(42.))
                            .font_weight(TypeRole::DisplayMedium.emphasized_weight())
                            .text_color(theme.text_primary)
                            .child("Loved Tracks"),
                    )
                    .child(
                        div()
                            .mt_2()
                            .text_size(px(12.))
                            .font_weight(TypeRole::LabelMedium.weight())
                            .text_color(theme.text_muted)
                            .child(format!("{count} TRACK{plural}")),
                    ),
            )
    }

    fn render_controls(&self, theme: &DerivedTheme, cx: &mut Context<Self>) -> Div {
        let source_id = match self.tab {
            FavoritesTab::Tracks => TRACKS_SOURCE_ID,
            FavoritesTab::Videos => VIDEOS_SOURCE_ID,
        };
        let player = self.player.read(cx);
        let is_this_source = player.source().is_some_and(|source| source.id == source_id);
        let (icon, label) = match (is_this_source, player.is_playing()) {
            (true, true) => ("icons/pause-filled.svg", "Pause"),
            (true, false) => ("icons/play-filled.svg", "Resume"),
            (false, _) => ("icons/play-filled.svg", "Play"),
        };
        let button_hover = theme.bg_button.alpha(0.6);
        let render_button = |id: &'static str, icon: &'static str, color: Rgba| {
            div()
                .id(id)
                .debug_selector(move || id.into())
                .flex()
                .items_center()
                .gap_2()
                .px_6()
                .py(px(10.))
                .rounded_full()
                .cursor_pointer()
                .text_size(px(14.))
                .font_weight(TypeRole::LabelLarge.emphasized_weight())
                .text_color(color)
                .child(svg().path(icon).size(px(18.)).text_color(color))
        };
        div()
            .px_8()
            .py_5()
            .flex()
            .items_center()
            .gap_3()
            .child(
                render_button("favorites-play", icon, theme.on_accent)
                    .bg(theme.accent)
                    .shadow_lg()
                    .child(label)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        if is_this_source {
                            this.player.update(cx, |player, cx| player.toggle_play(cx));
                        } else if this.tab == FavoritesTab::Tracks {
                            this.play_all(cx);
                        }
                    })),
            )
            .child(
                render_button("favorites-shuffle", "icons/shuffle.svg", theme.text_primary)
                    .bg(theme.bg_button.alpha(0.4))
                    .hover(move |style| style.bg(button_hover))
                    .child("Shuffle")
                    .on_click(cx.listener(|this, _, _, cx| {
                        if this.tab == FavoritesTab::Tracks {
                            this.play_shuffled(cx);
                        }
                    })),
            )
            .children(self.render_download())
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

    fn render_filter(&self, theme: &DerivedTheme, window: &Window, cx: &App) -> Div {
        let is_focused = self.filter.read(cx).focus_handle(cx).is_focused(window);
        div().px_8().pb_4().child(
            div()
                .px(px(14.))
                .py(px(5.))
                .flex()
                .items_center()
                .gap_2()
                .rounded_md()
                .border_1()
                .border_color(if is_focused {
                    theme.border_subtle
                } else {
                    rgba(0x00000000)
                })
                .bg(theme.bg_surface_hover.alpha(0.6))
                .child(
                    svg()
                        .path("icons/search.svg")
                        .size(px(16.))
                        .flex_shrink_0()
                        .text_color(theme.text_disabled),
                )
                .child(
                    div()
                        .debug_selector(|| "favorites-filter".into())
                        .flex_1()
                        .min_w_0()
                        .text_size(px(13.))
                        .text_color(theme.text_primary)
                        .child(
                            Input::new(&self.filter)
                                .appearance(false)
                                .bordered(false)
                                .focus_bordered(false),
                        ),
                ),
        )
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
