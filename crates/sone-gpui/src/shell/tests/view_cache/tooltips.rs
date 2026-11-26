use std::time::Duration;

use gpui_kit::{TestAppContext, VisualTestContext};

use super::fresh_frame::{run_recorded, settle, LaidOutTexts};
use super::{click, hover, open};

const TOOLTIP: &str = "Sort by Recents";

fn hover_for_a_while(selector: &'static str, cx: &mut VisualTestContext) {
    let bounds = cx.debug_bounds(selector).expect(selector);
    hover(bounds.center(), cx);
    for _ in 0..4 {
        cx.executor().advance_clock(Duration::from_millis(500));
        cx.run_until_parked();
        cx.update(|window, cx| window.draw(cx).clear(cx));
    }
}

#[test]
fn a_button_shows_no_tooltip_over_its_own_open_menu() {
    run_recorded(|cx: &mut TestAppContext, texts: &LaidOutTexts| {
        let (_fixture, cx) = open(cx);
        settle(cx);
        texts.take();
        hover_for_a_while("library-sort", cx);
        assert!(texts.take().contains(TOOLTIP), "the tooltip never showed");

        click("library-sort", cx);
        settle(cx);
        texts.take();
        hover_for_a_while("library-sort", cx);

        assert!(!texts.take().contains(TOOLTIP));
    });
}
