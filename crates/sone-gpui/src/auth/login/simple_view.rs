use std::time::Duration;

use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::view::{render_error, render_primary_button, render_status_row};
use super::{Login, Step, View};
use crate::animation::{Curve, Motion, Transition};
use crate::appearance::{blend_colors, DerivedTheme, TypeRole};

const TAB_DURATION: Duration = Duration::from_millis(300);
const TABS_WIDTH: f32 = 260.;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum SimpleTab {
    Pkce,
    LoginCode,
}

impl SimpleTab {
    fn position(self) -> f32 {
        match self {
            SimpleTab::Pkce => 0.,
            SimpleTab::LoginCode => 1.,
        }
    }
}

pub(super) struct SimpleTabs {
    has_pkce: bool,
    selected: SimpleTab,
    position: Transition,
}

impl SimpleTabs {
    pub(super) fn new(has_pkce: bool) -> Self {
        let selected = match has_pkce {
            true => SimpleTab::Pkce,
            false => SimpleTab::LoginCode,
        };
        Self {
            has_pkce,
            selected,
            position: Transition::new(selected.position(), TAB_DURATION, Curve::Decelerate),
        }
    }
}

impl Login {
    fn show_simple_tab(&mut self, tab: SimpleTab, cx: &mut Context<Self>) {
        self.simple_tabs.selected = tab;
        self.simple_tabs.position.retarget(
            tab.position(),
            Motion::read(cx),
            cx.background_executor().now(),
        );
        self.error = None;
        self.has_credential_error = false;
        cx.notify();
    }

    pub(super) fn render_simple(
        &self,
        theme: &DerivedTheme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        div()
            .child(
                div()
                    .mb_6()
                    .text_size(px(18.))
                    .line_height(px(28.))
                    .font_weight(TypeRole::BodyLarge.weight())
                    .text_color(theme.text_muted)
                    .child("Connect your TIDAL account"),
            )
            .when(self.simple_tabs.has_pkce, |this| {
                this.child(self.render_simple_tabs(theme, window, cx))
            })
            .when_some(self.error.clone(), |this, error| {
                this.child(render_error(error, true, self.has_credential_error, cx))
            })
            .child(match self.step {
                Step::CodeRequest => {
                    render_status_row("Starting device authorization...", px(24.), theme).py_6()
                }
                _ => self.render_simple_method(theme, cx),
            })
            .child(
                div()
                    .mt(px(28.))
                    .pt_4()
                    .border_t_1()
                    .border_color(theme.border_subtle.alpha(0.4))
                    .child(
                        div()
                            .id("login-custom-credentials")
                            .debug_selector(|| "login-custom-credentials".into())
                            .flex()
                            .items_center()
                            .justify_center()
                            .gap(px(4.))
                            .text_size(px(12.))
                            .text_color(theme.text_faint)
                            .hover(|style| style.text_color(theme.text_muted))
                            .cursor_pointer()
                            .on_click(
                                cx.listener(|this, _, _, cx| this.show_view(View::Advanced, cx)),
                            )
                            .child("Use custom credentials")
                            .child(
                                svg()
                                    .path("icons/chevron-right.svg")
                                    .size(px(13.))
                                    .text_color(theme.text_faint),
                            ),
                    ),
            )
    }

    fn render_simple_tabs(
        &self,
        theme: &DerivedTheme,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let now = cx.background_executor().now();
        if self.simple_tabs.position.is_running(now) {
            window.request_animation_frame();
        }
        let position = self.simple_tabs.position.value(now);
        let render_tab = |id: &'static str, label: &'static str, tab: SimpleTab| {
            let distance = (position - tab.position()).abs();
            let is_selected = self.simple_tabs.selected == tab;
            let hover_color = theme.text_primary;
            div()
                .id(id)
                .debug_selector(move || id.to_string())
                .flex_1()
                .py_2()
                .rounded_full()
                .cursor_pointer()
                .text_size(px(13.))
                .line_height(px(19.5))
                .font_weight(TypeRole::LabelLarge.weight())
                .text_color(blend_colors(theme.on_accent, theme.text_muted, distance))
                .when(!is_selected, |this| {
                    this.hover(|style| style.text_color(hover_color))
                })
                .on_click(cx.listener(move |this, _, _, cx| this.show_simple_tab(tab, cx)))
                .child(label)
        };
        div().mb_6().flex().justify_center().child(
            div()
                .relative()
                .flex()
                .w(px(TABS_WIDTH))
                .p_1()
                .rounded_full()
                .border_1()
                .border_color(theme.border_subtle)
                .bg(theme.bg_overlay)
                .child(
                    div().absolute().inset_0().p_1().child(
                        div()
                            .relative()
                            .left(relative(position * 0.5))
                            .w(relative(0.5))
                            .h_full()
                            .rounded_full()
                            .bg(theme.accent)
                            .shadow_sm(),
                    ),
                )
                .child(render_tab("login-tab-pkce", "PKCE", SimpleTab::Pkce))
                .child(render_tab(
                    "login-tab-code",
                    "Login Code",
                    SimpleTab::LoginCode,
                )),
        )
    }

    fn render_simple_method(&self, theme: &DerivedTheme, cx: &mut Context<Self>) -> Div {
        let (description, button) = match self.simple_tabs.selected {
            SimpleTab::Pkce => (
                "Recommended. Unlocks Hi-Res / MAX quality up to 24-bit/192\u{a0}kHz.",
                render_primary_button("sign-in-with-tidal", "Sign in with TIDAL", theme).on_click(
                    cx.listener(|this, _, window, cx| this.start_embedded_pkce(window, cx)),
                ),
            ),
            SimpleTab::LoginCode => (
                "Get a 6-character code and enter it on link.tidal.com.",
                render_primary_button("get-login-code", "Get Login Code", theme)
                    .on_click(cx.listener(|this, _, _, cx| this.start_embedded_login_code(cx))),
            ),
        };
        div()
            .flex()
            .flex_col()
            .items_center()
            .child(
                div()
                    .mb_5()
                    .text_size(px(12.))
                    .line_height(px(16.))
                    .font_weight(TypeRole::BodySmall.weight())
                    .text_color(theme.text_faint)
                    .child(description),
            )
            .child(button)
            .child(div().mt_3().h(px(18.)))
    }
}
