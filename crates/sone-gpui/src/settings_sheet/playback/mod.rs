mod content;
mod output;
#[cfg(test)]
mod output_tests;
mod rows;
#[cfg(test)]
mod tests;

use gpui_kit::*;
use sone_audio::audio::AudioDevice;

use super::controls::{
    render_description, render_section_header, Choice, ChoiceList, ChoiceStyle, ConfirmPrompt,
    Handler,
};
use crate::appearance::DerivedTheme;
use crate::playback::Player;
use crate::settings::AppSettings;
use content::ContentKind;

static TIERS: [Choice; 3] = [
    Choice {
        key: "quality-high",
        id: "HIGH",
        label: "High",
        spec: "AAC · up to 320 kbps",
    },
    Choice {
        key: "quality-lossless",
        id: "LOSSLESS",
        label: "Lossless",
        spec: "FLAC · 16-bit / 44.1 kHz",
    },
    Choice {
        key: "quality-hi-res",
        id: "HI_RES_LOSSLESS",
        label: "Hi-Res Lossless",
        spec: "FLAC · up to 24-bit / 192 kHz",
    },
];

enum DeviceListing {
    NotRequested,
    Loading,
    Ready(Vec<AudioDevice>),
    Failed(String),
}

pub struct PlaybackTab {
    player: Entity<Player>,
    settings: Entity<AppSettings>,
    pending_off: Option<ContentKind>,
    devices: DeviceListing,
    _listing_task: Option<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

impl PlaybackTab {
    pub fn new(player: Entity<Player>, cx: &mut Context<Self>) -> Self {
        let settings = AppSettings::global(cx);
        let subscriptions = vec![
            cx.observe(&settings, |this, _, cx| {
                this.request_devices(cx);
                cx.notify();
            }),
            cx.observe(&player, |_, _, cx| cx.notify()),
        ];
        let mut tab = Self {
            player,
            settings,
            pending_off: None,
            devices: DeviceListing::NotRequested,
            _listing_task: None,
            _subscriptions: subscriptions,
        };
        tab.request_devices(cx);
        tab
    }

    fn request_devices(&mut self, cx: &mut Context<Self>) {
        let is_exclusive = self.settings.read(cx).get().exclusive_mode;
        if !is_exclusive {
            self.devices = DeviceListing::NotRequested;
            self._listing_task = None;
            return;
        }
        if !matches!(self.devices, DeviceListing::NotRequested) {
            return;
        }
        self.devices = DeviceListing::Loading;
        let listing = self
            .settings
            .update(cx, |settings, cx| settings.list_output_devices(cx));
        self._listing_task = Some(cx.spawn(async move |this, cx| {
            let result = listing.await;
            this.update(cx, |this, cx| {
                this.devices = match result {
                    Ok(devices) => DeviceListing::Ready(devices),
                    Err(message) => DeviceListing::Failed(message),
                };
                cx.notify();
            })
            .ok();
        }));
    }

    fn make_handler(
        tab: &Entity<Self>,
        action: impl Fn(&mut Self, &mut Context<Self>) + 'static,
    ) -> Handler {
        let tab = tab.clone();
        std::rc::Rc::new(move |_, cx| tab.update(cx, |this, cx| action(this, cx)))
    }

    pub fn render_prompt(&self, tab: &Entity<Self>) -> Option<ConfirmPrompt> {
        let kind = self.pending_off?;
        let confirm = kind;
        Some(ConfirmPrompt::new(
            "content-off",
            format!("Turn off {} content?", kind.label()),
            "Turning this off clears your current queue.",
            ("Not now", "Yes, turn off"),
            (
                Self::make_handler(tab, |this, cx| {
                    this.pending_off = None;
                    cx.notify();
                }),
                Self::make_handler(tab, move |this, cx| this.apply_off(confirm, cx)),
            ),
        ))
    }
}

impl Render for PlaybackTab {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        let tab = cx.entity();
        let selected_tier = self.settings.read(cx).get().max_quality.clone();
        let settings = self.settings.clone();
        let tiers = ChoiceList::new(
            "quality",
            &TIERS,
            TIERS
                .iter()
                .map(|tier| tier.id)
                .find(|id| *id == selected_tier),
            ChoiceStyle::Tiers,
            move |tier, _, cx| {
                settings.update(cx, |settings, cx| {
                    if let Err(message) = settings.set_max_quality(tier, cx) {
                        log::warn!("[settings] {message}");
                    }
                })
            },
        );
        div()
            .child(render_section_header("Audio quality", true, &theme))
            .child(tiers)
            .child(render_description(
                "Caps the quality requested from Tidal. Playback steps down automatically when \
                 a track isn't available at this tier.",
                &theme,
            ))
            .child(render_section_header("Playback", false, &theme))
            .child(self.render_playback_group(&tab, cx))
            .child(render_section_header("Output", false, &theme))
            .child(self.render_output_group(&tab, cx))
    }
}
