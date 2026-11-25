use gpui_kit::*;

actions!(maximized_player, [HideCursor]);

#[cfg(test)]
#[derive(Default)]
pub struct HideCursorCount(pub u32);

#[cfg(test)]
impl Global for HideCursorCount {}

pub fn init(cx: &mut App) {
    cx.bind_keys([KeyBinding::new("f24", HideCursor, None)]);
    #[cfg(test)]
    cx.set_global(HideCursorCount::default());
    cx.on_action(|_: &HideCursor, cx| {
        #[cfg(test)]
        {
            cx.global_mut::<HideCursorCount>().0 += 1;
        }
        cx.stop_propagation();
    });
}

pub fn hide_cursor(window: &mut Window, cx: &mut App) {
    if let Ok(keystroke) = Keystroke::parse("f24") {
        window.dispatch_keystroke(keystroke, cx);
    }
}
