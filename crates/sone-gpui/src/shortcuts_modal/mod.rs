mod rows;
#[cfg(test)]
mod tests;

use std::time::Duration;

use gpui_kit::*;

use crate::appearance::{ease_out, DerivedTheme, TypeRole};
use crate::shortcuts::{parse_keystroke, ActionId, BindingError, KeyCombo, Shortcuts};

const CARD_WIDTH: f32 = 460.;
const CARD_DURATION: Duration = Duration::from_millis(200);
const CARD_OFFSET: f32 = 24.;

struct GlobalShortcutsModal(Entity<ShortcutsModal>);

impl Global for GlobalShortcutsModal {}

pub struct ShortcutsModal {
    is_open: bool,
    opened_count: usize,
    edited_action: Option<ActionId>,
    has_reserved_hint: bool,
    needs_focus: bool,
    focus_handle: FocusHandle,
    list_scroll: ScrollHandle,
    shortcuts: Entity<Shortcuts>,
    _subscription: Subscription,
}

impl ShortcutsModal {
    pub fn init(cx: &mut App) {
        let shortcuts = Shortcuts::global(cx);
        let modal = cx.new(|cx| {
            let subscription = cx.observe(&shortcuts, |_, _, cx| cx.notify());
            Self {
                is_open: false,
                opened_count: 0,
                edited_action: None,
                has_reserved_hint: false,
                needs_focus: false,
                focus_handle: cx.focus_handle(),
                list_scroll: ScrollHandle::new(),
                shortcuts,
                _subscription: subscription,
            }
        });
        cx.set_global(GlobalShortcutsModal(modal));
    }

    pub fn global(cx: &App) -> Entity<Self> {
        cx.global::<GlobalShortcutsModal>().0.clone()
    }

    pub fn is_open(&self) -> bool {
        self.is_open
    }

    pub fn open(&mut self, cx: &mut Context<Self>) {
        if self.is_open {
            return;
        }
        self.is_open = true;
        self.opened_count += 1;
        self.needs_focus = true;
        cx.notify();
    }

    pub fn toggle(&mut self, cx: &mut Context<Self>) {
        match self.is_open {
            true => self.close(cx),
            false => self.open(cx),
        }
    }

    pub fn close(&mut self, cx: &mut Context<Self>) {
        self.is_open = false;
        self.stop_editing();
        cx.notify();
    }

    pub fn dismiss(&mut self, cx: &mut Context<Self>) {
        match self.edited_action {
            Some(_) => self.stop_editing(),
            None => self.is_open = false,
        }
        cx.notify();
    }

    pub(crate) fn start_editing(&mut self, action: ActionId, cx: &mut Context<Self>) {
        self.edited_action = Some(action);
        self.has_reserved_hint = false;
        cx.notify();
    }

    fn stop_editing(&mut self) {
        self.edited_action = None;
        self.has_reserved_hint = false;
    }

    fn reset_all(&mut self, cx: &mut Context<Self>) {
        self.shortcuts
            .update(cx, |shortcuts, cx| shortcuts.reset_all(cx));
        self.stop_editing();
        cx.notify();
    }

    fn handle_key(&mut self, event: &KeyDownEvent, cx: &mut Context<Self>) {
        let is_escape = event.keystroke.key == "escape";
        if self.edited_action.is_none() {
            if is_escape {
                cx.stop_propagation();
                self.dismiss(cx);
            }
            return;
        }
        cx.stop_propagation();
        if is_escape {
            self.dismiss(cx);
            return;
        }
        if let Some(combo) = parse_keystroke(&event.keystroke) {
            self.bind(combo, cx);
        }
    }

    fn bind(&mut self, combo: KeyCombo, cx: &mut Context<Self>) {
        let Some(action) = self.edited_action else {
            return;
        };
        let outcome = self.shortcuts.update(cx, |shortcuts, cx| {
            match shortcuts.set_binding(action, Some(combo.clone()), cx) {
                Err(BindingError::Taken(owner)) => {
                    shortcuts.set_binding(owner, None, cx)?;
                    shortcuts.set_binding(action, Some(combo), cx)
                }
                outcome => outcome,
            }
        });
        match outcome {
            Err(BindingError::Reserved) => self.has_reserved_hint = true,
            Ok(()) | Err(BindingError::Fixed | BindingError::Taken(_)) => self.stop_editing(),
        }
        cx.notify();
    }
}

impl Render for ShortcutsModal {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if !self.is_open {
            return div().into_any_element();
        }
        if self.needs_focus {
            self.needs_focus = false;
            window.focus(&self.focus_handle, cx);
        }
        let theme = *DerivedTheme::global(cx);
        let card = div()
            .id("shortcuts-card")
            .debug_selector(|| "shortcuts-card".into())
            .track_focus(&self.focus_handle)
            .w(px(CARD_WIDTH))
            .max_h(relative(0.8))
            .flex()
            .flex_col()
            .overflow_hidden()
            .rounded_xl()
            .bg(theme.bg_elevated)
            .shadow_2xl()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_key_down(
                cx.listener(|this, event: &KeyDownEvent, _, cx| this.handle_key(event, cx)),
            )
            .child(self.render_header(&theme, cx))
            .child(self.render_list(&theme, cx))
            .child(self.render_footer(&theme, cx))
            .with_animation(
                ("shortcuts-card-in", self.opened_count),
                Animation::new(CARD_DURATION).with_easing(ease_out),
                |this, progress| {
                    this.opacity(progress)
                        .relative()
                        .top(px(CARD_OFFSET * (1. - progress)))
                },
            );
        div()
            .id("shortcuts-modal")
            .debug_selector(|| "shortcuts-modal".into())
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(black().opacity(0.6))
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| this.close(cx)),
            )
            .child(card)
            .into_any_element()
    }
}

impl ShortcutsModal {
    fn render_header(&self, theme: &DerivedTheme, cx: &mut Context<Self>) -> Div {
        let (muted, primary, hover_bg) = (theme.text_muted, theme.text_primary, theme.bg_inset);
        div()
            .flex()
            .items_center()
            .justify_between()
            .px_5()
            .pt_5()
            .pb_3()
            .child(
                div()
                    .text_size(px(16.))
                    .font_weight(TypeRole::TitleMedium.emphasized_weight())
                    .text_color(theme.text_primary)
                    .child("Keyboard Shortcuts"),
            )
            .child(
                div()
                    .id("shortcuts-close")
                    .debug_selector(|| "shortcuts-close".into())
                    .size_8()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .text_color(muted)
                    .cursor_pointer()
                    .hover(move |style| style.bg(hover_bg).text_color(primary))
                    .on_click(cx.listener(|this, _, _, cx| this.close(cx)))
                    .child(svg().path("icons/x.svg").size(px(18.)).text_color(muted)),
            )
    }

    fn render_footer(&self, theme: &DerivedTheme, cx: &mut Context<Self>) -> Div {
        let (hover_bg, surface) = (theme.border_subtle, theme.bg_surface);
        div()
            .flex()
            .items_center()
            .justify_between()
            .px_5()
            .py_3()
            .border_t_1()
            .border_color(theme.border_subtle)
            .child(
                div()
                    .text_size(px(11.))
                    .text_color(theme.text_muted)
                    .child("Double-click to edit · Esc to cancel"),
            )
            .child(
                div()
                    .id("shortcuts-restore")
                    .debug_selector(|| "shortcuts-restore".into())
                    .px_3()
                    .py(px(6.))
                    .rounded_md()
                    .bg(surface)
                    .text_size(px(12.))
                    .text_color(theme.text_secondary)
                    .cursor_pointer()
                    .hover(move |style| style.bg(hover_bg))
                    .on_click(cx.listener(|this, _, _, cx| this.reset_all(cx)))
                    .child("Restore defaults"),
            )
    }
}
