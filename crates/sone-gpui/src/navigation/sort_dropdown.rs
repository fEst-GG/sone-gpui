use crate::appearance::{new_tooltip, render_popover};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::{LibraryFilter, LibrarySort};
use crate::appearance::DerivedTheme;
use crate::collection::Library;
use crate::pages::measure::MeasuredBounds;
use crate::popup_menu::{render_menu_panel, MenuRow, RowSize};

pub struct SortChanged(pub LibrarySort);

pub struct SortDropdown {
    filter: LibraryFilter,
    sort: LibrarySort,
    is_open: bool,
    bounds: MeasuredBounds,
    _restore_task: Option<Task<()>>,
}

impl EventEmitter<SortChanged> for SortDropdown {}

impl SortDropdown {
    pub fn new(filter: LibraryFilter, cx: &mut Context<Self>) -> Self {
        let mut dropdown = Self {
            filter,
            sort: LibrarySort::default_for(filter),
            is_open: false,
            bounds: MeasuredBounds::default(),
            _restore_task: None,
        };
        dropdown.restore(cx);
        dropdown
    }

    fn restore(&mut self, cx: &mut Context<Self>) {
        let collection = Library::global(cx).read(cx).collection().clone();
        let key = LibrarySort::preference_key(self.filter);
        let read_task = cx
            .background_executor()
            .spawn(async move { collection.store().preference(&key) });
        let filter = self.filter;
        self._restore_task = Some(cx.spawn(async move |this, cx| {
            let result = read_task.await;
            this.update(cx, |this, cx| {
                match result {
                    Ok(value) => {
                        if let Some(sort) = value
                            .as_ref()
                            .and_then(|value| LibrarySort::from_value(filter, value))
                        {
                            this.sort = sort;
                        }
                    }
                    Err(e) => log::warn!("[sort] {e}"),
                }
                cx.emit(SortChanged(this.sort));
                cx.notify();
            })
            .ok();
        }));
    }

    fn select(&mut self, order: &'static str, cx: &mut Context<Self>) {
        self.sort = self.sort.select(order);
        self.is_open = false;
        let collection = Library::global(cx).read(cx).collection().clone();
        let (key, value) = (
            LibrarySort::preference_key(self.filter),
            self.sort.to_value(),
        );
        cx.background_executor()
            .spawn(async move {
                if let Err(e) = collection.store().set_preference(&key, &value) {
                    log::warn!("[sort] {e}");
                }
            })
            .detach();
        cx.emit(SortChanged(self.sort));
        cx.notify();
    }

    fn arrow(&self) -> &'static str {
        if self.sort.is_ascending {
            "\u{2191}"
        } else {
            "\u{2193}"
        }
    }

    fn render_menu(&self, cx: &mut Context<Self>) -> Div {
        let theme = *DerivedTheme::global(cx);
        render_menu_panel(&theme).py_1().min_w(px(140.)).children(
            LibrarySort::options(self.filter).iter().map(|option| {
                let is_active = self.sort.order == option.order;
                let order = option.order;
                MenuRow::new(option.order, option.label)
                    .selector(format!("sort-option-{order}"))
                    .size(RowSize::Compact)
                    .with_selected(is_active)
                    .when(is_active, |this| this.accessory(self.arrow()))
                    .on_click(cx.listener(move |this, _, _, cx| this.select(order, cx)))
            }),
        )
    }
}

impl Render for SortDropdown {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        let hover_text = theme.text_primary;
        let hover_bg = theme.border_subtle;
        let tooltip = SharedString::from(format!("Sort by: {}", self.sort.label(self.filter)));
        div()
            .relative()
            .child(self.bounds.probe())
            .child(
                div()
                    .id("library-sort")
                    .group("library-sort")
                    .debug_selector(|| "library-sort".into())
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .cursor_pointer()
                    .text_color(theme.text_muted)
                    .hover(move |style| style.text_color(hover_text).bg(hover_bg))
                    .px(px(10.))
                    .py_1()
                    .rounded_md()
                    .text_size(px(12.))
                    .line_height(px(16.))
                    .when(!self.is_open, |this| {
                        this.tooltip(move |window, cx| {
                            new_tooltip(tooltip.clone()).build(window, cx)
                        })
                    })
                    .child(
                        svg()
                            .path("icons/arrow-up-down.svg")
                            .size(px(13.))
                            .text_color(theme.text_muted)
                            .group_hover("library-sort", move |style| style.text_color(hover_text)),
                    )
                    .child(self.sort.label(self.filter))
                    .child(div().text_size(px(10.)).child(self.arrow()))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.is_open = !this.is_open;
                        cx.notify();
                    })),
            )
            .when(self.is_open, |this| {
                let menu = self.render_menu(cx).on_mouse_down_out(cx.listener(
                    |this, event: &MouseDownEvent, _, cx| {
                        if this.bounds.contains(&event.position) {
                            return;
                        }
                        this.is_open = false;
                        cx.notify();
                    },
                ));
                this.child(render_popover(Anchor::TopRight, menu))
            })
    }
}
