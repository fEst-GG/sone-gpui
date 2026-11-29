use gpui_kit::base::slider::{SliderEvent, SliderState};
use gpui_kit::*;
use tidal_client::settings::{MotionCharacter, MotionSettings};

use super::{render_label, SECTION_GAP};
use crate::animation::{MAX_DURATION_MS, MAX_STAGGER_PERCENT};
use crate::appearance::DerivedTheme;
use crate::settings::AppSettings;
use crate::settings_sheet::controls::{
    Choice, ChoiceList, ChoiceStyle, SettingGroup, SettingRow, SettingSlider,
};

const DURATION_STEP_MS: f32 = 25.;
const STAGGER_STEP_PERCENT: f32 = 5.;

static CHARACTERS: [Choice; 3] = [
    Choice {
        key: "motion-character-calm",
        id: "calm",
        label: "Calm",
        spec: "Smooth curves that settle without overshoot.",
    },
    Choice {
        key: "motion-character-springy",
        id: "springy",
        label: "Springy",
        spec: "Panels overshoot slightly as they arrive.",
    },
    Choice {
        key: "motion-character-snappy",
        id: "snappy",
        label: "Snappy",
        spec: "Sharper curves that arrive sooner.",
    },
];

fn format_character_id(character: MotionCharacter) -> &'static str {
    match character {
        MotionCharacter::Calm => "calm",
        MotionCharacter::Springy => "springy",
        MotionCharacter::Snappy => "snappy",
    }
}

fn parse_character(id: &str) -> Option<MotionCharacter> {
    match id {
        "calm" => Some(MotionCharacter::Calm),
        "springy" => Some(MotionCharacter::Springy),
        "snappy" => Some(MotionCharacter::Snappy),
        _ => None,
    }
}

pub struct MotionSection {
    settings: Entity<AppSettings>,
    duration_slider: Entity<SliderState>,
    stagger_slider: Entity<SliderState>,
    needs_resync: bool,
    _subscriptions: [Subscription; 3],
}

fn new_slider(max: u32, step: f32, value: u32) -> SliderState {
    SliderState::new()
        .min(0.)
        .max(max as f32)
        .step(step)
        .default_value(value.min(max) as f32)
}

impl MotionSection {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let settings = AppSettings::global(cx);
        let motion = settings.read(cx).get().motion;
        let duration_slider =
            cx.new(|_| new_slider(MAX_DURATION_MS, DURATION_STEP_MS, motion.duration_ms));
        let stagger_slider = cx.new(|_| {
            new_slider(
                MAX_STAGGER_PERCENT,
                STAGGER_STEP_PERCENT,
                motion.stagger_percent,
            )
        });
        let subscriptions = [
            cx.subscribe(&duration_slider, |this, _, event: &SliderEvent, cx| {
                if let SliderEvent::Release(value) = event {
                    let duration_ms = value.end().round() as u32;
                    this.save(move |motion| motion.duration_ms = duration_ms, cx);
                }
                cx.notify();
            }),
            cx.subscribe(&stagger_slider, |this, _, event: &SliderEvent, cx| {
                if let SliderEvent::Release(value) = event {
                    let stagger_percent = value.end().round() as u32;
                    this.save(move |motion| motion.stagger_percent = stagger_percent, cx);
                }
                cx.notify();
            }),
            cx.observe(&settings, |_, _, cx| cx.notify()),
        ];
        Self {
            settings,
            duration_slider,
            stagger_slider,
            needs_resync: false,
            _subscriptions: subscriptions,
        }
    }

    fn save(
        &self,
        edit: impl FnOnce(&mut MotionSettings) + Send + 'static,
        cx: &mut Context<Self>,
    ) {
        let section = cx.entity().downgrade();
        let on_failure = move |cx: &mut App| {
            section
                .update(cx, |this, cx| {
                    this.needs_resync = true;
                    cx.notify();
                })
                .ok();
        };
        self.settings.update(cx, |settings, cx| {
            settings.edit_motion(edit, on_failure, cx)
        });
    }

    fn resync(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.needs_resync = false;
        let motion = self.settings.read(cx).get().motion;
        for (slider, value) in [
            (
                &self.duration_slider,
                motion.duration_ms.min(MAX_DURATION_MS),
            ),
            (
                &self.stagger_slider,
                motion.stagger_percent.min(MAX_STAGGER_PERCENT),
            ),
        ] {
            slider.update(cx, |slider, cx| slider.set_value(value as f32, window, cx));
        }
    }
}

impl Render for MotionSection {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.needs_resync {
            self.resync(window, cx);
        }
        let theme = *DerivedTheme::global(cx);
        let character = self.settings.read(cx).get().motion.character;
        let duration_ms = self.duration_slider.read(cx).value().end().round();
        let stagger_percent = self.stagger_slider.read(cx).value().end().round();
        let duration_subtitle = match cx.reduce_motion() {
            true => "Off while the system asks for reduced motion",
            false => "How long every animation takes; 0 ms turns them off",
        };
        let settings = self.settings.clone();
        div()
            .mt(px(SECTION_GAP))
            .child(render_label("Motion", &theme))
            .child(
                SettingGroup::new()
                    .child(
                        SettingRow::new("motion-duration", "Duration")
                            .subtitle(duration_subtitle)
                            .control(SettingSlider::new(
                                "motion-duration-slider",
                                &self.duration_slider,
                                "Animation duration",
                                format!("{duration_ms} ms"),
                            )),
                    )
                    .child(
                        SettingRow::new("motion-stagger", "Stagger")
                            .subtitle("Delay between the parts of a layout change")
                            .control(SettingSlider::new(
                                "motion-stagger-slider",
                                &self.stagger_slider,
                                "Animation stagger",
                                format!("{stagger_percent}%"),
                            )),
                    ),
            )
            .child(div().mt(px(11.)).child(ChoiceList::new(
                "motion-character",
                &CHARACTERS,
                Some(format_character_id(character)),
                ChoiceStyle::Modes,
                move |id, _, cx| {
                    let Some(character) = parse_character(id) else {
                        return;
                    };
                    settings.update(cx, |settings, cx| {
                        settings.edit_motion(move |motion| motion.character = character, |_| {}, cx)
                    })
                },
            )))
    }
}
