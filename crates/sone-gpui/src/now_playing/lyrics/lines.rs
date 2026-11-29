use std::time::Instant;

use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::layout::{LyricsLayout, BOTTOM_SPACER, PROVIDER_PADDING};
use super::style::{LineAnimation, Look, LINE_GAP, ROW_HEIGHT};
use super::{states, Content, LyricsView};
use crate::animation::{Curve, Motion, TimingExt};
use crate::appearance::{render_scrollbar, DerivedTheme, TypeRole, SCROLLBAR_WIDTH};
use crate::lyrics::{read_word_progress, split_rows, WordPiece, WordProgress};

fn choose_look(active: Option<usize>, index: usize, theme: &DerivedTheme) -> Look {
    match active {
        Some(active) if active == index => Look {
            growth: 1.,
            color: theme.text_primary,
        },
        Some(active) if index < active => Look {
            growth: 0.,
            color: theme.text_disabled,
        },
        _ => Look {
            growth: 0.,
            color: theme.text_faint,
        },
    }
}

impl LyricsView {
    pub(super) fn render_plain_area(&self, theme: &DerivedTheme) -> impl IntoElement {
        let Content::Ready(lyrics) = &self.content else {
            return div();
        };
        div()
            .relative()
            .size_full()
            .child(
                div()
                    .id("lyrics-scroll")
                    .size_full()
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll_handle)
                    .pl_6()
                    .pr(px(self.gutter.width()))
                    .py_4()
                    .child(states::render_plain(lyrics, theme)),
            )
            .child(self.gutter.probe(&self.scroll_handle))
            .child(self.smooth_scroll.render_listener())
            .child(render_scrollbar(&self.scroll_handle, theme))
    }

    pub(super) fn render_synced_area(
        &mut self,
        theme: &DerivedTheme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let now = Instant::now();
        let Content::Ready(lyrics) = &self.content else {
            return div().into_any_element();
        };
        let size = self.area.get();
        let width = size.map(|size| f32::from(size.width) - SCROLLBAR_WIDTH);
        let is_stale =
            |layout: &LyricsLayout| width.is_some_and(|w| (layout.width() - w).abs() > 0.5);
        let needs_measure = self.layout.as_ref().is_none_or(is_stale);
        if needs_measure {
            self.layout = width.map(|width| {
                LyricsLayout::measure(&lyrics.lines, lyrics.provider.is_some(), width, cx)
            });
        }
        let Content::Ready(lyrics) = &self.content else {
            return div().into_any_element();
        };
        let mut is_animating = false;
        if self.animations.len() != lyrics.lines.len() {
            self.animations = (0..lyrics.lines.len())
                .map(|index| LineAnimation::new(choose_look(self.active, index, theme), now))
                .collect();
        }
        let motion = Motion::read(cx);
        for (index, animation) in self.animations.iter_mut().enumerate() {
            let look = choose_look(self.active, index, theme);
            if animation.target() != look {
                animation.retarget(look, motion, now);
            }
            is_animating |= animation.is_running(now);
        }
        if let (Some(layout), Some(size)) = (&self.layout, size) {
            let viewport_height = f32::from(size.height);
            let current_top = -f32::from(self.scroll_handle.offset().y);
            if self.viewport != size || needs_measure {
                self.viewport = size;
                self.scroll.accept_resize(current_top);
                self.is_scroll_wanted = true;
            }
            if self.is_scroll_wanted && !self.scroll.is_suspended() {
                if let Some(active) = self.active {
                    let target = layout.compute_scroll_top(active, viewport_height);
                    self.scroll.follow(current_top, target, motion, now);
                }
                self.is_scroll_wanted = false;
            }
            let real_max_top = f32::from(self.scroll_handle.max_offset().y);
            let max_top = if real_max_top > 0. {
                real_max_top
            } else {
                f32::INFINITY
            };
            if let Some(top) = self.scroll.advance(current_top, max_top, now) {
                let offset = self.scroll_handle.offset();
                self.scroll_handle.set_offset(point(offset.x, px(-top)));
            }
            is_animating |= self.scroll.is_running();
        }
        if is_animating {
            window.request_animation_frame();
        }
        let is_rtl = lyrics.is_right_to_left;
        let mut column = div()
            .flex()
            .flex_col()
            .gap(px(LINE_GAP))
            .py(px(super::layout::COLUMN_PADDING))
            .when(is_rtl, |this| this.items_end())
            .when(!is_rtl, |this| this.items_start());
        if let Some(layout) = &self.layout {
            for (index, rows) in layout.rows.iter().enumerate() {
                let look = self.animations[index].look_at(now);
                let is_active = self.active == Some(index);
                let split = lyrics
                    .lines
                    .get(index)
                    .filter(|_| is_active)
                    .and_then(|line| split_rows(line, rows));
                column = column.child(self.render_line(
                    index,
                    rows,
                    split.as_deref(),
                    look,
                    is_active,
                    is_rtl,
                    theme,
                    cx,
                ));
            }
            column = column.child(div().h(px(BOTTOM_SPACER)).w_full()).children(
                states::render_provider(lyrics, theme)
                    .map(|provider| provider.pb(px(PROVIDER_PADDING))),
            );
        }
        let show_sync = self.scroll.is_suspended();
        div()
            .size_full()
            .pl_6()
            .py_4()
            .child(
                div()
                    .relative()
                    .debug_selector(|| "lyrics-viewport".to_string())
                    .size_full()
                    .overflow_hidden()
                    .child(self.area.probe())
                    .child(
                        div()
                            .id("lyrics-scroll")
                            .size_full()
                            .overflow_y_scroll()
                            .track_scroll(&self.scroll_handle)
                            .child(column),
                    )
                    .child(self.smooth_scroll.render_listener())
                    .child(render_scrollbar(&self.scroll_handle, theme))
                    .when(show_sync, |this| {
                        this.child(
                            states::render_sync_button(theme)
                                .on_click(cx.listener(|this, _, _, cx| this.resume_following(cx)))
                                .with_timing(
                                    "lyrics-sync-fade",
                                    Motion::read(cx).timing(
                                        std::time::Duration::from_millis(200),
                                        Curve::Decelerate,
                                    ),
                                    |this, delta| {
                                        this.opacity(delta).bottom(px(16. - 8. * (1. - delta)))
                                    },
                                ),
                        )
                    }),
            )
            .into_any_element()
    }

    #[allow(clippy::too_many_arguments)]
    fn render_line(
        &self,
        index: usize,
        rows: &[SharedString],
        split: Option<&[Vec<WordPiece>]>,
        look: Look,
        is_active: bool,
        is_rtl: bool,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let weight = match is_active {
            true => TypeRole::LabelMedium.emphasized_weight(),
            false => TypeRole::LabelMedium.weight(),
        };
        let group = SharedString::from(format!("lyrics-line-{index}"));
        let hover_color = theme.text_secondary;
        let active_word = self.active_word;
        let rows = rows.iter().enumerate().map(|(row_index, row)| {
            let pieces = split.and_then(|split| split.get(row_index));
            let text = div()
                .debug_selector(|| format!("lyrics-row-{index}-{row_index}"))
                .h(px(ROW_HEIGHT))
                .flex_shrink_0()
                .whitespace_nowrap()
                .text_size(px(look.size()))
                .line_height(px(ROW_HEIGHT))
                .font_weight(weight)
                .text_color(look.color)
                .when(!is_active, |this| {
                    this.group_hover(group.clone(), move |style| style.text_color(hover_color))
                })
                .when_some(pieces, |this, pieces| {
                    this.flex().flex_row().children(pieces.iter().map(|piece| {
                        let color = match read_word_progress(piece.word, active_word) {
                            WordProgress::Past => look.color,
                            WordProgress::Current => theme.accent,
                            WordProgress::Upcoming => theme.text_secondary,
                        };
                        div()
                            .debug_selector(|| format!("lyrics-word-{index}-{}", piece.word))
                            .whitespace_nowrap()
                            .text_color(color)
                            .child(piece.text.clone())
                    }))
                })
                .when(pieces.is_none(), |this| this.child(row.clone()));
            text
        });
        div()
            .id(("lyrics-line", index))
            .debug_selector(|| format!("lyrics-line-{index}"))
            .group(group.clone())
            .flex()
            .flex_col()
            .flex_shrink_0()
            .when(is_rtl, |this| this.items_end())
            .when(!is_rtl, |this| this.items_start())
            .cursor_pointer()
            .on_click(cx.listener(move |this, _, _, cx| this.seek_to_line(index, cx)))
            .children(rows)
    }
}
