use std::time::{Duration, Instant};

use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::layout::{mask_alpha, RowLayout};
use super::{Content, MaximizedLyrics, SCROLL_DURATION};
use crate::animation::{Curve, Motion, Transition};
use crate::appearance::{DerivedTheme, TypeRole};
use crate::button::Button;
use crate::empty_state::{EmptySize, EmptyState};
use crate::lyrics::{read_word_progress, split_rows, WordProgress};
use crate::motion::SKELETON_MAX_FPS;
use crate::now_playing::LineAnimation;

const SKELETON_WIDTHS: [f32; 7] = [72., 55., 85., 40., 68., 90., 50.];
const SKELETON_DELAY: f32 = 0.08;
const SKELETON_HEIGHT_EM: f32 = 0.75;
const SKELETON_GAP_RATIO: f32 = 0.25;
const PROVIDER_ALPHA: f32 = 0.2;
const UPCOMING_WORD_ALPHA: f32 = 0.55;
const PROVIDER_SIZE: f32 = 11.;
const PROVIDER_TOP_MARGIN: f32 = 16.;

impl Render for MaximizedLyrics {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        let tier = Self::tier_of(window).config();
        let viewport = window.viewport_size();
        let (width, height) = tier.lyrics_size(viewport.width.into(), viewport.height.into());
        let frame = div().relative().size_full().overflow_hidden();
        match &self.content {
            Content::Loading => frame
                .child(render_skeleton(
                    tier.line_size,
                    tier.line_height,
                    height,
                    &theme,
                ))
                .into_any_element(),
            Content::Missing => frame.child(render_missing()).into_any_element(),
            Content::Failed => frame
                .child(render_failed(cx.listener(|this, _, _, cx| this.retry(cx))))
                .into_any_element(),
            Content::Ready(_) => {
                let now = cx.background_executor().now();
                self.prepare_lines(width, tier.line_size, tier.line_height, now, cx);
                if self.is_animating(now) {
                    window.request_animation_frame();
                }
                frame
                    .child(self.render_lines(height, &theme, Motion::read(cx), now))
                    .into_any_element()
            }
        }
    }
}

impl MaximizedLyrics {
    fn prepare_lines(
        &mut self,
        width: f32,
        line_size: f32,
        line_height: f32,
        now: Instant,
        cx: &App,
    ) {
        let is_stale = self.layout.as_ref().is_none_or(|layout| {
            !layout.fits(width, line_size) || layout.line_height != line_height
        });
        if is_stale {
            let layout = RowLayout::measure(self.lines(), width, line_size, line_height, cx);
            let top = self.active.map_or(0., |index| layout.scroll_top_for(index));
            self.scroll_top = Transition::new(top, SCROLL_DURATION, Curve::InOut);
            self.layout = Some(layout);
        }
        let count = self.lines().len();
        if self.animations.len() != count {
            let theme = *DerivedTheme::global(cx);
            self.animations = (0..count)
                .map(|index| LineAnimation::new(self.look_of(index, &theme), now))
                .collect();
        }
    }

    fn is_animating(&self, now: Instant) -> bool {
        self.scroll_top.is_running(now)
            || self
                .animations
                .iter()
                .any(|animation| animation.is_running(now))
    }

    fn render_lines(
        &mut self,
        height: f32,
        theme: &DerivedTheme,
        motion: Motion,
        now: Instant,
    ) -> Div {
        let Some(layout) = &self.layout else {
            return div();
        };
        let Content::Ready(lyrics) = &self.content else {
            return div();
        };
        let is_rtl = lyrics.is_right_to_left;
        let scroll_top = self.scroll_top.value(now);
        let line_height = layout.line_height;
        let mut column = div()
            .absolute()
            .left_0()
            .right_0()
            .top(px(height / 2. - scroll_top))
            .flex()
            .flex_col()
            .when(is_rtl, |this| this.items_end())
            .when(!is_rtl, |this| this.items_start());
        for (index, rows) in layout.rows.iter().enumerate() {
            let look = self.look_of(index, theme);
            if self.animations[index].target() != look {
                self.animations[index].retarget(look, motion, now);
            }
            let color = self.animations[index].look_at(now).color;
            let weight = match self.active == Some(index) {
                true => TypeRole::LabelMedium.emphasized_weight(),
                false => TypeRole::LabelMedium.weight(),
            };
            let line_top = layout.top_of(index);
            let size = layout.line_size;
            let split = lyrics
                .lines
                .get(index)
                .filter(|_| self.active == Some(index))
                .and_then(|line| split_rows(line, rows));
            let active_word = self.active_word;
            column = column.children(rows.iter().enumerate().map(|(row, text)| {
                let center = height / 2. + line_top + (row as f32 + 0.5) * line_height - scroll_top;
                let alpha = mask_alpha(center / height);
                div()
                    .debug_selector(|| format!("max-lyrics-row-{index}-{row}"))
                    .h(px(line_height))
                    .flex_shrink_0()
                    .whitespace_nowrap()
                    .text_size(px(size))
                    .line_height(px(line_height))
                    .font_weight(weight)
                    .text_color(Rgba {
                        a: color.a * alpha,
                        ..color
                    })
                    .when_some(
                        split.as_ref().and_then(|split| split.get(row)),
                        |this, pieces| {
                            this.flex().flex_row().children(pieces.iter().map(|piece| {
                                let word_color = match read_word_progress(piece.word, active_word) {
                                    WordProgress::Past => color,
                                    WordProgress::Current => theme.accent,
                                    WordProgress::Upcoming => Rgba {
                                        a: color.a * UPCOMING_WORD_ALPHA,
                                        ..color
                                    },
                                };
                                div()
                                    .debug_selector(|| {
                                        format!("max-lyrics-word-{index}-{}", piece.word)
                                    })
                                    .whitespace_nowrap()
                                    .text_color(Rgba {
                                        a: word_color.a * alpha,
                                        ..word_color
                                    })
                                    .child(piece.text.clone())
                            }))
                        },
                    )
                    .when(split.is_none(), |this| this.child(text.clone()))
            }));
        }
        if let Some(provider) = lyrics.provider.clone() {
            column = column.child(
                div()
                    .debug_selector(|| "max-lyrics-provider".to_string())
                    .mt(px(PROVIDER_TOP_MARGIN))
                    .h(px(line_height))
                    .text_size(px(PROVIDER_SIZE))
                    .line_height(px(line_height))
                    .text_color(theme.text_primary.alpha(PROVIDER_ALPHA))
                    .child(format!("Lyrics provided by {provider}")),
            );
        }
        div().size_full().child(column)
    }
}

fn render_skeleton(line_size: f32, line_height: f32, height: f32, theme: &DerivedTheme) -> Div {
    let bar_height = line_size * SKELETON_HEIGHT_EM;
    let bar_pitch = bar_height + line_height * SKELETON_GAP_RATIO;
    let bars = SKELETON_WIDTHS.iter().enumerate().map(|(index, width)| {
        let center = height / 2. + index as f32 * bar_pitch + bar_height / 2.;
        let fade = mask_alpha(center / height);
        div()
            .debug_selector(|| "max-lyrics-skeleton".to_string())
            .h(px(bar_height))
            .w(relative(width / 100.))
            .mb(px(line_height * SKELETON_GAP_RATIO))
            .rounded(px(4.))
            .bg(theme.hl_med)
            .with_animation(
                ("max-lyrics-skeleton", index),
                Animation::new(Duration::from_secs(2))
                    .repeat()
                    .with_max_fps(SKELETON_MAX_FPS),
                move |this, delta| {
                    let phase = ((delta - index as f32 * SKELETON_DELAY) * std::f32::consts::TAU)
                        .cos()
                        * 0.5
                        + 0.5;
                    this.opacity((0.5 + 0.5 * phase) * fade)
                },
            )
    });
    div()
        .absolute()
        .left_0()
        .right_0()
        .top(px(height / 2.))
        .flex()
        .flex_col()
        .items_start()
        .children(bars)
}

fn render_failed(on_retry: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static) -> EmptyState {
    EmptyState::new("Couldn't load lyrics")
        .size(EmptySize::Compact)
        .icon("icons/mic-vocal.svg")
        .selector("max-lyrics-failed")
        .fill()
        .action(
            div().mx_auto().mt_3().child(
                Button::new("max-lyrics-retry", "Retry")
                    .selector("max-lyrics-retry")
                    .on_click(on_retry),
            ),
        )
}

fn render_missing() -> EmptyState {
    EmptyState::new("No synced lyrics available")
        .size(EmptySize::Compact)
        .icon("icons/mic-vocal.svg")
        .selector("max-lyrics-missing")
        .fill()
}
