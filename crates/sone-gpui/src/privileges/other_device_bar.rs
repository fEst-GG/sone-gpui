use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::clock::{format_clock, local_utc_offset_secs};
use super::other_device::{OtherDevice, OtherSession};
use crate::appearance::{DerivedTheme, TypeRole};
use crate::icon_button::{IconButton, IconTone};
use crate::playback::Player;

pub const OTHER_DEVICE_BAR_HEIGHT: f32 = 28.;

pub struct OtherDeviceBar {
    player: Entity<Player>,
    _subscriptions: [Subscription; 2],
}

impl OtherDeviceBar {
    pub fn new(player: Entity<Player>, cx: &mut Context<Self>) -> Self {
        let subscriptions = [
            cx.observe(&OtherDevice::global(cx), |_, _, cx| cx.notify()),
            cx.observe(&player, |_, _, cx| cx.notify()),
        ];
        Self {
            player,
            _subscriptions: subscriptions,
        }
    }
}

fn describe(session: &OtherSession) -> String {
    let device = session.device_name();
    match session.started_at_ms {
        Some(at_ms) => {
            let clock = format_clock(at_ms, local_utc_offset_secs(at_ms));
            format!("Playing on {device} \u{b7} since {clock}")
        }
        None => format!("Playing on {device}"),
    }
}

impl Render for OtherDeviceBar {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(session) = OtherDevice::global(cx).read(cx).session().cloned() else {
            return div().into_any_element();
        };
        let theme = *DerivedTheme::global(cx);
        let can_resume = self.player.read(cx).current_track().is_some();
        let player = self.player.clone();
        div()
            .debug_selector(|| "other-device-bar".into())
            .size_full()
            .flex()
            .items_center()
            .gap_2()
            .px_3()
            .bg(theme.accent)
            .text_color(theme.on_accent)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_size(px(12.))
                    .line_height(px(16.))
                    .font_weight(TypeRole::LabelMedium.weight())
                    .truncate()
                    .child(describe(&session)),
            )
            .when(can_resume, |this| {
                this.child(
                    div()
                        .id("other-device-play")
                        .debug_selector(|| "other-device-play".into())
                        .flex_shrink_0()
                        .px_2()
                        .rounded(px(4.))
                        .text_size(px(12.))
                        .line_height(px(20.))
                        .font_weight(TypeRole::LabelMedium.weight())
                        .cursor_pointer()
                        .hover(|style| style.bg(rgba(0x00000026)))
                        .child("Play here")
                        .on_click(move |_, _, cx| {
                            player.update(cx, |player, cx| player.resume(cx));
                            OtherDevice::global(cx).update(cx, |device, cx| device.clear(cx));
                        }),
                )
            })
            .child(
                IconButton::new("other-device-dismiss", "icons/x.svg")
                    .tone(IconTone::Custom(theme.on_accent))
                    .hover_color(theme.on_accent)
                    .icon_size(14.)
                    .size(20.)
                    .tooltip("Dismiss")
                    .on_click(|_, _, cx| {
                        OtherDevice::global(cx).update(cx, |device, cx| device.clear(cx));
                    }),
            )
            .into_any_element()
    }
}
