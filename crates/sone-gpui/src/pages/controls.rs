use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use crate::appearance::{DerivedTheme, TypeRole};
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

pub struct ActionButton {
    pub icon: &'static str,
    pub label: &'static str,
    pub is_active: bool,
}

pub fn render_action_buttons<V: 'static>(
    actions: Vec<ActionButton>,
    theme: &DerivedTheme,
    cx: &mut Context<V>,
    on_share: impl Fn(&mut V, &mut Context<V>) + Clone + 'static,
) -> Div {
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
            let is_share = action.label == "Share";
            let on_share = on_share.clone();
            div()
                .id(action.label)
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
                        .child(action.label),
                )
                .when(is_share, |this| {
                    this.on_click(cx.listener(move |this, _, _, cx| on_share(this, cx)))
                })
        }))
}

pub fn copy_share_link(url: String, cx: &mut App) {
    cx.write_to_clipboard(ClipboardItem::new_string(url));
}
