use gpui_kit::*;

use super::{Home, HomeTab};
use crate::appearance::DerivedTheme;
use crate::empty_state::EmptyState;
use crate::pages::load_error::render_load_error;
use crate::tab::Tab;

pub fn render_tabs(
    tabs: &[HomeTab],
    active_slug: &str,
    bottom_margin: f32,
    cx: &mut Context<Home>,
) -> Div {
    let row = div().flex().gap_2().mb(px(bottom_margin));
    row.children(tabs.iter().map(|tab| {
        let slug = tab.slug.clone();
        Tab::new(
            SharedString::from(format!("home-tab-{}", tab.slug)),
            tab.name.clone(),
        )
        .active(tab.slug == active_slug)
        .on_click(cx.listener(move |this, _, _, cx| this.select_tab(&slug, cx)))
    }))
}

pub fn render_retry(message: &str, cx: &mut Context<Home>) -> EmptyState {
    let theme = *DerivedTheme::global(cx);
    render_load_error(
        "Couldn't load Home",
        message,
        "home-retry",
        None,
        &theme,
        cx,
        |this, cx| this.retry(cx),
    )
    .fill()
}
