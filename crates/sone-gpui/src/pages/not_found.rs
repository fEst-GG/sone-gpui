use gpui_kit::*;

use super::page::render_page_root;
use crate::appearance::DerivedTheme;
use crate::button::{Button, ButtonVariant};
use crate::empty_state::{EmptySize, EmptyState};
use crate::navigation::{AppView, ViewSelected};

pub fn render_not_found_content(
    on_home: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> EmptyState {
    EmptyState::new("Page not found")
        .size(EmptySize::Large)
        .icon("icons/compass.svg")
        .message("Something went wrong. The page you're looking for doesn't exist.")
        .action(
            div().mt_6().child(
                Button::new("go-home", "Go home")
                    .variant(ButtonVariant::Accent)
                    .selector("go-home")
                    .on_click(on_home),
            ),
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
                cx.listener(|_, _, _, cx| cx.emit(ViewSelected(AppView::Home))),
            ))
    }
}
