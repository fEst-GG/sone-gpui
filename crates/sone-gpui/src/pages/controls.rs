use std::rc::Rc;

use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use crate::appearance::{DerivedTheme, TypeRole};
use crate::collection::HeartTarget;
use crate::menu::{open_on_click, MenuTarget};
use crate::playback::Player;

pub fn shuffle_tracks<T>(mut items: Vec<T>) -> Vec<T> {
    let mut state = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos() as u64)
        .unwrap_or(1)
        | 1;
    for index in (1..items.len()).rev() {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        items.swap(index, (state % (index as u64 + 1)) as usize);
    }
    items
}

pub fn render_source_buttons<V: 'static>(
    prefix: &'static str,
    source_id: &str,
    player: &Entity<Player>,
    theme: &DerivedTheme,
    cx: &mut Context<V>,
    on_play: impl Fn(&mut V, &mut Context<V>) + 'static,
    on_shuffle: impl Fn(&mut V, &mut Context<V>) + 'static,
) -> Div {
    let player_state = player.read(cx);
    let is_this_source = player_state
        .source()
        .is_some_and(|source| source.id == source_id);
    let (icon, label) = match (is_this_source, player_state.is_playing()) {
        (true, true) => ("icons/pause-filled.svg", "Pause"),
        (true, false) => ("icons/play-filled.svg", "Resume"),
        (false, _) => ("icons/play-filled.svg", "Play"),
    };
    let player = player.clone();
    let button_hover = theme.bg_button.alpha(0.6);
    let accent_hover = theme.accent_hover;
    div()
        .flex()
        .items_center()
        .gap_3()
        .child(
            div()
                .id(SharedString::from(format!("{prefix}-play")))
                .flex()
                .items_center()
                .gap_2()
                .px_6()
                .py(px(10.))
                .rounded_full()
                .bg(theme.accent)
                .shadow_lg()
                .cursor_pointer()
                .text_size(px(14.))
                .font_weight(TypeRole::LabelLarge.emphasized_weight())
                .text_color(theme.on_accent)
                .hover(move |style| style.bg(accent_hover))
                .child(svg().path(icon).size(px(18.)).text_color(theme.on_accent))
                .child(label)
                .on_click(cx.listener(move |this, _, _, cx| {
                    if is_this_source {
                        player.update(cx, |player, cx| player.toggle_play(cx));
                    } else {
                        on_play(this, cx);
                    }
                })),
        )
        .child(
            div()
                .id(SharedString::from(format!("{prefix}-shuffle")))
                .flex()
                .items_center()
                .gap_2()
                .px_6()
                .py(px(10.))
                .rounded_full()
                .bg(theme.bg_button.alpha(0.4))
                .hover(move |style| style.bg(button_hover))
                .cursor_pointer()
                .text_size(px(14.))
                .font_weight(TypeRole::LabelLarge.emphasized_weight())
                .text_color(theme.text_primary)
                .child(
                    svg()
                        .path("icons/shuffle.svg")
                        .size(px(18.))
                        .text_color(theme.text_primary),
                )
                .child("Shuffle")
                .on_click(cx.listener(move |this, _, _, cx| on_shuffle(this, cx))),
        )
}

type ClickHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

pub struct ActionButton {
    icon: &'static str,
    label: &'static str,
    tooltip: Option<&'static str>,
    is_active: bool,
    on_click: Option<ClickHandler>,
}

impl ActionButton {
    pub fn new(icon: &'static str, label: &'static str) -> Self {
        Self {
            icon,
            label,
            tooltip: None,
            is_active: false,
            on_click: None,
        }
    }

    pub fn active(mut self, is_active: bool) -> Self {
        self.is_active = is_active;
        self
    }

    pub fn on_click(mut self, handler: impl Fn(&mut App) + 'static) -> Self {
        self.on_click = Some(Rc::new(move |_, _, cx| handler(cx)));
        self
    }

    pub fn more(target: MenuTarget) -> Self {
        Self {
            tooltip: Some("More options"),
            on_click: Some(Rc::new(open_on_click(target))),
            ..Self::new("icons/ellipsis.svg", "More")
        }
    }

    pub fn add_to_library(target: HeartTarget, cx: &App) -> Self {
        let is_added = target.is_favorite(cx);
        let (icon, label) = if is_added {
            ("icons/heart-filled.svg", "Added")
        } else {
            ("icons/heart.svg", "Add")
        };
        Self::new(icon, label)
            .active(is_added)
            .on_click(move |cx| target.toggle(cx))
    }

    pub fn share(url: String) -> Self {
        Self::new("icons/share.svg", "Share").on_click(move |cx| copy_share_link(url.clone(), cx))
    }
}

pub fn render_action_buttons(actions: Vec<ActionButton>, theme: &DerivedTheme) -> Div {
    let hover_text = theme.text_primary;
    div()
        .flex()
        .items_end()
        .gap_6()
        .children(actions.into_iter().map(|action| {
            let color = if action.is_active {
                theme.accent
            } else {
                theme.text_muted
            };
            let label = action.label;
            div()
                .id(label)
                .debug_selector(|| label.to_string())
                .flex()
                .flex_col()
                .items_center()
                .gap(px(6.))
                .cursor_pointer()
                .text_color(color)
                .when(!action.is_active, |this| {
                    this.hover(move |style| style.text_color(hover_text))
                })
                .child(svg().path(action.icon).size(px(22.)).text_color(color))
                .child(
                    div()
                        .text_size(px(11.))
                        .font_weight(TypeRole::LabelSmall.weight())
                        .child(label),
                )
                .when_some(action.tooltip, |this, tooltip| {
                    this.tooltip(move |window, cx| Tooltip::new(tooltip).build(window, cx))
                })
                .when_some(action.on_click, |this, handler| {
                    this.on_click(move |event, window, cx| handler(event, window, cx))
                })
        }))
}

pub fn copy_share_link(url: String, cx: &mut App) {
    cx.write_to_clipboard(ClipboardItem::new_string(url));
}
