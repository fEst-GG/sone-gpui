use gpui_kit::{AppContext, TestAppContext};
use tokio::sync::mpsc::unbounded_channel;

use super::audio_engine::report_failure;
use super::{AudioEvent, Player};
use crate::collection::test_support::{open_library, wait_until};
use crate::toast::{ToastKind, Toaster};

#[test]
fn a_failed_audio_command_is_reported_and_a_successful_one_is_not() {
    let (events, mut receiver) = unbounded_channel();

    let failed = report_failure(&events, Err("device busy".into()));
    let succeeded = report_failure(&events, Ok(()));

    assert_eq!(failed, Err("device busy".to_string()));
    assert_eq!(succeeded, Ok(()));
    assert_eq!(
        receiver.try_recv(),
        Ok(AudioEvent::CommandFailed {
            message: "device busy".into()
        })
    );
    assert!(receiver.try_recv().is_err());
}

#[gpui_kit::test]
fn a_failed_audio_command_is_shown_as_a_toast(cx: &mut TestAppContext) {
    open_library(cx, |_| {});
    let (sender, events) = unbounded_channel();
    let _player = cx.new(|cx| Player::new(events, 1., "LOSSLESS".into(), false, cx));

    sender
        .send(AudioEvent::CommandFailed {
            message: "exclusive mode needs a free device".into(),
        })
        .unwrap();

    wait_until(cx.add_empty_window(), |cx| {
        cx.update(|_, cx| Toaster::global(cx).read(cx).messages())
            == [(
                ToastKind::Error,
                "exclusive mode needs a free device".to_string(),
            )]
    });
}
