use gpui_kit::*;

use crate::appearance::DerivedTheme;

const HEIGHT: f32 = 214.;
const COVER_GRADIENT_ANGLE: f32 = 140.;
const COVER_SHADE: f32 = 0.22;

fn make_tint(theme: &DerivedTheme, alpha: f32) -> Rgba {
    theme.text_primary.alpha(alpha)
}

fn render_cover(size: f32, radius: f32, theme: &DerivedTheme) -> Div {
    let shade = Rgba {
        r: theme.accent.r * COVER_SHADE,
        g: theme.accent.g * COVER_SHADE,
        b: theme.accent.b * COVER_SHADE,
        a: 1.,
    };
    div()
        .flex_shrink_0()
        .rounded(px(radius))
        .bg(linear_gradient(
            COVER_GRADIENT_ANGLE,
            linear_color_stop(theme.accent, 0.),
            linear_color_stop(shade, 1.),
        ))
        .h(px(size))
        .w_full()
}

fn render_bar(width: f32, height: f32, color: Rgba) -> Div {
    div()
        .w(relative(width))
        .h(px(height))
        .rounded(px(height / 2.))
        .flex_shrink_0()
        .bg(color)
}

fn render_title_bar(theme: &DerivedTheme) -> Div {
    div()
        .h(px(13.))
        .flex_shrink_0()
        .flex()
        .items_center()
        .gap(px(4.))
        .px(px(8.))
        .bg(theme.bg_sidebar)
        .border_b_1()
        .border_color(theme.border_subtle)
        .children((0..3).map(|_| div().size(px(5.)).rounded_full().bg(make_tint(theme, 0.22))))
}

fn render_sidebar(theme: &DerivedTheme) -> Div {
    div()
        .w(px(74.))
        .flex_shrink_0()
        .flex()
        .flex_col()
        .gap(px(7.))
        .px(px(9.))
        .py(px(10.))
        .overflow_hidden()
        .bg(theme.bg_sidebar)
        .child(
            div()
                .size(px(20.))
                .mb(px(2.))
                .rounded(px(6.))
                .bg(theme.accent),
        )
        .child(render_bar(0.8, 6., theme.accent))
        .child(render_bar(0.9, 6., make_tint(theme, 0.13)))
        .child(render_bar(0.9, 6., make_tint(theme, 0.13)))
        .child(
            div()
                .h(px(1.))
                .my(px(3.))
                .mb(px(4.))
                .bg(theme.border_subtle),
        )
        .children(
            [0.85, 0.78, 0.82, 0.68].map(|width| render_bar(width, 5., make_tint(theme, 0.09))),
        )
}

fn render_header(theme: &DerivedTheme) -> Div {
    div()
        .h(px(32.))
        .flex_shrink_0()
        .flex()
        .items_center()
        .gap(px(7.))
        .px(px(12.))
        .children((0..2).map(|_| {
            div()
                .size(px(13.))
                .rounded_full()
                .bg(make_tint(theme, 0.09))
        }))
        .child(
            div()
                .w(px(116.))
                .h(px(15.))
                .ml(px(5.))
                .rounded_full()
                .bg(theme.bg_surface)
                .border_1()
                .border_color(theme.border_subtle),
        )
        .child(
            div()
                .size(px(15.))
                .ml_auto()
                .rounded_full()
                .bg(theme.accent),
        )
}

fn render_card(theme: &DerivedTheme) -> Div {
    div()
        .flex_1()
        .flex()
        .flex_col()
        .gap(px(5.))
        .p(px(7.))
        .rounded(px(8.))
        .bg(theme.bg_surface)
        .border_1()
        .border_color(theme.border_subtle)
        .child(render_cover(40., 5., theme))
        .child(render_bar(0.72, 5., make_tint(theme, 0.22)))
}

fn render_content(theme: &DerivedTheme) -> Div {
    div()
        .flex_1()
        .min_h_0()
        .flex()
        .flex_col()
        .gap(px(9.))
        .px(px(12.))
        .pt(px(3.))
        .pb(px(12.))
        .child(
            div()
                .w(px(78.))
                .h(px(9.))
                .rounded(px(5.))
                .bg(make_tint(theme, 0.72)),
        )
        .child(
            div()
                .flex()
                .gap(px(9.))
                .children((0..4).map(|_| render_card(theme))),
        )
}

fn render_player(theme: &DerivedTheme) -> Div {
    div()
        .relative()
        .h(px(46.))
        .flex_shrink_0()
        .flex()
        .items_center()
        .gap(px(10.))
        .px(px(13.))
        .bg(theme.bg_elevated)
        .border_t_1()
        .border_color(theme.border_subtle)
        .child(
            div()
                .absolute()
                .top_0()
                .left_0()
                .right_0()
                .h(px(2.))
                .bg(make_tint(theme, 0.12))
                .child(div().h_full().w(relative(0.35)).bg(theme.accent)),
        )
        .child(
            div()
                .size(px(30.))
                .flex_shrink_0()
                .child(render_cover(30., 5., theme)),
        )
        .child(
            div()
                .w(px(78.))
                .flex()
                .flex_col()
                .gap(px(4.))
                .child(render_bar(0.72, 6., make_tint(theme, 0.6)))
                .child(render_bar(0.46, 5., make_tint(theme, 0.25))),
        )
        .child(
            div()
                .mx_auto()
                .flex()
                .items_center()
                .gap(px(9.))
                .child(div().size(px(8.)).rounded_full().bg(make_tint(theme, 0.3)))
                .child(div().size(px(20.)).rounded_full().bg(theme.accent))
                .child(div().size(px(8.)).rounded_full().bg(make_tint(theme, 0.3))),
        )
        .child(
            div()
                .w(px(40.))
                .h(px(4.))
                .ml_auto()
                .rounded(px(2.))
                .bg(make_tint(theme, 0.14)),
        )
}

pub fn render_preview(theme: &DerivedTheme) -> Div {
    div()
        .debug_selector(|| "theme-preview".into())
        .flex()
        .flex_col()
        .h(px(HEIGHT))
        .rounded(px(13.))
        .overflow_hidden()
        .bg(theme.bg_base)
        .border_1()
        .border_color(theme.border_subtle)
        .child(render_title_bar(theme))
        .child(
            div()
                .flex_1()
                .min_h_0()
                .flex()
                .child(render_sidebar(theme))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(render_header(theme))
                        .child(render_content(theme)),
                ),
        )
        .child(render_player(theme))
}
