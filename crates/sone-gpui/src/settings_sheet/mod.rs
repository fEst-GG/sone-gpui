pub(crate) mod controls;
mod discord;
mod general;
mod header;
mod host;
mod nav;
mod network;
mod playback;
mod scrobble;
#[cfg(test)]
mod tests;
mod themes;
mod utilities;

use std::time::Duration;

use gpui_kit::*;

use crate::appearance::{ease_out, has_overflow, render_scrollbar, DerivedTheme, SCROLLBAR_WIDTH};
use crate::playback::Player;
use crate::smooth_scroll::SmoothScroll;
use controls::render_section_header;
use discord::DiscordTab;
use general::GeneralTab;
use header::render_header;
use nav::{render_group_label, NavTab, GROUPS};
use network::NetworkTab;
use playback::PlaybackTab;
use scrobble::ScrobbleTab;
use themes::ThemesTab;
use utilities::UtilitiesTab;

pub use host::{RefreshRequested, SettingsHost};
pub use nav::TabId;

const PANEL_MAX_WIDTH: f32 = 800.;
const PANEL_MAX_HEIGHT: f32 = 740.;
const PANEL_HEIGHT_FRACTION: f32 = 0.94;
const NAV_WIDTH: f32 = 204.;
const CONTENT_MAX_WIDTH: f32 = 600.;
const FADE_DURATION: Duration = Duration::from_millis(200);
const PANEL_DURATION: Duration = Duration::from_millis(220);
const PANEL_OFFSET: f32 = 10.;

pub struct SheetClosed;

pub(super) enum TabView {
    Playback(Entity<PlaybackTab>),
    General(Entity<GeneralTab>),
    Scrobble(Entity<ScrobbleTab>),
    Discord(Entity<DiscordTab>),
    Network(Entity<NetworkTab>),
    Themes(Entity<ThemesTab>),
    Utilities(Entity<UtilitiesTab>),
    TitleOnly,
}

pub struct SettingsSheet {
    active_tab: TabId,
    tab_view: TabView,
    player: Entity<Player>,
    focus_handle: FocusHandle,
    content_scroll: ScrollHandle,
    smooth_scroll: SmoothScroll,
    nav_scroll: ScrollHandle,
}

impl EventEmitter<SheetClosed> for SettingsSheet {}

impl SettingsSheet {
    pub fn new(initial_tab: TabId, player: Entity<Player>, cx: &mut Context<Self>) -> Self {
        let content_scroll = ScrollHandle::new();
        Self {
            active_tab: initial_tab,
            tab_view: Self::build_tab_view(initial_tab, &player, cx),
            player,
            focus_handle: cx.focus_handle(),
            smooth_scroll: SmoothScroll::new(&content_scroll),
            content_scroll,
            nav_scroll: ScrollHandle::new(),
        }
    }

    fn build_tab_view(tab: TabId, player: &Entity<Player>, cx: &mut Context<Self>) -> TabView {
        match tab {
            TabId::Playback => {
                let player = player.clone();
                TabView::Playback(cx.new(|cx| PlaybackTab::new(player, cx)))
            }
            TabId::General => TabView::General(cx.new(GeneralTab::new)),
            TabId::Scrobble => TabView::Scrobble(cx.new(ScrobbleTab::new)),
            TabId::Discord => {
                let player = player.clone();
                let is_snap = std::env::var_os("SNAP").is_some();
                TabView::Discord(cx.new(|cx| DiscordTab::new(player, is_snap, cx)))
            }
            TabId::Network => TabView::Network(cx.new(NetworkTab::new)),
            TabId::Themes => TabView::Themes(cx.new(ThemesTab::new)),
            TabId::Utilities => TabView::Utilities(cx.new(UtilitiesTab::new)),
            _ => TabView::TitleOnly,
        }
    }

    fn close(&mut self, cx: &mut Context<Self>) {
        cx.emit(SheetClosed);
    }

    fn select(&mut self, tab: TabId, cx: &mut Context<Self>) {
        if self.active_tab == tab {
            return;
        }
        self.active_tab = tab;
        self.tab_view = Self::build_tab_view(tab, &self.player, cx);
        cx.notify();
    }

    fn render_nav(&self, theme: &DerivedTheme, cx: &mut Context<Self>) -> impl IntoElement {
        let sheet = cx.entity();
        div()
            .relative()
            .w(px(NAV_WIDTH))
            .flex_shrink_0()
            .h_full()
            .border_r_1()
            .border_color(theme.border_subtle)
            .child(
                div()
                    .id("settings-nav")
                    .size_full()
                    .flex()
                    .flex_col()
                    .gap(px(2.))
                    .px_3()
                    .py_4()
                    .overflow_y_scroll()
                    .track_scroll(&self.nav_scroll)
                    .children(
                        GROUPS
                            .iter()
                            .enumerate()
                            .flat_map(|(index, (label, tabs))| {
                                let sheet = sheet.clone();
                                let active_tab = self.active_tab;
                                std::iter::once(
                                    render_group_label(label, index == 0, theme).into_any_element(),
                                )
                                .chain(tabs.iter().map(
                                    move |tab| {
                                        let sheet = sheet.clone();
                                        NavTab::new(*tab, active_tab == *tab, move |tab, _, cx| {
                                            sheet.update(cx, |sheet, cx| sheet.select(tab, cx))
                                        })
                                        .into_any_element()
                                    },
                                ))
                            }),
                    ),
            )
            .child(render_scrollbar(&self.nav_scroll, theme))
    }

    fn render_content(&self, theme: &DerivedTheme) -> impl IntoElement {
        let gutter = match has_overflow(&self.content_scroll) {
            true => SCROLLBAR_WIDTH,
            false => 0.,
        };
        div()
            .relative()
            .flex_1()
            .min_w_0()
            .h_full()
            .child(
                div()
                    .id("settings-content")
                    .debug_selector(|| "settings-content".into())
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(&self.content_scroll)
                    .pl_6()
                    .pr(px(24. + gutter))
                    .py_6()
                    .child(
                        div().w_full().max_w(px(CONTENT_MAX_WIDTH)).mx_auto().child(
                            match &self.tab_view {
                                TabView::Playback(tab) => tab.clone().into_any_element(),
                                TabView::General(tab) => tab.clone().into_any_element(),
                                TabView::Scrobble(tab) => tab.clone().into_any_element(),
                                TabView::Discord(tab) => tab.clone().into_any_element(),
                                TabView::Network(tab) => tab.clone().into_any_element(),
                                TabView::Themes(tab) => tab.clone().into_any_element(),
                                TabView::Utilities(tab) => tab.clone().into_any_element(),
                                TabView::TitleOnly => {
                                    render_section_header(self.active_tab.label(), true, theme)
                                        .into_any_element()
                                }
                            },
                        ),
                    ),
            )
            .child(self.smooth_scroll.render_listener())
            .child(render_scrollbar(&self.content_scroll, theme))
    }
}

impl Render for SettingsSheet {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        if window.focused(cx).is_none() {
            window.focus(&self.focus_handle, cx);
        }
        let prompt = match &self.tab_view {
            TabView::Playback(tab) => tab.read(cx).render_prompt(tab),
            TabView::General(_)
            | TabView::Scrobble(_)
            | TabView::Discord(_)
            | TabView::Network(_)
            | TabView::Themes(_)
            | TabView::Utilities(_)
            | TabView::TitleOnly => None,
        };
        let panel = div()
            .id("settings-panel")
            .debug_selector(|| "settings-panel".into())
            .track_focus(&self.focus_handle)
            .w_full()
            .max_w(px(PANEL_MAX_WIDTH))
            .h(relative(PANEL_HEIGHT_FRACTION))
            .max_h(px(PANEL_MAX_HEIGHT))
            .flex()
            .flex_col()
            .overflow_hidden()
            .rounded(px(18.))
            .border_1()
            .border_color(theme.border_subtle)
            .bg(theme.bg_elevated)
            .shadow_2xl()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
            .child(render_header(&theme, cx))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .child(self.render_nav(&theme, cx))
                    .child(self.render_content(&theme)),
            )
            .with_animation(
                "settings-panel-in",
                Animation::new(PANEL_DURATION).with_easing(ease_out),
                |this, progress| {
                    this.opacity(progress)
                        .relative()
                        .top(px(PANEL_OFFSET * (1. - progress)))
                },
            );
        div()
            .id("settings-sheet")
            .debug_selector(|| "settings-sheet".into())
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(black().opacity(0.55))
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| this.close(cx)),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|this, _, _, cx| this.close(cx)),
            )
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, cx| {
                if event.keystroke.key == "escape" {
                    cx.stop_propagation();
                    this.close(cx);
                }
            }))
            .child(panel)
            .children(prompt)
            .with_animation(
                "settings-sheet-in",
                Animation::new(FADE_DURATION).with_easing(ease_out),
                |this, progress| this.opacity(progress),
            )
    }
}
