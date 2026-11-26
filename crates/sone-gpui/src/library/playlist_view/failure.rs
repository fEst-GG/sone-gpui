use gpui_kit::*;

use super::PlaylistView;
use crate::appearance::DerivedTheme;
use crate::navigation::{AppView, ViewSelected};
use crate::pages::detail::render_load_failure;
use crate::pages::loading::PageError;
use crate::pages::not_found::render_not_found_content;
use crate::pages::page::render_page_root;

impl PlaylistView {
    fn retry(&mut self, cx: &mut Context<Self>) {
        self.error = None;
        self.is_loading = true;
        self.load_tracks(cx);
        cx.notify();
    }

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
            "Couldn't load playlist",
            &error.message,
            theme,
            cx,
            |this, cx| this.retry(cx),
        )
        .into_any_element()
    }
}
