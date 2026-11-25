use std::time::{Duration, Instant};

use gpui_kit::base::Root;
use gpui_kit::{
    div, px, size, AppContext, Context, Entity, InteractiveElement, IntoElement, KeyDownEvent,
    ParentElement, Render, SharedString, Styled, TestAppContext, VisualTestContext, Window,
};

use super::{
    ActionButton, ButtonKind, Choice, ChoiceList, ChoiceStyle, ConfirmPrompt, Handler, Select,
    SelectOption, SettingGroup, SettingRow, Switch,
};
use crate::appearance::{apply_theme, DEFAULT_THEME};
use crate::settings_sheet::tests::{click, draw, press};

static CHOICES: [Choice; 2] = [
    Choice {
        key: "test-first",
        id: "first",
        label: "First",
        spec: "one",
    },
    Choice {
        key: "test-second",
        id: "second",
        label: "Second",
        spec: "two",
    },
];

#[derive(Default)]
struct Harness {
    is_on: bool,
    is_other_on: bool,
    choice: &'static str,
    picked: Option<SharedString>,
    clicks: usize,
    confirms: usize,
    cancels: usize,
    escapes: usize,
    has_prompt: bool,
}

impl Render for Harness {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let this = cx.entity();
        let toggle = {
            let this = this.clone();
            move |_: &mut Window, cx: &mut gpui_kit::App| {
                this.update(cx, |harness, cx| {
                    harness.is_on = !harness.is_on;
                    cx.notify();
                })
            }
        };
        let other = {
            let this = this.clone();
            move |_: &mut Window, cx: &mut gpui_kit::App| {
                this.update(cx, |harness, cx| {
                    harness.is_other_on = !harness.is_other_on;
                    cx.notify();
                })
            }
        };
        let select = {
            let this = this.clone();
            move |id: &'static str, _: &mut Window, cx: &mut gpui_kit::App| {
                this.update(cx, |harness, cx| {
                    harness.choice = id;
                    cx.notify();
                })
            }
        };
        let pick = {
            let this = this.clone();
            move |id: &SharedString, _: &mut Window, cx: &mut gpui_kit::App| {
                this.update(cx, |harness, cx| {
                    harness.picked = Some(id.clone());
                    cx.notify();
                })
            }
        };
        let click = {
            let this = this.clone();
            move |_: &mut Window, cx: &mut gpui_kit::App| {
                this.update(cx, |harness, _| harness.clicks += 1)
            }
        };
        let (cancel, confirm): (Handler, Handler) = {
            let (cancel_this, confirm_this) = (this.clone(), this.clone());
            (
                std::rc::Rc::new(move |_, cx| {
                    cancel_this.update(cx, |harness, cx| {
                        harness.cancels += 1;
                        harness.has_prompt = false;
                        cx.notify();
                    })
                }),
                std::rc::Rc::new(move |_, cx| {
                    confirm_this.update(cx, |harness, cx| {
                        harness.confirms += 1;
                        cx.notify();
                    })
                }),
            )
        };
        div()
            .id("harness")
            .size_full()
            .relative()
            .on_key_down(cx.listener(|harness, event: &KeyDownEvent, _, _| {
                if event.keystroke.key == "escape" {
                    harness.escapes += 1;
                }
            }))
            .child(
                div()
                    .w(px(300.))
                    .flex()
                    .flex_col()
                    .gap_4()
                    .p_4()
                    .child(Switch::new("test-switch", self.is_on).on_toggle(toggle))
                    .child(
                        Switch::new("test-disabled", self.is_other_on)
                            .disabled(true)
                            .on_toggle(other),
                    )
                    .child(ChoiceList::new(
                        "test-choices",
                        &CHOICES,
                        Some(self.choice),
                        ChoiceStyle::Tiers,
                        select,
                    ))
                    .child(
                        SettingGroup::new().child(SettingRow::new("test-row", "Pick").control(
                            Select::new(
                                "test-select",
                                vec![
                                    SelectOption {
                                        id: "a".into(),
                                        label: "Alpha".into(),
                                    },
                                    SelectOption {
                                        id: "b".into(),
                                        label: "Beta".into(),
                                    },
                                ],
                                self.picked.clone(),
                                "Choose",
                                pick,
                            ),
                        )),
                    )
                    .child(ActionButton::new(
                        "test-button",
                        "Press",
                        ButtonKind::Accent,
                        std::rc::Rc::new(click),
                    )),
            )
            .children(self.has_prompt.then(|| {
                ConfirmPrompt::new(
                    "test-prompt",
                    "Title",
                    "Message",
                    ("No", "Yes"),
                    (cancel, confirm),
                )
            }))
    }
}

fn open_harness(cx: &mut TestAppContext) -> (Entity<Harness>, &mut VisualTestContext) {
    open_harness_with(cx, false)
}

fn open_harness_with(
    cx: &mut TestAppContext,
    is_on: bool,
) -> (Entity<Harness>, &mut VisualTestContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        apply_theme(DEFAULT_THEME, cx);
    });
    let harness = cx.new(|_| Harness {
        is_on,
        choice: "first",
        ..Default::default()
    });
    let view = harness.clone();
    let (_, cx) = cx.add_window_view(|window, cx| Root::new(view, window, cx));
    cx.simulate_resize(size(px(600.), px(800.)));
    draw(cx);
    (harness, cx)
}

fn compute_knob_left(cx: &mut VisualTestContext, id: &'static str) -> f32 {
    let knob = cx.debug_bounds(id).unwrap().origin.x;
    let track = cx
        .debug_bounds(id.trim_end_matches("-knob"))
        .unwrap()
        .origin
        .x;
    f32::from(knob - track)
}

fn draw_until(cx: &mut VisualTestContext, mut is_met: impl FnMut(&mut VisualTestContext) -> bool) {
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        cx.executor().advance_clock(Duration::from_millis(30));
        draw(cx);
        if is_met(cx) {
            return;
        }
        std::thread::yield_now();
    }
    panic!("the condition was never met");
}

#[gpui_kit::test]
fn a_switch_starts_at_its_edge_and_the_knob_glides_to_the_other_one(cx: &mut TestAppContext) {
    let (harness, cx) = open_harness(cx);
    assert_eq!(compute_knob_left(cx, "test-switch-knob"), 2.);

    click(cx, "test-switch");
    assert!(harness.read_with(cx, |harness, _| harness.is_on));

    draw_until(cx, |cx| compute_knob_left(cx, "test-switch-knob") == 16.);
}

#[gpui_kit::test]
fn a_switch_that_starts_on_shows_the_knob_at_the_on_edge_at_once(cx: &mut TestAppContext) {
    let (_, cx) = open_harness_with(cx, true);

    assert_eq!(compute_knob_left(cx, "test-switch-knob"), 16.);
}

#[gpui_kit::test]
fn a_disabled_switch_ignores_clicks_and_the_tab_key(cx: &mut TestAppContext) {
    let (harness, cx) = open_harness(cx);

    click(cx, "test-disabled");
    assert!(!harness.read_with(cx, |harness, _| harness.is_other_on));

    cx.simulate_keystrokes("tab");
    press(cx, "space");
    assert!(harness.read_with(cx, |harness, _| harness.is_on));
    assert!(!harness.read_with(cx, |harness, _| harness.is_other_on));
}

#[gpui_kit::test]
fn a_switch_answers_enter_and_space(cx: &mut TestAppContext) {
    let (harness, cx) = open_harness(cx);
    cx.simulate_keystrokes("tab");

    press(cx, "enter");
    assert!(harness.read_with(cx, |harness, _| harness.is_on));
    press(cx, "space");
    assert!(!harness.read_with(cx, |harness, _| harness.is_on));
}

#[gpui_kit::test]
fn a_choice_row_selects_on_click_and_on_space(cx: &mut TestAppContext) {
    let (harness, cx) = open_harness(cx);
    assert!(cx.debug_bounds("test-first-selected").is_some());
    assert!(cx.debug_bounds("test-second-selected").is_none());

    click(cx, "test-second");
    assert_eq!(harness.read_with(cx, |harness, _| harness.choice), "second");
    assert!(cx.debug_bounds("test-second-selected").is_some());

    cx.simulate_keystrokes("shift-tab");
    press(cx, "space");
    assert_eq!(harness.read_with(cx, |harness, _| harness.choice), "first");
}

#[gpui_kit::test]
fn a_select_opens_picks_and_closes(cx: &mut TestAppContext) {
    let (harness, cx) = open_harness(cx);
    assert!(cx.debug_bounds("test-select-list").is_none());

    click(cx, "test-select");
    assert!(cx.debug_bounds("test-select-list").is_some());
    click(cx, "test-select-option-1");

    assert_eq!(
        harness.read_with(cx, |harness, _| harness.picked.clone()),
        Some("b".into())
    );
    assert!(cx.debug_bounds("test-select-list").is_none());
}

#[gpui_kit::test]
fn escape_closes_an_open_select_before_anything_behind_it(cx: &mut TestAppContext) {
    let (harness, cx) = open_harness(cx);
    click(cx, "test-select");

    cx.simulate_keystrokes("escape");
    draw(cx);
    assert!(cx.debug_bounds("test-select-list").is_none());
    assert_eq!(harness.read_with(cx, |harness, _| harness.escapes), 0);

    cx.simulate_keystrokes("escape");
    assert_eq!(harness.read_with(cx, |harness, _| harness.escapes), 1);
}

#[gpui_kit::test]
fn escape_repaints_the_closed_select_without_a_forced_draw(cx: &mut TestAppContext) {
    let (_, cx) = open_harness(cx);
    click(cx, "test-select");

    cx.simulate_keystrokes("escape");
    cx.run_until_parked();

    assert!(cx.debug_bounds("test-select-list").is_none());
}

#[gpui_kit::test]
fn clicking_the_trigger_of_an_open_select_closes_it(cx: &mut TestAppContext) {
    let (_, cx) = open_harness(cx);
    click(cx, "test-select");
    assert!(cx.debug_bounds("test-select-list").is_some());

    click(cx, "test-select");

    assert!(cx.debug_bounds("test-select-list").is_none());
}

#[gpui_kit::test]
fn a_press_outside_an_open_select_closes_it(cx: &mut TestAppContext) {
    let (_, cx) = open_harness(cx);
    click(cx, "test-select");

    cx.simulate_click(gpui_kit::point(px(550.), px(700.)), Default::default());
    draw(cx);

    assert!(cx.debug_bounds("test-select-list").is_none());
}

#[gpui_kit::test]
fn a_button_clicks_and_a_prompt_answers_each_way(cx: &mut TestAppContext) {
    let (harness, cx) = open_harness(cx);
    click(cx, "test-button");
    assert_eq!(harness.read_with(cx, |harness, _| harness.clicks), 1);

    harness.update(cx, |harness, cx| {
        harness.has_prompt = true;
        cx.notify();
    });
    draw(cx);
    click(cx, "test-prompt-panel");
    assert_eq!(harness.read_with(cx, |harness, _| harness.cancels), 0);
    click(cx, "confirm-prompt-confirm");
    assert_eq!(harness.read_with(cx, |harness, _| harness.confirms), 1);
    click(cx, "confirm-prompt-cancel");
    assert_eq!(harness.read_with(cx, |harness, _| harness.cancels), 1);
}

#[gpui_kit::test]
fn a_prompt_cancels_on_a_backdrop_click_and_on_enter_with_its_default_button(
    cx: &mut TestAppContext,
) {
    let (harness, cx) = open_harness(cx);
    harness.update(cx, |harness, cx| {
        harness.has_prompt = true;
        cx.notify();
    });
    draw(cx);

    press(cx, "enter");
    assert_eq!(harness.read_with(cx, |harness, _| harness.cancels), 1);

    harness.update(cx, |harness, cx| {
        harness.has_prompt = true;
        cx.notify();
    });
    draw(cx);
    cx.simulate_click(gpui_kit::point(px(5.), px(5.)), Default::default());
    assert_eq!(harness.read_with(cx, |harness, _| harness.cancels), 2);
}
