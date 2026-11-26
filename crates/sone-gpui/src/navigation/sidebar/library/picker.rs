use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use serde_json::Value;

use super::arrangement::{ListOrder, ListSort, SORT_PREFERENCE, VIEW_PREFERENCE};
use super::view_mode::ListView;
use super::LibraryPanel;
use crate::appearance::{new_tooltip, render_popover, DerivedTheme, TypeRole};
use crate::collection::Library;
use crate::popup_menu::{render_menu_heading, render_menu_panel, MenuRow, RowSize};

impl LibraryPanel {
    pub(super) fn restore_arrangement(&mut self, cx: &mut Context<Self>) {
        let collection = Library::global(cx).read(cx).collection().clone();
        let read_task = cx.background_executor().spawn(async move {
            let store = collection.store();
            (
                store.preference(SORT_PREFERENCE),
                store.preference(VIEW_PREFERENCE),
            )
        });
        self._restore_task = Some(cx.spawn(async move |this, cx| {
            let (sort, view) = read_task.await;
            this.update(cx, |this, cx| {
                if this.is_arrangement_chosen {
                    return;
                }
                match sort {
                    Ok(value) => {
                        let stored_sort = value.as_ref().and_then(ListSort::from_value);
                        this.sort = stored_sort.unwrap_or_default();
                    }
                    Err(e) => log::warn!("[library] {e}"),
                }
                match view {
                    Ok(value) => {
                        let stored_view = value.as_ref().and_then(ListView::from_value);
                        this.view = stored_view.unwrap_or_default();
                    }
                    Err(e) => log::warn!("[library] {e}"),
                }
                cx.notify();
            })
            .ok();
        }));
    }

    fn store_preference(&self, key: &'static str, value: Value, cx: &mut Context<Self>) {
        let collection = Library::global(cx).read(cx).collection().clone();
        cx.background_executor()
            .spawn(async move {
                if let Err(e) = collection.store().set_preference(key, &value) {
                    log::warn!("[library] {e}");
                }
            })
            .detach();
    }

    fn select_order(&mut self, order: ListOrder, cx: &mut Context<Self>) {
        self.is_arrangement_chosen = true;
        self.sort = self.sort.select(order);
        self.store_preference(SORT_PREFERENCE, self.sort.to_value(), cx);
        cx.notify();
    }

    fn select_view(&mut self, view: ListView, cx: &mut Context<Self>) {
        self.is_arrangement_chosen = true;
        self.view = view;
        self.is_picker_open = false;
        self.store_preference(VIEW_PREFERENCE, view.to_value(), cx);
        cx.notify();
    }

    fn render_menu(&self, theme: &DerivedTheme, cx: &mut Context<Self>) -> Div {
        let direction = match self.sort.is_ascending {
            true => "\u{2191}",
            false => "\u{2193}",
        };
        render_menu_panel(theme)
            .debug_selector(|| "library-picker-menu".into())
            .py_1()
            .min_w(px(180.))
            .on_mouse_down_out(cx.listener(|this, event: &MouseDownEvent, _, cx| {
                if this.picker_bounds.contains(&event.position) {
                    return;
                }
                this.is_picker_open = false;
                cx.notify();
            }))
            .child(render_menu_heading("Sort by", theme))
            .children(ListOrder::ALL.into_iter().map(|order| {
                let id = format!("sort-option-{order:?}");
                let is_active = self.sort.order == order;
                MenuRow::new(SharedString::from(id.clone()), order.label())
                    .selector(id)
                    .size(RowSize::Compact)
                    .with_selected(is_active)
                    .when(is_active, |this| this.accessory(direction))
                    .on_click(cx.listener(move |this, _, _, cx| this.select_order(order, cx)))
            }))
            .child(render_menu_heading("View as", theme))
            .children(ListView::ALL.into_iter().map(|view| {
                let id = format!("view-option-{view:?}");
                MenuRow::new(SharedString::from(id.clone()), view.label())
                    .selector(id)
                    .size(RowSize::Compact)
                    .with_selected(self.view == view)
                    .when(self.view == view, |this| this.accessory("\u{2713}"))
                    .on_click(cx.listener(move |this, _, _, cx| this.select_view(view, cx)))
            }))
    }

    pub(super) fn render_picker(&self, theme: &DerivedTheme, cx: &mut Context<Self>) -> Div {
        let hover_text = theme.text_primary;
        let hover_bg = theme.border_subtle;
        let tooltip = SharedString::from(format!("Sort by {}", self.sort.order.label()));
        div()
            .relative()
            .flex_shrink_0()
            .child(self.picker_bounds.probe())
            .child(
                div()
                    .id("library-sort")
                    .debug_selector(|| "library-sort".into())
                    .h(px(32.))
                    .px(px(10.))
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .rounded_md()
                    .cursor_pointer()
                    .text_size(px(12.))
                    .line_height(px(16.))
                    .font_weight(TypeRole::LabelMedium.weight())
                    .text_color(theme.text_muted)
                    .hover(move |style| style.text_color(hover_text).bg(hover_bg))
                    .when(!self.is_picker_open, |this| {
                        this.tooltip(move |window, cx| {
                            new_tooltip(tooltip.clone()).build(window, cx)
                        })
                    })
                    .child(self.sort.order.label())
                    .child(
                        svg()
                            .path(self.view.icon())
                            .size(px(14.))
                            .text_color(theme.text_muted),
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.is_picker_open = !this.is_picker_open;
                        cx.notify();
                    })),
            )
            .when(self.is_picker_open, |this| {
                this.child(render_popover(Anchor::TopLeft, self.render_menu(theme, cx)))
            })
    }
}
