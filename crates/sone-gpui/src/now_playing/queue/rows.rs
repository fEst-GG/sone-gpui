use std::rc::Rc;

use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use tidal_client::tidal_api::TidalTrack;

use super::drag::{DragGhost, DraggedRow};
use super::items::{QueueItem, DIVIDER_HEIGHT, ROW_HEIGHT};
use super::sections::{
    render_divider, render_empty, render_heading, render_label, render_next_heading,
    render_source_label,
};
use super::QueueView;
use crate::appearance::DerivedTheme;
use crate::library::format_display_title;
use crate::now_playing::row::{render_drawer_row, DrawerRow, RowAction, RowState};
use crate::now_playing::source_link::resolve_source_view;

const GRIP_WIDTH: f32 = 24.;
const GHOST_WIDTH: f32 = 320.;
const HISTORY_ROW_GAP: f32 = 2.;

impl QueueView {
    fn queue_entry(&self, position: usize, cx: &App) -> Option<(u64, TidalTrack)> {
        let player = self.player.read(cx);
        let manual = player.manual_queue();
        let entry = match position.checked_sub(manual.len()) {
            None => manual.get(position),
            Some(offset) => player.context_queue().get(offset),
        };
        entry.map(|entry| (entry.qid, entry.track.clone()))
    }

    pub(super) fn render_item(
        &mut self,
        index: usize,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let top_padding = if index == 0 { 16. } else { 24. };
        let content = match self.items[index] {
            QueueItem::HistoryHeading => render_heading("History", top_padding, theme),
            QueueItem::NowPlayingHeading => render_heading("Now playing", top_padding, theme),
            QueueItem::HistoryRow(position) => {
                let history = self.player.read(cx).recent_history();
                let is_last = position + 1 == history.len();
                let Some(track) = history.get(position).map(|track| (*track).clone()) else {
                    return div().into_any_element();
                };
                let play = track.clone();
                let on_click: RowAction<Self> = Rc::new(move |this, _, cx| {
                    this.player
                        .update(cx, |player, cx| player.play_track(play.clone(), cx));
                });
                let state = RowState {
                    is_active: false,
                    is_playing: false,
                    is_dimmed: true,
                };
                div()
                    .when(!is_last, |this| this.pb(px(HISTORY_ROW_GAP)))
                    .child(render_plain_row(
                        "history-row",
                        position,
                        &track,
                        state,
                        on_click,
                        theme,
                        cx,
                    ))
            }
            QueueItem::NowPlayingRow => {
                let player = self.player.read(cx);
                let Some(track) = player.current_track().cloned() else {
                    return div().into_any_element();
                };
                let state = RowState {
                    is_active: true,
                    is_playing: player.is_playing(),
                    is_dimmed: false,
                };
                let on_click: RowAction<Self> = Rc::new(|_, _, _| {});
                div().child(render_plain_row(
                    "now-playing-row",
                    0,
                    &track,
                    state,
                    on_click,
                    theme,
                    cx,
                ))
            }
            QueueItem::NextHeading => {
                let player = self.player.read(cx);
                let has_manual = !player.manual_queue().is_empty();
                let source = player.source().cloned();
                let track_id = player.current_track().map(|track| track.id);
                let link = source
                    .as_ref()
                    .and_then(|source| resolve_source_view(source, track_id, cx));
                let label = match has_manual {
                    true => render_label("Next in queue", theme),
                    false => {
                        render_source_label("queue-next-source", source.as_ref(), link, theme, cx)
                    }
                };
                render_next_heading(label, top_padding, theme, cx)
            }
            QueueItem::Divider => {
                let player = self.player.read(cx);
                let source = player.context_source().or_else(|| player.source()).cloned();
                let track_id = player.current_track().map(|track| track.id);
                let link = source
                    .as_ref()
                    .and_then(|source| resolve_source_view(source, track_id, cx));
                render_divider(
                    render_source_label("queue-divider-source", source.as_ref(), link, theme, cx),
                    DIVIDER_HEIGHT,
                )
            }
            QueueItem::Empty => render_empty(top_padding),
            QueueItem::Footer => div().h(px(16.)),
            QueueItem::Row(position) => return self.render_queue_row(position, theme, cx),
        };
        div().px_6().child(content).into_any_element()
    }

    fn render_queue_row(
        &mut self,
        position: usize,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some((qid, track)) = self.queue_entry(position, cx) else {
            return div().into_any_element();
        };
        let drag = self.drag.as_ref();
        let is_dragged = drag.is_some_and(|drag| drag.source_index == position);
        let is_above = drag.is_some_and(|drag| drag.has_indicator_above(position));
        let is_below = drag.is_some_and(|drag| drag.has_indicator_below(position));
        let view = cx.entity();
        let dragged_row = DraggedRow {
            qid,
            title: format_display_title(&track).into(),
            width: px(GHOST_WIDTH),
        };
        let ghost_theme = *theme;
        let on_click: RowAction<Self> = Rc::new(move |this, _, cx| {
            this.player
                .update(cx, |player, cx| player.play_queue_entry(position, cx));
        });
        let on_remove: RowAction<Self> = Rc::new(move |this, _, cx| {
            this.player
                .update(cx, |player, cx| player.remove_from_queue(position, cx));
        });
        let state = RowState {
            is_active: false,
            is_playing: false,
            is_dimmed: false,
        };
        let row = render_drawer_row(
            DrawerRow {
                id: "queue-row",
                index: position,
                track: &track,
                state,
                on_click,
                on_remove: Some(on_remove),
            },
            theme,
            cx,
        );
        let hover_color = theme.text_muted;
        let group = SharedString::from(format!("queue-grip-{position}"));
        let row_element = div()
            .id(("queue-item", position))
            .debug_selector(|| format!("queue-item-{position}"))
            .relative()
            .h(px(ROW_HEIGHT))
            .flex()
            .items_center()
            .gap_1()
            .rounded_md()
            .when(is_dragged, |this| this.opacity(0.3))
            .on_drag(dragged_row, move |dragged_row, _, _, cx| {
                view.update(cx, |this, cx| this.begin_drag(dragged_row.qid, cx));
                cx.new(|_| DragGhost::new(dragged_row.clone(), ghost_theme))
            })
            .when(is_above, |this| this.child(render_drop_line(true, theme)))
            .child(
                div()
                    .group(group.clone())
                    .w(px(GRIP_WIDTH))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor_grab()
                    .child(
                        svg()
                            .path("icons/grip-vertical.svg")
                            .size(px(14.))
                            .text_color(theme.text_disabled)
                            .group_hover(group, move |style| style.text_color(hover_color)),
                    ),
            )
            .child(div().flex_1().min_w_0().child(row))
            .when(is_below, |this| this.child(render_drop_line(false, theme)));
        div().px_6().child(row_element).into_any_element()
    }
}

fn render_plain_row(
    id: &'static str,
    position: usize,
    track: &TidalTrack,
    state: RowState,
    on_click: RowAction<QueueView>,
    theme: &DerivedTheme,
    cx: &mut Context<QueueView>,
) -> Stateful<Div> {
    render_drawer_row(
        DrawerRow {
            id,
            index: position,
            track,
            state,
            on_click,
            on_remove: None,
        },
        theme,
        cx,
    )
}

fn render_drop_line(is_above: bool, theme: &DerivedTheme) -> Div {
    div()
        .debug_selector(move || format!("drop-line-{}", if is_above { "above" } else { "below" }))
        .absolute()
        .left(px(GRIP_WIDTH))
        .right_0()
        .h(px(2.))
        .rounded_full()
        .bg(theme.accent)
        .when(is_above, |this| this.top(px(-1.)))
        .when(!is_above, |this| this.bottom(px(-1.)))
        .child(
            div()
                .absolute()
                .left(px(-4.))
                .top(px(-3.))
                .size(px(8.))
                .rounded_full()
                .bg(theme.accent),
        )
}
