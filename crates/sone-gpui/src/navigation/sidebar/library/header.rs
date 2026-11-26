use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::{LibraryPanel, SizeRequest};
use crate::appearance::{DerivedTheme, TypeRole};
use crate::icon_button::{IconButton, IconTone};
use crate::navigation::sidebar::SidebarMode;
use crate::navigation::AppView;

fn render_icon_button(id: &'static str, icon: &'static str, tooltip: &'static str) -> IconButton {
    IconButton::new(id, icon)
        .tone(IconTone::Secondary)
        .icon_size(20.)
        .size(36.)
        .hover_fill()
        .tooltip(tooltip)
}

impl LibraryPanel {
    pub(super) fn render_header(&self, theme: &DerivedTheme, cx: &mut Context<Self>) -> Div {
        let hover_text = theme.text_primary;
        let mode = self.mode;
        let is_collapsed = self.is_collapsed();
        let (icon, tooltip) = match is_collapsed {
            true => ("icons/library.svg", "Open Your Library"),
            false => ("icons/panel-left-close.svg", "Collapse Your Library"),
        };
        let is_filtered = is_collapsed && (self.query.has_chips() || !self.query.text.is_empty());
        let collapse = render_icon_button("library-collapse", icon, tooltip)
            .when(is_filtered, |this| {
                this.child(
                    div()
                        .debug_selector(|| "library-filter-dot".into())
                        .absolute()
                        .top(px(4.))
                        .right(px(4.))
                        .size(px(10.))
                        .rounded_full()
                        .border_2()
                        .border_color(theme.bg_sidebar)
                        .bg(theme.accent),
                )
            })
            .on_click(cx.listener(|_, _, _, cx| cx.emit(SizeRequest::Collapse)));
        let folder = self.current_folder().cloned();
        let header = div()
            .pl(px(12.))
            .pr_2()
            .py(px(6.))
            .flex()
            .items_center()
            .gap(px(4.))
            .when(self.can_collapse, |this| this.child(collapse));
        if is_collapsed {
            return header;
        }
        let (enlarge_icon, enlarge_tooltip) = match mode {
            SidebarMode::Expanded => ("icons/chevrons-left.svg", "Reduce Your Library"),
            _ => ("icons/chevrons-right.svg", "Enlarge Your Library"),
        };
        let (screen_icon, screen_tooltip) = match mode {
            SidebarMode::Fullscreen => ("icons/minimize.svg", "Exit full screen"),
            _ => ("icons/maximize.svg", "Expand Your Library to full screen"),
        };
        let can_enlarge =
            self.can_resize && matches!(mode, SidebarMode::Default | SidebarMode::Expanded);
        let can_fullscreen =
            self.can_resize && matches!(mode, SidebarMode::Expanded | SidebarMode::Fullscreen);
        header
            .when_some(folder.clone(), |this, _| {
                this.child(
                    render_icon_button("library-back", "icons/arrow-left.svg", "Back")
                        .on_click(cx.listener(|this, _, _, cx| this.leave_folder(cx))),
                )
            })
            .child(
                div()
                    .id("library-title")
                    .debug_selector(|| "library-title".into())
                    .flex_1()
                    .min_w_0()
                    .px(px(6.))
                    .text_size(px(14.))
                    .line_height(px(20.))
                    .font_weight(TypeRole::TitleSmall.emphasized_weight())
                    .text_color(theme.text_secondary)
                    .truncate()
                    .child(match &folder {
                        Some(folder) => SharedString::from(folder.name.clone()),
                        None => "Your Library".into(),
                    })
                    .when_some(folder, |this, folder| {
                        this.cursor_pointer()
                            .hover(move |style| style.text_color(hover_text))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.select(AppView::PlaylistFolder(folder.clone()), cx)
                            }))
                    }),
            )
            .children(self.query.kind.map(|kind| {
                div()
                    .id("library-show-all")
                    .px(px(10.))
                    .text_size(px(12.))
                    .line_height(px(16.))
                    .font_weight(TypeRole::LabelMedium.weight())
                    .text_color(theme.text_muted)
                    .hover(move |style| style.text_color(hover_text))
                    .cursor_pointer()
                    .child("Show all")
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.select(AppView::LibraryViewAll(kind), cx)
                    }))
            }))
            .when(can_enlarge, |this| {
                this.child(
                    render_icon_button("library-enlarge", enlarge_icon, enlarge_tooltip)
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(SizeRequest::Enlarge))),
                )
            })
            .when(can_fullscreen, |this| {
                this.child(
                    render_icon_button("library-fullscreen", screen_icon, screen_tooltip)
                        .on_click(cx.listener(|_, _, _, cx| cx.emit(SizeRequest::Fullscreen))),
                )
            })
    }
}
