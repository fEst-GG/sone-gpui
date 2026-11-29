use gpui_kit::*;

use crate::appearance::{DerivedTheme, TypeRole};
use crate::playback::Player;
use crate::tv::card_row::EDGE_PADDING_PX;
use crate::tv::focus::FocusRing;
use crate::tv::track_row::{render_track_column, render_track_row};

const QUEUE_ROW_COUNT: usize = 30;
const PLAY_BUTTON_ID: &str = "tv-play";

pub fn render_queue(
    ring: &FocusRing,
    player: &Entity<Player>,
    title: &'static str,
    page_scroll: &ScrollHandle,
    theme: &DerivedTheme,
    cx: &App,
) -> Option<Div> {
    let state = player.read(cx);
    let entries: Vec<_> = state
        .manual_queue()
        .iter()
        .chain(state.context_queue())
        .take(QUEUE_ROW_COUNT)
        .collect();
    if entries.is_empty() {
        return None;
    }
    let rows = entries.iter().enumerate().map(|(index, entry)| {
        let player = player.clone();
        let ring_handle = ring.clone();
        render_track_row(
            ring,
            format!("tv-queue-{index}"),
            index + 1,
            &entry.track,
            false,
            theme,
        )
        .group("tv-queue")
        .scroller(page_scroll)
        .on_press(move |_, cx| {
            player.update(cx, |player, cx| player.play_queue_entry(index, cx));
            ring_handle.focus(Some(PLAY_BUTTON_ID.into()));
        })
    });
    Some(
        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(
                div()
                    .px(px(EDGE_PADDING_PX))
                    .text_size(px(26.))
                    .font_weight(TypeRole::TitleLarge.emphasized_weight())
                    .child(title),
            )
            .child(render_track_column(rows)),
    )
}
