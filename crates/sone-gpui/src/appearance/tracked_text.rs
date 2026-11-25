use gpui_kit::*;

pub fn render_tracked_text(text: &str, size: f32, tracking_em: f32) -> Div {
    let gap = px(size * tracking_em);
    let mut container = div().flex().flex_wrap().text_size(px(size));
    for word in text.split_inclusive(' ') {
        let glyphs: Vec<Div> = word
            .chars()
            .map(|glyph| div().mr(gap).child(glyph.to_string()))
            .collect();
        container = container.child(div().flex().flex_shrink_0().children(glyphs));
    }
    container
}

pub fn render_tracked_line(text: &str, size: f32, tracking_em: f32) -> Div {
    let gap = px(size * tracking_em);
    let glyphs: Vec<Div> = text
        .chars()
        .map(|glyph| div().flex_shrink_0().mr(gap).child(glyph.to_string()))
        .collect();
    div()
        .flex()
        .min_w_0()
        .overflow_hidden()
        .whitespace_nowrap()
        .text_size(px(size))
        .children(glyphs)
}

#[cfg(test)]
mod tests {
    use gpui_kit::base::Root;
    use gpui_kit::{
        div, px, size, AppContext, Context, InteractiveElement, IntoElement, ParentElement, Render,
        Styled, TestAppContext, Window,
    };

    use super::render_tracked_text;
    use crate::appearance::{apply_theme, DEFAULT_THEME};

    struct Harness(f32);

    impl Render for Harness {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div().flex().child(
                render_tracked_text("TITLE ARTIST", 20., self.0)
                    .debug_selector(|| "tracked".to_string())
                    .w_auto(),
            )
        }
    }

    fn measure_width(cx: &mut TestAppContext, tracking_em: f32) -> f32 {
        cx.update(|cx| {
            gpui_kit::init(cx);
            apply_theme(DEFAULT_THEME, cx);
        });
        let (_, cx) = cx
            .add_window_view(|window, cx| Root::new(cx.new(|_| Harness(tracking_em)), window, cx));
        cx.simulate_resize(size(px(1200.), px(800.)));
        cx.update(|window, cx| window.draw(cx).clear(cx));
        f32::from(cx.debug_bounds("tracked").unwrap().size.width)
    }

    #[gpui_kit::test]
    fn each_glyph_adds_the_tracking_gap(cx: &mut TestAppContext) {
        let plain = measure_width(cx, 0.);
        let tracked_width = measure_width(cx, 0.1);
        let glyph_count = "TITLE ARTIST".chars().count() as f32;
        assert!((tracked_width - plain - glyph_count * 2.).abs() < 0.5);
    }
}
