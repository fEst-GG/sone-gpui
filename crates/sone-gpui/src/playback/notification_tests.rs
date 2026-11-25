use std::cell::Cell;
use std::rc::Rc;

use gpui_kit::{AppContext, Entity, TestAppContext};

use super::tests::open_player;
use super::GaplessSettings;
use crate::player_bar::{TransportControls, TransportStyle};

pub(crate) fn count_notifications<T: 'static>(
    entity: &Entity<T>,
    cx: &mut TestAppContext,
    change: impl FnOnce(&mut TestAppContext),
) -> usize {
    let counter = Rc::new(Cell::new(0));
    let subscription = cx.update(|cx| {
        let counter = counter.clone();
        cx.observe(entity, move |_, _| counter.set(counter.get() + 1))
    });
    change(cx);
    cx.run_until_parked();
    drop(subscription);
    counter.get()
}

#[gpui_kit::test]
fn a_polled_position_reaches_the_transport_without_notifying_the_player(cx: &mut TestAppContext) {
    let player = open_player(cx);
    let transport =
        cx.new(|cx| TransportControls::new(player.clone(), TransportStyle::PLAYER_BAR, cx));
    player.update(cx, |player, cx| player.force_position(1., true, cx));
    let poll = |position_secs| {
        let player = player.clone();
        move |cx: &mut TestAppContext| {
            player.update(cx, |player, cx| {
                player.apply_polled_position(position_secs, cx)
            })
        }
    };

    assert_eq!(count_notifications(&transport, cx, poll(2.)), 1);
    assert_eq!(count_notifications(&player, cx, poll(3.)), 0);
    let position_secs = player.read_with(cx, |player, _| player.position_secs());
    assert_eq!(position_secs, 3.);
}

#[gpui_kit::test]
fn a_position_polled_before_a_pause_is_ignored(cx: &mut TestAppContext) {
    let player = open_player(cx);
    let transport =
        cx.new(|cx| TransportControls::new(player.clone(), TransportStyle::PLAYER_BAR, cx));
    player.update(cx, |player, cx| player.force_position(1., false, cx));

    let count = count_notifications(&transport, cx, |cx| {
        player.update(cx, |player, cx| player.apply_polled_position(2., cx));
    });

    assert_eq!(count, 0);
    let position_secs = player.read_with(cx, |player, _| player.position_secs());
    assert_eq!(position_secs, 1.);
}

#[gpui_kit::test]
fn locking_the_volume_notifies_the_player(cx: &mut TestAppContext) {
    let player = open_player(cx);
    let settings = GaplessSettings {
        is_gapless: false,
        is_exclusive: true,
        is_bit_perfect: true,
    };

    let count = count_notifications(&player, cx, |cx| {
        player.update(cx, |player, cx| player.apply_gapless_settings(settings, cx));
    });

    assert_eq!(count, 1);
}
