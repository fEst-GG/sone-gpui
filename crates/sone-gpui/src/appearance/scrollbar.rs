use gpui_kit::component::scroll::{Scrollbar, ScrollbarHandle};
use gpui_kit::*;

use super::DerivedTheme;

pub const SCROLLBAR_WIDTH: f32 = 10.;
const THUMB_WIDTH: f32 = 4.;
const THUMB_INSET: f32 = 3.;

pub fn render_scrollbar<H: ScrollbarHandle + Clone>(handle: &H, theme: &DerivedTheme) -> Scrollbar {
    let thumb = theme.scrollbar;
    let thumb_hover = theme.scrollbar_hover;
    Scrollbar::vertical(handle).styles(move |styles| {
        styles
            .track(|track| track.bg(transparent_black()).width(px(SCROLLBAR_WIDTH)))
            .thumb(move |style| {
                style
                    .bg(thumb)
                    .width(px(THUMB_WIDTH))
                    .inset(px(THUMB_INSET))
                    .radius(px(THUMB_WIDTH / 2.))
            })
            .thumb_hover(move |style| style.bg(thumb_hover))
            .thumb_active(move |style| style.bg(thumb_hover))
    })
}

pub fn has_overflow(handle: &ScrollHandle) -> bool {
    f32::from(handle.max_offset().y) > 0.
}
