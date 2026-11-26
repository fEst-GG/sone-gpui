use gpui_kit::*;
use sone_sync::SyncTrigger;

use super::sidebar_status::describe_queue;
use super::Downloads;
use crate::appearance::{new_tooltip, DerivedTheme, TypeRole};
use crate::collection::Library;

const STRIP_HEIGHT: f32 = 28.;

fn render_strip(icon: &'static str, text: String, theme: &DerivedTheme) -> Stateful<Div> {
    let tooltip = SharedString::from(text.clone());
    div()
        .id("offline-status")
        .debug_selector(|| "offline-status".into())
        .relative()
        .h(px(STRIP_HEIGHT))
        .flex_shrink_0()
        .px_4()
        .flex()
        .items_center()
        .gap_2()
        .border_t_1()
        .border_color(theme.border_subtle)
        .text_color(theme.text_muted)
        .tooltip(move |window, cx| new_tooltip(tooltip.clone()).build(window, cx))
        .child(
            svg()
                .path(icon)
                .size(px(14.))
                .flex_shrink_0()
                .text_color(theme.text_muted),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_size(px(12.))
                .line_height(px(16.))
                .font_weight(TypeRole::LabelMedium.weight())
                .truncate()
                .child(text),
        )
}

pub fn render_mobile_status(theme: &DerivedTheme, cx: &App) -> Option<AnyElement> {
    if Library::global(cx).read(cx).is_unreachable() {
        return Some(
            render_strip("icons/wifi-off.svg", "Offline".into(), theme)
                .cursor_pointer()
                .on_click(|_, _, cx| Library::request_sync(SyncTrigger::NetworkRecovered, cx))
                .into_any_element(),
        );
    }
    let queue = describe_queue(Downloads::global(cx).read(cx));
    let progress = queue.progress?;
    Some(
        render_strip(queue.icon, queue.text, theme)
            .child(
                div()
                    .absolute()
                    .bottom_0()
                    .left_0()
                    .h(px(2.))
                    .w(relative(progress))
                    .bg(theme.accent),
            )
            .into_any_element(),
    )
}
