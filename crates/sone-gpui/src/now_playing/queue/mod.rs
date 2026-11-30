mod drag;
#[cfg(test)]
mod drag_tests;
mod items;
mod reorder;
mod rows;
mod sections;
#[cfg(test)]
mod tests;

use std::rc::Rc;
use std::time::Duration;

use gpui_kit::component::{v_virtual_list, VirtualListScrollHandle};
use gpui_kit::*;

use crate::appearance::{render_scrollbar, DerivedTheme};
use crate::collection::Library;
use crate::navigation::ViewSelected;
use crate::offline::Downloads;
use crate::playback::Player;
use crate::smooth_scroll::SmoothScroll;
use drag::{edge_scroll_speed, DragState, DraggedRow};
use items::{build_items, find_item_at, measure_items, QueueCounts, QueueItem};
use reorder::move_entry;

const MAX_TICK: Duration = Duration::from_millis(50);

pub struct QueueView {
    pub(super) player: Entity<Player>,
    scroll_handle: VirtualListScrollHandle,
    smooth_scroll: SmoothScroll,
    items: Vec<QueueItem>,
    heights: Vec<f32>,
    drag: Option<DragState>,
    _player_observation: Subscription,
    _library_observation: Subscription,
    _downloads_observation: Subscription,
}

impl EventEmitter<ViewSelected> for QueueView {}

impl QueueView {
    pub fn new(player: Entity<Player>, cx: &mut Context<Self>) -> Self {
        let scroll_handle = VirtualListScrollHandle::new();
        Self {
            smooth_scroll: SmoothScroll::new(scroll_handle.base_handle()),
            scroll_handle,
            items: Vec::new(),
            heights: Vec::new(),
            drag: None,
            _player_observation: cx.observe(&player, |_, _, cx| cx.notify()),
            _library_observation: cx.observe(&Library::global(cx), |_, _, cx| cx.notify()),
            _downloads_observation: cx.observe(&Downloads::global(cx), |_, _, cx| cx.notify()),
            player,
        }
    }

    fn count_items(&self, cx: &App) -> QueueCounts {
        let player = self.player.read(cx);
        QueueCounts {
            history: player.recent_history().len(),
            has_current: player.current_track().is_some(),
            manual: player.manual_queue().len(),
            context: player.context_queue().len(),
        }
    }

    fn find_entry_index(&self, qid: u64, cx: &App) -> Option<usize> {
        let player = self.player.read(cx);
        let entries = player.manual_queue().iter().chain(player.context_queue());
        entries
            .map(|entry| entry.qid)
            .position(|current| current == qid)
    }

    fn begin_drag(&mut self, qid: u64, cx: &mut Context<Self>) {
        let now = cx.background_executor().now();
        self.drag = self
            .find_entry_index(qid, cx)
            .map(|from| DragState::new(qid, from, now));
        cx.notify();
    }

    fn update_drag(
        &mut self,
        position: Point<Pixels>,
        viewport: Bounds<Pixels>,
        cx: &mut Context<Self>,
    ) {
        let Some(drag) = self.drag.as_mut() else {
            return;
        };
        drag.viewport = viewport;
        drag.pointer = viewport.contains(&position).then_some(position);
        self.retarget();
        cx.notify();
    }

    fn retarget(&mut self) {
        let Some(drag) = self.drag.as_mut() else {
            return;
        };
        drag.target = drag.pointer.and_then(|pointer| {
            let scroll_offset = f32::from(self.scroll_handle.base_handle().offset().y);
            let offset = f32::from(pointer.y - drag.viewport.top()) - scroll_offset;
            let item = find_item_at(&self.heights, offset)?;
            match self.items.get(item)? {
                QueueItem::Row(position) => Some(*position),
                _ => None,
            }
        });
    }

    fn finish_drag(&mut self, cx: &mut Context<Self>) {
        let Some(drag) = self.drag.take() else {
            return;
        };
        let Some(target_index) = drag.target else {
            cx.notify();
            return;
        };
        let (order, manual_count) = {
            let player = self.player.read(cx);
            let entries = player.manual_queue().iter().chain(player.context_queue());
            (
                entries.map(|entry| entry.qid).collect::<Vec<_>>(),
                player.manual_queue().len(),
            )
        };
        let source_index = order.iter().position(|qid| *qid == drag.qid);
        let queue_order = source_index
            .and_then(|source_index| move_entry(&order, manual_count, source_index, target_index));
        if let Some(queue_order) = queue_order {
            self.player.update(cx, |player, cx| {
                player.reorder_queue(&queue_order.order, queue_order.manual_count, cx)
            });
        }
        cx.notify();
    }

    fn sync_drag(&mut self, window: &mut Window, cx: &App) {
        if self.drag.is_some() && !cx.has_active_drag() {
            self.drag = None;
            return;
        }
        let Some(qid) = self.drag.as_ref().map(|drag| drag.qid) else {
            return;
        };
        let Some(source_index) = self.find_entry_index(qid, cx) else {
            self.drag = None;
            return;
        };
        let Some(drag) = self.drag.as_mut() else {
            return;
        };
        drag.source_index = source_index;
        let now = cx.background_executor().now();
        let elapsed = now.saturating_duration_since(drag.last_tick).min(MAX_TICK);
        drag.last_tick = now;
        let Some(pointer) = drag.pointer else {
            return;
        };
        let height = f32::from(drag.viewport.size.height);
        let speed = edge_scroll_speed(f32::from(pointer.y - drag.viewport.top()), height);
        if speed == 0. {
            return;
        }
        let handle = self.scroll_handle.base_handle();
        let mut offset = handle.offset();
        let limit = handle.max_offset().y;
        offset.y = (offset.y - px(speed * elapsed.as_secs_f32())).clamp(-limit, px(0.));
        handle.set_offset(offset);
        self.retarget();
        window.request_animation_frame();
    }
}

impl Render for QueueView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        self.items = build_items(&self.count_items(cx));
        self.heights = measure_items(&self.items);
        self.sync_drag(window, cx);
        let sizes = Rc::new(
            self.heights
                .iter()
                .map(|height| size(px(0.), px(*height)))
                .collect::<Vec<_>>(),
        );
        let view = cx.entity();
        div()
            .id("queue-view")
            .debug_selector(|| "queue-view".to_string())
            .relative()
            .size_full()
            .on_drag_move(
                cx.listener(|this, event: &DragMoveEvent<DraggedRow>, _, cx| {
                    this.update_drag(event.event.position, event.bounds, cx);
                }),
            )
            .on_drop(cx.listener(|this, _: &DraggedRow, _, cx| this.finish_drag(cx)))
            .child(
                v_virtual_list(view, "queue-list", sizes, move |this, range, _, cx| {
                    range
                        .map(|index| this.render_item(index, &theme, cx))
                        .collect()
                })
                .track_scroll(&self.scroll_handle)
                .size_full(),
            )
            .child(self.smooth_scroll.render_listener())
            .child(render_scrollbar(&self.scroll_handle, &theme))
    }
}
