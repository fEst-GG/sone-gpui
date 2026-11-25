use gpui_kit::*;

use super::PlaylistView;
use crate::appearance::DerivedTheme;
use crate::navigation::{AppView, ViewSelected};
use crate::pages::detail::render_load_failure;
use crate::pages::loading::PageError;
use crate::pages::not_found::render_not_found_content;
use crate::pages::page::render_page_root;

impl PlaylistView {
    pub(super) fn render_failure(
        &self,
        error: &PageError,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if error.is_not_found() {
            return render_page_root(theme)
                .h_full()
                .child(render_not_found_content(
                    theme,
                    cx.listener(|_, _, _, cx| cx.emit(ViewSelected(AppView::Home))),
                ))
                .into_any_element();
        }
        render_load_failure(
            "icons/music.svg",
            "Couldn't load playlist",
            &error.message,
            theme,
            cx,
        )
        .into_any_element()
    }
}
