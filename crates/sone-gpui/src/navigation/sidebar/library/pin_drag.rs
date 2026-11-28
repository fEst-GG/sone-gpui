use gpui_kit::*;

use super::entry::LibraryEntry;
use super::LibraryPanel;
use crate::appearance::DerivedTheme;
use crate::collection::Library;
use crate::playlist_drop::DragPill;

#[derive(Clone)]
pub(super) struct PinDrag {
    key: String,
    title: SharedString,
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
        };
        let target_key = entry.key.clone();
        let highlight = theme.accent.alpha(0.18);
        row.on_drag(drag, |drag, _, _, cx| {
            let theme = *DerivedTheme::global(cx);
            cx.new(|_| DragPill::new(drag.title.clone(), theme))
        })
        .drag_over::<PinDrag>(move |style, _, _, _| style.bg(highlight))
        .on_drop(cx.listener(move |_, drag: &PinDrag, _, cx| {
            Library::global(cx).update(cx, |library, cx| {
                library.move_pin(&drag.key, &target_key, cx)
            });
        }))
    }
}
