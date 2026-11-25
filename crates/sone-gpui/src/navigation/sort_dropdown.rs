use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::{LibraryFilter, LibrarySort};
use crate::appearance::{DerivedTheme, TypeRole};
use crate::collection::Library;

pub struct SortChanged(pub LibrarySort);

pub struct SortDropdown {
    filter: LibraryFilter,
    sort: LibrarySort,
    is_compact: bool,
    is_open: bool,
    _restore_task: Option<Task<()>>,
}

impl EventEmitter<SortChanged> for SortDropdown {}

impl SortDropdown {
    pub fn new(filter: LibraryFilter, is_compact: bool, cx: &mut Context<Self>) -> Self {
        let mut dropdown = Self {
            filter,
            sort: LibrarySort::default_for(filter),
            is_compact,
            is_open: false,
            _restore_task: None,
        };
        dropdown.restore(cx);
        dropdown
    }

    pub fn sort(&self) -> LibrarySort {
        self.sort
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

    fn render_menu(&self, theme: &DerivedTheme, cx: &mut Context<Self>) -> Div {
        let hover_bg = theme.border_subtle;
        div()
            .absolute()
            .right_0()
            .top_full()
            .mt_1()
            .py_1()
            .min_w(px(140.))
            .bg(theme.bg_surface)
            .border_1()
            .border_color(theme.border_subtle)
            .rounded_md()
            .shadow_lg()
            .children(LibrarySort::options(self.filter).iter().map(|option| {
                let is_active = self.sort.order == option.order;
                let order = option.order;
                div()
                    .id(option.order)
                    .debug_selector(move || format!("sort-option-{order}"))
                    .w_full()
                    .flex()
                    .items_center()
                    .px_3()
                    .py(px(6.))
                    .cursor_pointer()
                    .text_size(px(12.))
                    .line_height(px(16.))
                    .font_weight(TypeRole::LabelMedium.weight())
                    .text_color(if is_active {
                        theme.accent
                    } else {
                        theme.text_secondary
                    })
                    .hover(move |style| style.bg(hover_bg))
                    .child(option.label)
                    .when(is_active, |this| {
                        this.child(div().ml_1().text_size(px(10.)).child(self.arrow()))
                    })
                    .on_click(cx.listener(move |this, _, _, cx| this.select(order, cx)))
            }))
    }
}

impl Render for SortDropdown {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        let hover_text = theme.text_primary;
        let hover_bg = theme.border_subtle;
        let tooltip = SharedString::from(format!("Sort by: {}", self.sort.label(self.filter)));
        let is_compact = self.is_compact;
        div()
            .relative()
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
                    .hover(move |style| {
                        let style = style.text_color(hover_text);
                        if is_compact {
                            style
                        } else {
                            style.bg(hover_bg)
                        }
                    })
                    .map(|this| {
                        if is_compact {
                            this.p_1()
                        } else {
                            this.px(px(10.))
                                .py_1()
                                .rounded_md()
                                .text_size(px(12.))
                                .line_height(px(16.))
                        }
                    })
                    .tooltip(move |window, cx| Tooltip::new(tooltip.clone()).build(window, cx))
                    .child(
                        svg()
                            .path("icons/arrow-up-down.svg")
                            .size(px(if is_compact { 14. } else { 13. }))
                            .text_color(theme.text_muted)
                            .group_hover("library-sort", move |style| style.text_color(hover_text)),
                    )
                    .when(!is_compact, |this| {
                        this.child(self.sort.label(self.filter))
                            .child(div().text_size(px(10.)).child(self.arrow()))
                    })
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.is_open = !this.is_open;
                        cx.notify();
                    })),
            )
            .when(self.is_open, |this| {
                this.child(
                    deferred(self.render_menu(&theme, cx).on_mouse_down_out(cx.listener(
                        |this, _, _, cx| {
                            this.is_open = false;
                            cx.notify();
                        },
                    )))
                    .with_priority(1),
                )
            })
    }
}
