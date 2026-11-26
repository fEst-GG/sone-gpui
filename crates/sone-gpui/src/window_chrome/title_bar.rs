use gpui_kit::*;

use crate::appearance::{new_tooltip, render_tracked_text, DerivedTheme, TypeRole};
use crate::main_window::MainWindow;

pub const TITLE_BAR_HEIGHT: f32 = 32.;
const INACTIVE_OPACITY: f32 = 0.5;
const INACTIVE_CONTROLS_OPACITY: f32 = 0.6;
const CONTROL_WIDTH: f32 = 28.;
const CONTROL_GAP: f32 = 4.;
const CLOSE_HOVER_TEXT: u32 = 0xef4444ff;
const PRESSED_DIMMING: f32 = 0.8;

struct GlyphColors {
    rest: Rgba,
    hover: Rgba,
    pressed: Rgba,
}

fn dim(color: Rgba) -> Rgba {
    Rgba {
        r: color.r * PRESSED_DIMMING,
        g: color.g * PRESSED_DIMMING,
        b: color.b * PRESSED_DIMMING,
        a: color.a,
    }
}

fn pick_glyph_colors(hover: Rgba, theme: &DerivedTheme) -> GlyphColors {
    GlyphColors {
        rest: theme.text_muted,
        hover,
        pressed: dim(hover),
    }
}

fn toggle_maximize(window: &mut Window) {
    if window.is_fullscreen() {
        window.toggle_fullscreen();
    } else {
        window.zoom_window();
    }
}

fn render_control(
    id: &'static str,
    tooltip: &'static str,
    icon: &'static str,
    icon_size: f32,
    colors: GlyphColors,
    on_click: impl Fn(&mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let (hover, pressed) = (colors.hover, colors.pressed);
    div()
        .id(id)
        .debug_selector(move || id.into())
        .w(px(CONTROL_WIDTH))
        .h_full()
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .text_color(colors.rest)
        .hover(move |style| style.text_color(hover))
        .active(move |style| style.text_color(pressed))
        .tooltip(move |window, cx| new_tooltip(tooltip).build(window, cx))
        .child(svg().path(icon).size(px(icon_size)))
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
    let (maximize_icon, maximize_tooltip) = if window.is_fullscreen() {
        (("icons/minimize-2.svg", 12.), "Exit full screen")
    } else if window.is_maximized() {
        (("icons/copy.svg", 12.), "Restore")
    } else {
        (("icons/square.svg", 12.), "Maximize")
    };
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
                .gap(px(CONTROL_GAP))
                .h_full()
                .pr_2()
                .opacity(controls_opacity)
                .child(render_control(
                    "window-minimize",
                    "Minimize",
                    "icons/minus.svg",
                    14.,
                    pick_glyph_colors(theme.text_primary, theme),
                    |window, _| {
                        if window.is_fullscreen() {
                            window.toggle_fullscreen();
                        }
                        window.minimize_window();
                    },
                ))
                .child(render_control(
                    "window-maximize",
                    maximize_tooltip,
                    maximize_icon.0,
                    maximize_icon.1,
                    pick_glyph_colors(theme.text_primary, theme),
                    |window, _| toggle_maximize(window),
                ))
                .child(render_control(
                    "window-close",
                    "Close",
                    "icons/x.svg",
                    14.,
                    pick_glyph_colors(rgba(CLOSE_HOVER_TEXT), theme),
                    MainWindow::close,
                )),
        )
}

#[cfg(test)]
mod tests {
    use gpui_kit::base::Root;
    use gpui_kit::{
        div, px, rgba, size, AppContext, Context, IntoElement, ParentElement, Render,
        TestAppContext, Window,
    };

    use super::{
        pick_glyph_colors, render_title_bar, CLOSE_HOVER_TEXT, CONTROL_GAP, CONTROL_WIDTH,
    };
    use crate::appearance::{apply_theme, DerivedTheme, DEFAULT_THEME};

    struct Harness;

    impl Render for Harness {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            div().child(render_title_bar(window, DerivedTheme::global(cx)))
        }
    }

    fn draw_bar(cx: &mut TestAppContext) -> gpui_kit::VisualTestContext {
        cx.update(|cx| {
            gpui_kit::init(cx);
            apply_theme(DEFAULT_THEME, cx);
        });
        let (_, cx) = cx.add_window_view(|window, cx| Root::new(cx.new(|_| Harness), window, cx));
        cx.simulate_resize(size(px(800.), px(200.)));
        cx.update(|window, cx| window.draw(cx).clear(cx));
        cx.clone()
    }

    #[gpui_kit::test]
    fn the_glyph_colors_change_on_hover_and_dim_on_press_and_close_turns_red(
        cx: &mut TestAppContext,
    ) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            apply_theme(DEFAULT_THEME, cx);
        });
        let theme = cx.update(|cx| *DerivedTheme::global(cx));
        let plain = pick_glyph_colors(theme.text_primary, &theme);
        assert_eq!(plain.rest, theme.text_muted);
        assert_eq!(plain.hover, theme.text_primary);
        let close = pick_glyph_colors(rgba(CLOSE_HOVER_TEXT), &theme);
        assert_eq!(close.hover, rgba(0xef4444ff));
        for colors in [plain, close] {
            assert_ne!(colors.rest, colors.hover);
            assert!(colors.pressed.r < colors.hover.r && colors.pressed.g <= colors.hover.g);
        }
    }

    #[gpui_kit::test]
    fn the_controls_fill_the_bar_height_without_a_background(cx: &mut TestAppContext) {
        let mut cx = draw_bar(cx);
        let bar = cx.debug_bounds("title-bar").unwrap();
        let controls = ["window-minimize", "window-maximize", "window-close"]
            .map(|id| cx.debug_bounds(id).unwrap());
        for control in controls {
            assert_eq!(
                control.size,
                size(px(CONTROL_WIDTH), bar.size.height - px(1.))
            );
        }
        for pair in controls.windows(2) {
            assert_eq!(pair[1].left() - pair[0].right(), px(CONTROL_GAP));
        }
    }
}
