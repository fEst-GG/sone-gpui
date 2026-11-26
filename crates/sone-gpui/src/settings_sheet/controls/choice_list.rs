use std::rc::Rc;

use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use crate::appearance::{is_ring_visible, render_focus_ring, use_focus_handle};
use crate::appearance::{render_tracked_line, DerivedTheme, TypeRole};

const RADIO_SIZE: f32 = 18.;
const DOT_SIZE: f32 = 8.;
const ACCENT_STRIP: f32 = 2.;
const SELECTED_TINT: f32 = 0.11;
const SELECTED_FADE_STOP: f32 = 0.72;

pub struct Choice {
    pub key: &'static str,
    pub id: &'static str,
    pub label: &'static str,
    pub spec: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChoiceStyle {
    Tiers,
    Modes,
}

type SelectHandler = Rc<dyn Fn(&'static str, &mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct ChoiceList {
    prefix: &'static str,
    choices: &'static [Choice],
    selected: Option<&'static str>,
    style: ChoiceStyle,
    on_select: SelectHandler,
}

impl ChoiceList {
    pub fn new(
        prefix: &'static str,
        choices: &'static [Choice],
        selected: Option<&'static str>,
        style: ChoiceStyle,
        on_select: impl Fn(&'static str, &mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            prefix,
            choices,
            selected,
            style,
            on_select: Rc::new(on_select),
        }
    }
}

#[derive(IntoElement)]
struct ChoiceRow {
    id: &'static str,
    choice: &'static Choice,
    is_first: bool,
    is_selected: bool,
    style: ChoiceStyle,
    on_select: SelectHandler,
}

impl RenderOnce for ChoiceRow {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        let id = self.id;
        let focus_handle = use_focus_handle(id, "focus", window, cx);
        let is_ringed = is_ring_visible(&focus_handle, window);
        let (choice, on_select) = (self.choice, self.on_select);
        let hover_bg = theme.hl_faint;
        let label = match self.style {
            ChoiceStyle::Tiers => {
                render_tracked_line(&choice.label.to_uppercase(), 12.5, 0.064).into_any_element()
            }
            ChoiceStyle::Modes => div()
                .text_size(px(13.5))
                .child(choice.label)
                .into_any_element(),
        };
        div()
            .id(id)
            .debug_selector(move || id.to_string())
            .relative()
            .w_full()
            .flex()
            .items_center()
            .gap_4()
            .px_5()
            .py(px(10.))
            .track_focus(&focus_handle)
            .when(!self.is_first, |this| {
                this.border_t_1().border_color(theme.border_subtle)
            })
            .when(!self.is_selected, |this| {
                this.hover(move |style| style.bg(hover_bg))
            })
            .when(self.is_selected, |this| {
                this.bg(linear_gradient(
                    90.,
                    linear_color_stop(theme.accent.alpha(SELECTED_TINT), 0.),
                    linear_color_stop(theme.accent.alpha(0.), SELECTED_FADE_STOP),
                ))
                .child(
                    div()
                        .debug_selector(move || format!("{id}-selected"))
                        .absolute()
                        .top_0()
                        .bottom_0()
                        .left_0()
                        .w(px(ACCENT_STRIP))
                        .bg(theme.accent),
                )
            })
            .child(render_radio(self.is_selected, &theme))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .font_weight(TypeRole::LabelLarge.emphasized_weight())
                            .text_color(match self.is_selected {
                                true => theme.accent,
                                false => theme.text_primary,
                            })
                            .child(label),
                    )
                    .child(
                        div()
                            .mt(px(2.))
                            .text_size(px(11.5))
                            .font_weight(TypeRole::BodyMedium.weight())
                            .text_color(theme.text_muted)
                            .child(choice.spec),
                    ),
            )
            .when(is_ringed, |this| {
                this.child(render_focus_ring(0., 0., &theme))
            })
            .on_click(move |_, window, cx| on_select(choice.id, window, cx))
    }
}

fn render_radio(is_selected: bool, theme: &DerivedTheme) -> Div {
    div()
        .size(px(RADIO_SIZE))
        .flex_shrink_0()
        .rounded_full()
        .border_2()
        .border_color(match is_selected {
            true => theme.accent,
            false => theme.text_faint,
        })
        .flex()
        .items_center()
        .justify_center()
        .when(is_selected, |this| {
            this.child(div().size(px(DOT_SIZE)).rounded_full().bg(theme.accent))
        })
}

impl RenderOnce for ChoiceList {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        let radius = match self.style {
            ChoiceStyle::Tiers => 15.,
            ChoiceStyle::Modes => 14.,
        };
        let (prefix, selected, style) = (self.prefix, self.selected, self.style);
        div()
            .debug_selector(move || format!("{prefix}-list"))
            .rounded(px(radius))
            .bg(theme.bg_surface)
            .border_1()
            .border_color(theme.border_subtle)
            .overflow_hidden()
            .children(
                self.choices
                    .iter()
                    .enumerate()
                    .map(|(index, choice)| ChoiceRow {
                        id: choice.key,
                        choice,
                        is_first: index == 0,
                        is_selected: selected == Some(choice.id),
                        style,
                        on_select: self.on_select.clone(),
                    }),
            )
    }
}
