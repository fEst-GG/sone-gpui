use std::time::Duration;

use gpui_kit::base::{Align, ElementExt, Positioner};
use gpui_kit::component::Placement;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::item::MENU_WIDTH;
use super::{MenuAnchor, MenuEntry, MenuHost, OpenMenu, OpenPicker};
use crate::animation::{Curve, Motion, TimingExt};
use crate::appearance::DerivedTheme;
use crate::popup_menu::{render_menu_divider, render_menu_panel, MenuRow};

const WINDOW_MARGIN: f32 = 8.;
const MENU_GAP: f32 = 4.;
const PICKER_GAP: f32 = 6.;
const OVERLAY_PRIORITY: usize = 10;
const FADE_DURATION: Duration = Duration::from_millis(120);
const FADE_OFFSET: f32 = 8.;

fn place(anchor: Bounds<Pixels>, placement: Placement, gap: f32, align: Align) -> Positioner {
    Positioner::side(anchor)
        .placement(placement)
        .align(align)
        .offset(px(gap))
        .margin(px(WINDOW_MARGIN))
}

impl MenuHost {
    fn render_menu(
        &self,
        layer: &OpenMenu,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let mut item_index = 0;
        let rows: Vec<AnyElement> = self
            .list_entries(cx)
            .into_iter()
            .map(|entry| {
                let MenuEntry::Item(item) = entry else {
                    return render_menu_divider(theme).into_any_element();
                };
                let index = item_index;
                item_index += 1;
                let is_panel_open =
                    self.picker.is_some() && layer.panel_action == Some(item.action);
                let is_highlighted = layer.highlighted_index == Some(index) || is_panel_open;
                let is_busy = layer.busy_action == Some(item.action);
                let anchors = layer.panel_anchors.clone();
                let action = item.action;
                let can_run = layer.busy_action.is_none();
                MenuRow::new(item.label, item.label)
                    .selector(format!("menu-{action:?}"))
                    .icon(item.icon)
                    .tone(item.tone)
                    .with_disabled(item.is_disabled)
                    .with_highlighted(is_highlighted)
                    .with_busy(is_busy)
                    .submenu(item.has_panel())
                    .when(item.has_panel(), |this| {
                        this.on_prepaint(move |bounds, _, _| {
                            anchors.borrow_mut().insert(action, bounds);
                        })
                    })
                    .when(can_run, |this| {
                        this.on_click(cx.listener(move |this, _, window, cx| {
                            cx.stop_propagation();
                            this.run_action(action, window, cx);
                        }))
                    })
                    .into_any_element()
            })
            .collect();
        let frame = render_menu_panel(theme)
            .w(px(MENU_WIDTH))
            .id("context-menu")
            .debug_selector(|| "context-menu".into())
            .py_1()
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(|this, event, window, cx| this.handle_key(event, window, cx)))
            .on_mouse_down_out(cx.listener(|this, event: &MouseDownEvent, window, cx| {
                this.dismiss_from(event.position, window, cx)
            }))
            .children(rows)
            .on_prepaint({
                let menu_bounds = layer.bounds.clone();
                move |bounds, _, _| menu_bounds.set(bounds)
            })
            .with_timing(
                "context-menu",
                Motion::read(cx).timing(FADE_DURATION, Curve::Popup),
                |this, delta| {
                    this.opacity(delta.min(1.))
                        .relative()
                        .top(px(FADE_OFFSET * (1. - delta)))
                },
            );
        let positioner = match &layer.anchor {
            MenuAnchor::Cursor(position) => place(
                Bounds::new(*position, Size::default()),
                Placement::Bottom,
                0.,
                Align::Start,
            ),
            MenuAnchor::Button(bounds) => place(*bounds, Placement::Bottom, MENU_GAP, Align::End),
        };
        positioner.child(frame)
    }

    fn render_picker(&self, layer: &OpenPicker, cx: &mut Context<Self>) -> impl IntoElement {
        let anchor = layer.anchor;
        let frame = div()
            .on_mouse_down_out(
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    if !anchor.contains(&event.position) {
                        this.dismiss_picker(event.position, window, cx);
                    }
                }),
            )
            .child(layer.picker.clone());
        let positioner = if layer.is_beside_anchor {
            place(anchor, Placement::Right, PICKER_GAP, Align::Start)
        } else {
            place(anchor, Placement::Bottom, PICKER_GAP, Align::End)
        };
        positioner.child(frame)
    }

    fn dismiss_from(
        &mut self,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let is_covered = self.picker.is_some() || self.dialog.is_some();
        let is_on_anchor = self.menu.as_ref().is_some_and(
            |layer| matches!(layer.anchor, MenuAnchor::Button(bounds) if bounds.contains(&position)),
        );
        if !is_covered && !is_on_anchor {
            self.close(window, cx);
        }
    }

    fn dismiss_picker(
        &mut self,
        position: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.dialog.is_some() {
            return;
        }
        let is_on_menu = self
            .menu
            .as_ref()
            .is_some_and(|layer| layer.bounds.get().contains(&position));
        if !is_on_menu {
            self.close(window, cx);
            return;
        }
        self.picker = None;
        window.focus(&self.focus_handle, cx);
        cx.notify();
    }

    fn handle_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let items = self.list_items(cx);
        let highlighted_index = self.menu.as_ref().and_then(|layer| layer.highlighted_index);
        match event.keystroke.key.as_str() {
            "escape" => self.close(window, cx),
            "down" => self.move_highlight(1, cx),
            "up" => self.move_highlight(items.len().saturating_sub(1), cx),
            "home" => {
                self.set_highlight(None, cx);
                self.move_highlight(1, cx);
            }
            "end" => {
                self.set_highlight(None, cx);
                self.move_highlight(items.len().saturating_sub(1), cx);
            }
            "enter" | "space" | "right" => {
                let item = highlighted_index.and_then(|index| items.get(index));
                let is_submenu_key = event.keystroke.key == "right";
                if let Some(item) = item.filter(|item| !is_submenu_key || item.has_panel()) {
                    if !item.is_disabled {
                        self.run_action(item.action, window, cx);
                    }
                }
            }
            "tab" => {}
            _ => return,
        }
        cx.stop_propagation();
    }

    fn move_highlight(&mut self, step: usize, cx: &mut Context<Self>) {
        let items = self.list_items(cx);
        let Some(layer) = self.menu.as_mut().filter(|_| !items.is_empty()) else {
            return;
        };
        let mut index = match layer.highlighted_index {
            Some(index) => (index + step) % items.len(),
            None if step == 1 => 0,
            None => items.len() - 1,
        };
        for _ in 0..items.len() {
            if !items[index].is_disabled {
                break;
            }
            index = (index + step) % items.len();
        }
        self.set_highlight(Some(index), cx);
    }

    fn set_highlight(&mut self, index: Option<usize>, cx: &mut Context<Self>) {
        if let Some(layer) = self.menu.as_mut() {
            layer.highlighted_index = index;
            cx.notify();
        }
    }
}

impl Render for MenuHost {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        let menu = self
            .menu
            .as_ref()
            .map(|layer| self.render_menu(layer, &theme, cx).into_any_element());
        let picker = self
            .picker
            .as_ref()
            .map(|layer| self.render_picker(layer, cx).into_any_element());
        let dialog = self.dialog.as_ref().map(|layer| layer.view.clone());
        div()
            .absolute()
            .inset_0()
            .children(menu.map(|menu| deferred(menu).with_priority(OVERLAY_PRIORITY)))
            .children(picker.map(|picker| deferred(picker).with_priority(OVERLAY_PRIORITY + 1)))
            .children(dialog.map(|dialog| {
                deferred(div().absolute().inset_0().child(dialog))
                    .with_priority(OVERLAY_PRIORITY + 2)
            }))
    }
}
