use std::time::Duration;

use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use crate::appearance::{DerivedTheme, TypeRole};
use crate::button::Button;
use crate::empty_state::{EmptySize, EmptyState};
use crate::lyrics::Lyrics;
use crate::motion::SKELETON_MAX_FPS;
use crate::now_playing::scroll_area::render_empty_state;

const SKELETON_WIDTHS: [f32; 12] = [72., 55., 85., 40., 68., 90., 50., 75., 60., 45., 80., 35.];
const SKELETON_DELAY_STEP: f32 = 0.04;

pub fn render_skeleton(theme: &DerivedTheme) -> Div {
    let bars = SKELETON_WIDTHS.iter().enumerate().map(|(index, width)| {
        div()
            .h(px(22.))
            .w(relative(width / 100.))
            .rounded(px(4.))
            .bg(theme.hl_med)
            .with_animation(
                ("lyrics-skeleton", index),
                Animation::new(Duration::from_secs(2))
                    .repeat()
                    .with_max_fps(SKELETON_MAX_FPS),
                move |this, delta| {
                    let phase = ((delta - index as f32 * SKELETON_DELAY_STEP)
                        * std::f32::consts::TAU)
                        .cos()
                        * 0.5
                        + 0.5;
                    this.opacity(0.5 + 0.5 * phase)
                },
            )
    });
    div()
        .debug_selector(|| "lyrics-skeleton".to_string())
        .flex()
        .flex_col()
        .gap_3()
        .py_10()
        .children(bars)
}

pub fn render_empty() -> EmptyState {
    render_empty_state("icons/mic-vocal.svg", "No lyrics available for this track")
}

pub fn render_failed(
    on_retry: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> EmptyState {
    EmptyState::new("Couldn't load lyrics")
        .size(EmptySize::Compact)
        .icon("icons/mic-vocal.svg")
        .selector("lyrics-failed")
        .action(
            div().mx_auto().mt_3().child(
                Button::new("lyrics-retry", "Retry")
                    .selector("lyrics-retry")
                    .on_click(on_retry),
            ),
        )
}

pub fn render_provider(lyrics: &Lyrics, theme: &DerivedTheme) -> Option<Div> {
    let provider = lyrics.provider.as_ref()?;
    Some(
        div()
            .debug_selector(|| "lyrics-provider".to_string())
            .text_size(px(11.))
            .line_height(px(super::layout::PROVIDER_TEXT_HEIGHT))
            .font_weight(TypeRole::LabelSmall.weight())
            .text_color(theme.text_disabled)
            .child(format!("Lyrics provided by {provider}")),
    )
}

pub fn render_plain(lyrics: &Lyrics, theme: &DerivedTheme) -> Div {
    let text = lyrics.text.clone().unwrap_or_default();
    div()
        .debug_selector(|| "lyrics-plain".to_string())
        .py_8()
        .px_2()
        .when(lyrics.is_right_to_left, |this| this.text_right())
        .child(
            div()
                .text_size(px(18.))
                .line_height(px(29.25))
                .font_weight(TypeRole::BodyMedium.weight())
                .text_color(theme.text_faint)
                .child(text),
        )
        .children(render_provider(lyrics, theme).map(|provider| provider.mt_8()))
}

pub fn render_sync_button(theme: &DerivedTheme) -> Stateful<Div> {
    let hover = theme.accent_hover;
    div()
        .id("lyrics-sync")
        .debug_selector(|| "lyrics-sync".to_string())
        .absolute()
        .bottom_4()
        .right_8()
        .flex()
        .items_center()
        .gap_2()
        .px_4()
        .py(px(10.))
        .rounded_full()
        .bg(theme.accent)
        .text_color(theme.on_accent)
        .text_size(px(12.))
        .font_weight(TypeRole::LabelMedium.emphasized_weight())
        .shadow_lg()
        .cursor_pointer()
        .hover(move |style| style.bg(hover))
        .child(
            svg()
                .path("icons/mic-vocal.svg")
                .size(px(14.))
                .text_color(theme.on_accent),
        )
        .child("Sync lyrics")
}
