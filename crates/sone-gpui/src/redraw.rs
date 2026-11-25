use gpui_kit::*;

pub fn notify_after_draw(window: &Window, cx: &mut App) {
    let view_id = window.current_view();
    cx.defer(move |cx| cx.notify(view_id));
}
