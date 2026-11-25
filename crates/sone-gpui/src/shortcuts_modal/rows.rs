use std::time::Duration;

use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::ShortcutsModal;
use crate::appearance::{DerivedTheme, TypeRole};
use crate::shortcuts::{ActionId, KeyCombo, ESCAPE, REGISTRY};
use crate::signal_path::MONO;

const FIXED_OPACITY: f32 = 0.6;
const PULSE_PERIOD: Duration = Duration::from_secs(2);
const DANGER: u32 = 0xf87171;

enum KeyState {
    Idle,
    Capture,
    Conflict,
}

fn render_key(
    id: SharedString,
    text: &str,
    state: KeyState,
    theme: &DerivedTheme,
) -> impl IntoElement {
    let danger = rgb(DANGER);
    let (surface, text_color, border) = match state {
        KeyState::Idle => (theme.bg_surface, theme.text_muted, theme.border_subtle),
        KeyState::Capture => (
            theme.accent.alpha(0.1),
            theme.accent,
            theme.accent.alpha(0.6),
        ),
        KeyState::Conflict => (rgba(0xef44441a), danger, rgba(0xef444466)),
    };
    let is_capturing = matches!(state, KeyState::Capture);
    let key = div()
        .id(id)
        .px(px(10.))
        .py(px(4.))
        .rounded_md()
        .border_1()
        .border_color(border)
        .bg(surface)
        .font_family(MONO)
        .text_size(px(12.))
        .text_color(text_color)
        .child(text.to_string());
    match is_capturing {
        true => key
            .with_animation(
                "shortcut-pulse",
                Animation::new(PULSE_PERIOD)
                    .repeat()
                    .with_easing(pulsating_between(0.5, 1.)),
                |this, opacity| this.opacity(opacity),
            )
            .into_any_element(),
        false => key.into_any_element(),
    }
}

fn format_binding(combo: Option<&KeyCombo>) -> String {
    combo.map_or_else(|| "—".to_string(), KeyCombo::format_combo)
}

impl ShortcutsModal {
    pub(super) fn render_list(
        &self,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let bindings = self.shortcuts.read(cx).bindings().clone();
        div()
            .id("shortcuts-list")
            .track_scroll(&self.list_scroll)
            .px_5()
            .pb_3()
            .flex()
            .flex_col()
            .gap(px(2.))
            .min_h_0()
            .overflow_y_scroll()
            .children(REGISTRY.iter().filter_map(|meta| {
                let label = meta.id.label()?;
                let combo = match meta.is_fixed {
                    true => Some(&meta.default),
                    false => bindings.get(meta.id),
                };
                Some(self.render_row(meta.id, label, combo, meta.is_fixed, theme, cx))
            }))
            .child(self.render_fixed_doc("Dismiss topmost overlay", &ESCAPE, theme))
    }

    fn render_row(
        &self,
        action: ActionId,
        label: &'static str,
        combo: Option<&KeyCombo>,
        is_fixed: bool,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let is_edited = self.edited_action == Some(action);
        let state = match (is_edited, self.has_reserved_hint) {
            (false, _) => KeyState::Idle,
            (true, false) => KeyState::Capture,
            (true, true) => KeyState::Conflict,
        };
        let text = match state {
            KeyState::Idle => format_binding(combo),
            KeyState::Capture => "Press a key…".to_string(),
            KeyState::Conflict => "Reserved — pick another".to_string(),
        };
        let hover_bg = theme.bg_inset;
        let key_id = SharedString::from(format!("shortcut-key-{action:?}"));
        div()
            .id(SharedString::from(format!("shortcut-row-{action:?}")))
            .debug_selector(move || format!("shortcut-row-{action:?}"))
            .flex()
            .items_center()
            .justify_between()
            .py_2()
            .px_2()
            .rounded_sm()
            .child(
                div()
                    .text_size(px(13.))
                    .font_weight(TypeRole::BodyMedium.weight())
                    .text_color(theme.text_secondary)
                    .child(label),
            )
            .child(render_key(key_id, &text, state, theme))
            .map(|row| match is_fixed {
                true => row.opacity(FIXED_OPACITY).tooltip(|window, cx| {
                    gpui_kit::component::tooltip::Tooltip::new("Not rebindable").build(window, cx)
                }),
                false => row
                    .cursor_pointer()
                    .hover(move |style| style.bg(hover_bg))
                    .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                        if event.click_count() == 2 {
                            this.start_editing(action, cx);
                        }
                    })),
            })
    }

    fn render_fixed_doc(
        &self,
        label: &'static str,
        combo: &KeyCombo,
        theme: &DerivedTheme,
    ) -> Stateful<Div> {
        div()
            .id("shortcut-doc-escape")
            .flex()
            .items_center()
            .justify_between()
            .py_2()
            .px_2()
            .opacity(FIXED_OPACITY)
            .child(
                div()
                    .text_size(px(13.))
                    .text_color(theme.text_secondary)
                    .child(label),
            )
            .child(render_key(
                "shortcut-key-escape".into(),
                &format_binding(Some(combo)),
                KeyState::Idle,
                theme,
            ))
    }
}
