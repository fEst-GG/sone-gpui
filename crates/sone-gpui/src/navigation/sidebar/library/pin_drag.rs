use gpui_kit::*;

use super::entry::LibraryEntry;
use super::LibraryPanel;
use crate::appearance::{DerivedTheme, TypeRole};
use crate::collection::Library;

#[derive(Clone)]
pub(super) struct PinDrag {
    key: String,
    title: SharedString,
    theme: DerivedTheme,
}

impl Render for PinDrag {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .px_3()
            .py_1()
            .rounded_md()
            .bg(self.theme.bg_surface)
            .border_1()
            .border_color(self.theme.border_popover)
            .text_size(px(13.))
            .font_weight(TypeRole::TitleSmall.weight())
            .text_color(self.theme.text_primary)
            .child(self.title.clone())
    }
}

impl LibraryPanel {
    pub(super) fn make_pinned_draggable<E: StatefulInteractiveElement>(
        &self,
        row: E,
        entry: &LibraryEntry,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> E {
        if !entry.is_pinned {
            return row;
        }
        let drag = PinDrag {
            key: entry.key.clone(),
            title: entry.title.clone().into(),
            theme: *theme,
        };
        let target_key = entry.key.clone();
        let highlight = theme.accent.alpha(0.18);
        row.on_drag(drag, |drag, _, _, cx| cx.new(|_| drag.clone()))
            .drag_over::<PinDrag>(move |style, _, _, _| style.bg(highlight))
            .on_drop(cx.listener(move |_, drag: &PinDrag, _, cx| {
                Library::global(cx).update(cx, |library, cx| {
                    library.move_pin(&drag.key, &target_key, cx)
                });
            }))
    }
}
