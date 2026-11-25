mod provider;
mod rows;
#[cfg(test)]
mod tests;

use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::*;

use super::controls::{render_section_header, SettingGroup, SettingRow, Switch};
use crate::appearance::{DerivedTheme, TypeRole};
use crate::menu::render_spinner;
use crate::settings::{AppSettings, Scrobbler, SettingsChanged};

const OVERVIEW_KEY: &str = "scrobble";

pub struct ScrobbleTab {
    settings: Entity<AppSettings>,
    is_loading: bool,
    token_input: Option<Entity<InputState>>,
    _input_subscription: Option<Subscription>,
    _subscriptions: [Subscription; 2],
}

impl ScrobbleTab {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let settings = AppSettings::global(cx);
        let subscriptions = [
            cx.observe(&settings, |_, _, cx| cx.notify()),
            cx.subscribe(&settings, |this, _, event: &SettingsChanged, _| {
                if event.keys.iter().any(|key| key == OVERVIEW_KEY) {
                    this.is_loading = false;
                }
            }),
        ];
        settings.update(cx, |settings, cx| {
            settings.reset_scrobbler_connections(cx);
            settings.refresh_scrobblers(cx)
        });
        Self {
            settings,
            is_loading: true,
            token_input: None,
            _input_subscription: None,
            _subscriptions: subscriptions,
        }
    }

    fn open_token_input(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<InputState> {
        if let Some(input) = &self.token_input {
            return input.clone();
        }
        let input = cx.new(|cx| InputState::new(window, cx).placeholder("User token"));
        self._input_subscription = Some(cx.subscribe(&input, |this, _, event, cx| {
            if matches!(event, InputEvent::PressEnter { .. }) {
                this.connect_listenbrainz(cx);
            }
            cx.notify();
        }));
        self.token_input = Some(input.clone());
        input
    }

    fn close_token_input(&mut self) {
        self.token_input = None;
        self._input_subscription = None;
    }

    fn connect_listenbrainz(&mut self, cx: &mut Context<Self>) {
        let Some(input) = &self.token_input else {
            return;
        };
        let token = input.read(cx).value();
        self.settings
            .update(cx, |settings, cx| settings.connect_listenbrainz(&token, cx));
    }
}

impl Render for ScrobbleTab {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        let settings = self.settings.clone();
        let is_reporting = settings.read(cx).get().report_plays;
        let queue_size = settings.read(cx).scrobbler_overview().queue_size;
        let is_listenbrainz_connected = settings
            .read(cx)
            .scrobbler_overview()
            .find_status(Scrobbler::ListenBrainz.name())
            .is_some_and(|status| status.is_connected);
        if is_listenbrainz_connected {
            self.close_token_input();
        }
        let token_input = (!is_listenbrainz_connected).then(|| self.open_token_input(window, cx));
        let providers = match self.is_loading {
            true => div()
                .flex()
                .justify_center()
                .py_8()
                .child(render_spinner("scrobble-loading", 24., &theme))
                .into_any_element(),
            false => SettingGroup::new()
                .inset_shadow()
                .child(self.render_audioscrobbler_row(Scrobbler::Lastfm, cx))
                .child(self.render_audioscrobbler_row(Scrobbler::Librefm, cx))
                .child(self.render_listenbrainz_row(token_input, cx))
                .into_any_element(),
        };
        div()
            .child(render_section_header("TIDAL", true, &theme))
            .child(
                SettingGroup::new().child(
                    SettingRow::new("report-plays", "Report plays to TIDAL")
                        .subtitle("Add plays to your TIDAL listening history")
                        .control(Switch::new("report-plays-switch", is_reporting).on_toggle(
                            move |_, cx| {
                                settings.update(cx, |settings, cx| {
                                    settings.set_report_plays(!settings.get().report_plays, cx)
                                })
                            },
                        )),
                ),
            )
            .child(render_section_header("Scrobbling", false, &theme))
            .child(providers)
            .children(
                (!self.is_loading && queue_size > 0).then(|| render_queue(queue_size, &theme)),
            )
    }
}

fn render_queue(queue_size: usize, theme: &DerivedTheme) -> Div {
    div()
        .debug_selector(|| "scrobble-queue".into())
        .flex()
        .items_center()
        .justify_between()
        .mt_4()
        .pt_3()
        .border_t_1()
        .border_color(theme.border_subtle)
        .child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .px_3()
                .py(px(6.))
                .rounded_full()
                .bg(theme.bg_surface)
                .border_1()
                .border_color(theme.border_subtle)
                .text_size(px(10.))
                .text_color(theme.text_secondary)
                .child("Pending scrobbles")
                .child(
                    div()
                        .px(px(6.))
                        .rounded_full()
                        .bg(theme.accent)
                        .text_size(px(9.5))
                        .font_weight(TypeRole::LabelLarge.emphasized_weight())
                        .text_color(theme.on_accent)
                        .child(queue_size.to_string()),
                ),
        )
        .child(
            div()
                .text_size(px(10.))
                .text_color(theme.text_muted)
                .child("auto-retries on reconnect"),
        )
}
