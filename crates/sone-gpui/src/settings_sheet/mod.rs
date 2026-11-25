mod controls;
mod header;
mod nav;
#[cfg(test)]
mod tests;

use std::time::Duration;

use gpui_kit::*;

use crate::appearance::{ease_out, has_overflow, render_scrollbar, DerivedTheme, SCROLLBAR_WIDTH};
use crate::smooth_scroll::SmoothScroll;
use controls::render_section_header;
use header::render_header;
use nav::{render_group_label, NavTab, GROUPS};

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

pub struct SettingsSheet {
    active: TabId,
    focus_handle: FocusHandle,
    is_focus_pending: bool,
    content_scroll: ScrollHandle,
    smooth_scroll: SmoothScroll,
    nav_scroll: ScrollHandle,
}

impl EventEmitter<SheetClosed> for SettingsSheet {}

impl SettingsSheet {
    pub fn new(initial_tab: TabId, cx: &mut Context<Self>) -> Self {
        let content_scroll = ScrollHandle::new();
        Self {
            active: initial_tab,
            focus_handle: cx.focus_handle(),
            is_focus_pending: true,
            smooth_scroll: SmoothScroll::new(&content_scroll),
            content_scroll,
            nav_scroll: ScrollHandle::new(),
        }
    }

    fn close(&mut self, cx: &mut Context<Self>) {
        cx.emit(SheetClosed);
    }

    fn select(&mut self, tab: TabId, cx: &mut Context<Self>) {
        if self.active == tab {
            return;
        }
        self.active = tab;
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
                                let active = self.active;
                                std::iter::once(
                                    render_group_label(label, index == 0, theme).into_any_element(),
                                )
                                .chain(tabs.iter().map(
                                    move |tab| {
                                        let sheet = sheet.clone();
                                        NavTab::new(*tab, active == *tab, move |tab, _, cx| {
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
                        div()
                            .w_full()
                            .max_w(px(CONTENT_MAX_WIDTH))
                            .mx_auto()
                            .child(render_section_header(self.active.label(), true, theme)),
                    ),
            )
            .child(self.smooth_scroll.render_listener())
            .child(render_scrollbar(&self.content_scroll, theme))
    }
}

impl Render for SettingsSheet {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        if self.is_focus_pending {
            self.is_focus_pending = false;
            window.focus(&self.focus_handle, cx);
        }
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
            .with_animation(
                "settings-sheet-in",
                Animation::new(FADE_DURATION).with_easing(ease_out),
                |this, progress| this.opacity(progress),
            )
    }
}
