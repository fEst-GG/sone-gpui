use gpui_kit::*;

use super::TvRequest;
use crate::appearance::TypeRole;
use crate::navigation::AppView;

pub struct TvItemScreen {
    view: AppView,
}

impl EventEmitter<TvRequest> for TvItemScreen {}

impl TvItemScreen {
    pub fn new(view: AppView) -> Self {
        Self { view }
    }
}

impl Render for TvItemScreen {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .flex()
            .flex_col()
            .justify_center()
            .px(px(96.))
            .child(
                div()
                    .debug_selector(|| "tv-item-title".into())
                    .text_size(px(48.))
                    .font_weight(TypeRole::DisplaySmall.emphasized_weight())
                    .child(self.view.title()),
            )
    }
}
