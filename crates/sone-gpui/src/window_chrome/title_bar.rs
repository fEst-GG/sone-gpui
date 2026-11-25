use gpui_kit::*;

use crate::appearance::{render_tracked_text, DerivedTheme, TypeRole};
use crate::main_window::MainWindow;

pub const TITLE_BAR_HEIGHT: f32 = 32.;
const INACTIVE_OPACITY: f32 = 0.5;
const INACTIVE_CONTROLS_OPACITY: f32 = 0.6;
const CLOSE_HOVER_BG: u32 = 0xef4444cc;

fn toggle_maximize(window: &mut Window) {
    if window.is_fullscreen() {
        window.toggle_fullscreen();
    } else {
        window.zoom_window();
    }
}

fn render_control(
    id: &'static str,
    icon: &'static str,
    icon_size: f32,
    hover_bg: Rgba,
    hover_text: Rgba,
    theme: &DerivedTheme,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let group = SharedString::from(id);
    div()
        .id(id)
        .group(group.clone())
        .size(px(28.))
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(move |style| style.bg(hover_bg))
        .child(
            svg()
                .path(icon)
                .size(px(icon_size))
                .text_color(theme.text_muted)
                .group_hover(group, move |style| style.text_color(hover_text)),
        )
        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
        .on_click(move |_, window, cx| on_click(window, cx))
}

pub fn render_title_bar(window: &Window, theme: &DerivedTheme) -> impl IntoElement {
    let is_active = window.is_window_active();
    let state_opacity = if is_active { 1. } else { INACTIVE_OPACITY };
    let controls_opacity = if is_active {
        1.
    } else {
        INACTIVE_CONTROLS_OPACITY
    };
    let maximize_icon = if window.is_fullscreen() {
        ("icons/minimize-2.svg", 12.)
    } else if window.is_maximized() {
        ("icons/copy.svg", 12.)
    } else {
        ("icons/square.svg", 12.)
    };
    let close_hover_bg = rgba(CLOSE_HOVER_BG);
    div()
        .id("title-bar")
        .debug_selector(|| "title-bar".to_string())
        .flex()
        .flex_shrink_0()
        .items_center()
        .justify_between()
        .h(px(TITLE_BAR_HEIGHT))
        .bg(theme.bg_surface)
        .border_b_1()
        .border_color(theme.border_subtle)
        .on_mouse_down(MouseButton::Left, |event, window, _| {
            if event.click_count == 2 {
                toggle_maximize(window);
            } else {
                window.start_window_move();
            }
        })
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .h_full()
                .pl_3()
                .pr_4()
                .opacity(state_opacity)
                .child(img("icons/sone-icon.png").size(px(16.)))
                .child(
                    render_tracked_text("SONE", 11., 0.05)
                        .font_weight(TypeRole::BodyMedium.emphasized_weight())
                        .text_color(theme.text_primary),
                )
                .child(
                    div()
                        .size(px(6.))
                        .flex_shrink_0()
                        .rounded_full()
                        .bg(theme.accent),
                ),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap_1()
                .h_full()
                .pr_2()
                .opacity(controls_opacity)
                .child(render_control(
                    "window-minimize",
                    "icons/minus.svg",
                    14.,
                    theme.bg_button_hover,
                    theme.text_primary,
                    theme,
                    |window, _| {
                        if window.is_fullscreen() {
                            window.toggle_fullscreen();
                        }
                        window.minimize_window();
                    },
                ))
                .child(render_control(
                    "window-maximize",
                    maximize_icon.0,
                    maximize_icon.1,
                    theme.bg_button_hover,
                    theme.text_primary,
                    theme,
                    |window, _| toggle_maximize(window),
                ))
                .child(render_control(
                    "window-close",
                    "icons/x.svg",
                    14.,
                    close_hover_bg,
                    rgba(0xffffffff),
                    theme,
                    MainWindow::close,
                )),
        )
}
