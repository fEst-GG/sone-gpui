use std::cell::RefCell;
use std::rc::Rc;

use gpui_kit::TestAppContext;

use super::failures::{confirm_start, open_streaming_player, play};
use crate::collection::test_support::{connect_library, serve_next_stream};
use crate::playback::Seeked;

#[gpui_kit::test]
fn seeking_a_started_track_announces_the_position(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    let (player, events, cx) = open_streaming_player(cx);
    serve_next_stream(&server);
    play(&player, &[1], cx);
    confirm_start(&player, &events, cx);
    let positions = Rc::new(RefCell::new(Vec::new()));
    let recorded = Rc::clone(&positions);
    let subscription = cx.update(|_, cx| {
        cx.subscribe(&player, move |_, event: &Seeked, _| {
            recorded.borrow_mut().push(event.position_secs)
        })
    });

    player.update(cx, |player, cx| player.seek(42., cx));

    assert_eq!(*positions.borrow(), [42.]);
    drop(subscription);
}
