use gpui_kit::*;

use super::Layout;
use crate::appearance::DerivedTheme;
use crate::navigation::render_sidebar;
use crate::now_playing::PLAYER_BAR_HEIGHT;
use crate::redraw::render_cached;

impl Layout {
    pub(super) fn render_desktop(
        &self,
        header: Div,
        theme: &DerivedTheme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let sidebar = self.sidebar.read(cx);
        let page_area = match sidebar.is_fullscreen() {
            true => render_cached(sidebar.panel().clone(), window),
            false => render_cached(self.page_area.clone(), window),
        };
        let content = div()
            .size_full()
            .flex()
            .flex_col()
            .child(header)
            .child(page_area.flex_1().min_h_0())
            .into_any_element();
        render_layout(
            theme,
            render_sidebar(&self.sidebar, window, cx),
            content,
            render_cached(self.player_bar.clone(), window)
                .w_full()
                .h(px(PLAYER_BAR_HEIGHT))
                .flex_shrink_0(),
        )
    }
}

pub fn render_layout(
    theme: &DerivedTheme,
    sidebar: impl IntoElement,
    content: AnyElement,
    player_bar: impl IntoElement,
) -> Div {
    div()
        .size_full()
        .flex()
        .flex_col()
        .bg(theme.bg_overlay)
        .text_color(theme.text_primary)
        .overflow_hidden()
        .child(
            div()
                .flex()
                .flex_1()
                .min_h_0()
                .overflow_hidden()
                .child(sidebar)
                .child(
                    div()
                        .flex_1()
                        .flex()
                        .flex_col()
                        .min_w_0()
                        .bg(theme.bg_base)
                        .child(content),
                ),
        )
        .child(player_bar)
}
