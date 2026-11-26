use gpui_kit::*;

use super::page::render_page_root;
use crate::appearance::{DerivedTheme, TypeRole};
use crate::empty_state::{EmptySize, EmptyState};
use crate::navigation::{AppView, ViewSelected};

pub fn render_not_found_content(
    theme: &DerivedTheme,
    on_home: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> EmptyState {
    let hover_background = theme.accent_hover;
    EmptyState::new("Page not found")
        .size(EmptySize::Large)
        .icon("icons/compass.svg")
        .message("Something went wrong. The page you're looking for doesn't exist.")
        .action(
            div()
                .id("go-home")
                .debug_selector(|| "go-home".into())
                .mt_6()
                .px_6()
                .py_2()
                .rounded_full()
                .bg(theme.accent)
                .text_color(theme.on_accent)
                .text_size(px(14.))
                .font_weight(TypeRole::LabelLarge.emphasized_weight())
                .cursor_pointer()
                .hover(move |style| style.bg(hover_background))
                .child("Go home")
                .on_click(on_home),
        )
        .fill()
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
