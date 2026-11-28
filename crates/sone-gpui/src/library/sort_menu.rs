use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::filter_input::FILTER_HEIGHT;
use super::track_sort::{SortColumn, TrackSort};
use crate::appearance::{render_popover, DerivedTheme};
use crate::pages::measure::MeasuredBounds;
use crate::popup_menu::{render_menu_panel, MenuRow, RowSize};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortChoice {
    Order,
    Column(SortColumn),
}

#[derive(Default)]
pub struct SortMenu {
    is_open: bool,
    bounds: MeasuredBounds,
}

impl SortMenu {
    pub fn close(&mut self) {
        self.is_open = false;
    }
}

const CHOICES: [(SortChoice, &str); 6] = [
    (SortChoice::Order, "Playlist order"),
    (SortChoice::Column(SortColumn::Name), "Title"),
    (SortChoice::Column(SortColumn::Artist), "Artist"),
    (SortChoice::Column(SortColumn::Album), "Album"),
    (SortChoice::Column(SortColumn::Date), "Date added"),
    (SortChoice::Column(SortColumn::Length), "Duration"),
];

pub fn render_sort_menu<V: 'static>(
    menu: &SortMenu,
    sort: Option<TrackSort>,
    has_date: bool,
    access: fn(&mut V) -> &mut SortMenu,
    on_choose: fn(&mut V, SortChoice, &mut Context<V>),
    cx: &mut Context<V>,
) -> Div {
    let theme = *DerivedTheme::global(cx);
    let hover_text = theme.text_primary;
    let hover_bg = theme.border_subtle;
    let arrow = match sort {
        Some(sort) if sort.is_ascending => "\u{2191}",
        _ => "\u{2193}",
    };
    div()
        .relative()
        .flex_none()
        .child(menu.bounds.probe())
        .child(
            div()
                .id("track-sort-button")
                .debug_selector(|| "track-sort-button".into())
                .size(px(FILTER_HEIGHT))
                .flex()
                .items_center()
                .justify_center()
                .rounded_md()
                .cursor_pointer()
                .text_color(theme.text_muted)
                .hover(move |style| style.text_color(hover_text).bg(hover_bg))
                .child(
                    svg()
                        .path("icons/arrow-up-down.svg")
                        .size(px(16.))
                        .text_color(theme.text_muted),
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    let menu = access(this);
                    menu.is_open = !menu.is_open;
                    cx.notify();
                })),
        )
        .when(menu.is_open, |this| {
            let rows = CHOICES
                .iter()
                .filter(|(choice, _)| has_date || *choice != SortChoice::Column(SortColumn::Date))
                .map(|(choice, label)| {
                    let choice = *choice;
                    let is_active = match choice {
                        SortChoice::Order => sort.is_none(),
                        SortChoice::Column(column) => sort.is_some_and(|s| s.column == column),
                    };
                    let selector = match choice {
                        SortChoice::Order => "sort-option-Order".to_string(),
                        SortChoice::Column(column) => format!("sort-option-{column:?}"),
                    };
                    MenuRow::new(selector.clone(), *label)
                        .selector(selector)
                        .size(RowSize::Compact)
                        .with_selected(is_active)
                        .when(is_active && choice != SortChoice::Order, |row| {
                            row.accessory(arrow)
                        })
                        .on_click(cx.listener(move |this, _, _, cx| {
                            access(this).close();
                            on_choose(this, choice, cx);
                            cx.notify();
                        }))
                });
            let panel = render_menu_panel(&theme)
                .py_1()
                .min_w(px(160.))
                .children(rows)
                .on_mouse_down_out(cx.listener(move |this, event: &MouseDownEvent, _, cx| {
                    let menu = access(this);
                    if menu.bounds.contains(&event.position) {
                        return;
                    }
                    menu.close();
                    cx.notify();
                }));
            this.child(render_popover(Anchor::TopRight, panel))
        })
}
