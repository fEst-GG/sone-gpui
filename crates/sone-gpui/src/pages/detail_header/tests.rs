use gpui_kit::{
    div, px, size, AppContext, Context, IntoElement, Render, Styled, TestAppContext, VisualTestContext,
    Window,
};

use super::{DetailHeader, HeaderMetrics};
use crate::appearance::DerivedTheme;
use crate::pages::test_support::open_page;
use crate::window_layout::AdaptiveLayout;

struct HeaderPage {
    metrics: HeaderMetrics,
}

impl Render for HeaderPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        DetailHeader::new(
            div().size_full().bg(theme.bg_inset).into_any_element(),
            "Album",
            "A Title Long Enough To Fill One Column",
            div().size(px(42.)).into_any_element(),
            &theme,
        )
        .metrics(self.metrics.resolve(cx))
        .into_any_element()
    }
}

fn resize_to(cx: &mut VisualTestContext, width: f32, height: f32) {
    let viewport = size(px(width), px(height));
    cx.update(|_, cx| {
        AdaptiveLayout::global(cx)
            .update(cx, |layout, cx| layout.apply_viewport_size(viewport, cx))
    });
    cx.simulate_resize(viewport);
    cx.run_until_parked();
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

#[gpui_kit::test]
fn the_detail_header_stacks_the_cover_above_the_title_on_mobile(cx: &mut TestAppContext) {
    let _player = crate::pages::test_support::open_player(cx);
    let page = cx.new(|_| HeaderPage {
        metrics: HeaderMetrics::STANDARD,
    });
    let cx = open_page(cx, page.into());
    resize_to(cx, 620., 800.);

    let cover = cx.debug_bounds("detail-cover").expect("detail-cover");
    let title = cx.debug_bounds("detail-title").expect("detail-title");

    assert!(
        title.origin.y > cover.origin.y + cover.size.height,
        "the title must sit below the cover, title y {} vs cover bottom {}",
        f32::from(title.origin.y),
        f32::from(cover.origin.y + cover.size.height)
    );
    assert!(
        title.origin.x < cover.origin.x + cover.size.width,
        "the title must share the cover column, title x {} vs cover right {}",
        f32::from(title.origin.x),
        f32::from(cover.origin.x + cover.size.width)
    );
    assert!(
        (cover.center().x - px(310.)).abs() < px(2.),
        "the cover must be centered at 620 px wide"
    );
}
