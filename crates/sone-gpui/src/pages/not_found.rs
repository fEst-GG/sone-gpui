use gpui_kit::*;

use super::page::render_page_root;
use crate::appearance::{DerivedTheme, TypeRole};
use crate::navigation::{AppView, ViewSelected};

pub fn render_not_found_content(
    theme: &DerivedTheme,
    on_home: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Div {
    div()
        .size_full()
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap_4()
        .px_8()
        .text_center()
        .child(
            svg()
                .path("icons/compass.svg")
                .size(px(48.))
                .text_color(theme.text_disabled),
        )
        .child(
            div()
                .text_size(px(18.))
                .line_height(px(28.))
                .font_weight(TypeRole::TitleMedium.emphasized_weight())
                .text_color(theme.text_primary)
                .child("Page not found"),
        )
        .child(
            div()
                .max_w(px(448.))
                .text_size(px(14.))
                .line_height(px(20.))
                .font_weight(TypeRole::BodyMedium.weight())
                .text_color(theme.text_muted)
                .child("Something went wrong. The page you're looking for doesn't exist."),
        )
        .child({
            let hover_bg = theme.accent_hover;
            div()
                .id("go-home")
                .debug_selector(|| "go-home".into())
                .mt_2()
                .px_6()
                .py_2()
                .rounded_full()
                .bg(theme.accent)
                .text_color(theme.on_accent)
                .text_size(px(14.))
                .font_weight(TypeRole::LabelLarge.emphasized_weight())
                .cursor_pointer()
                .hover(move |style| style.bg(hover_bg))
                .child("Go home")
                .on_click(on_home)
        })
}

pub struct NotFound;

impl EventEmitter<ViewSelected> for NotFound {}

impl Render for NotFound {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        render_page_root(&theme)
            .h_full()
            .child(render_not_found_content(
                &theme,
                cx.listener(|_, _, _, cx| cx.emit(ViewSelected(AppView::Home))),
            ))
    }
}
