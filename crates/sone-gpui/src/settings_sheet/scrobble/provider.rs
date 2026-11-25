use gpui_kit::component::input::InputState;
use gpui_kit::*;

use super::rows::{
    render_connected_status, render_disconnect_button, render_error_line, render_hint,
    render_identity, render_muted, render_pill_button, render_row_frame,
};
use super::ScrobbleTab;
use crate::appearance::DerivedTheme;
use crate::menu::render_spinner;
use crate::settings::{ConnectionStep, Scrobbler};
use crate::settings_sheet::controls::TextField;

const LISTENBRAINZ_SETTINGS_URL: &str = "https://listenbrainz.org/settings/";

struct RowIds {
    glyph: &'static str,
    connect: &'static str,
    authorize: Option<&'static str>,
    disconnect: &'static str,
}

fn resolve_row_ids(scrobbler: Scrobbler) -> RowIds {
    match scrobbler {
        Scrobbler::Lastfm => RowIds {
            glyph: "icons/lastfm.svg",
            connect: "connect-lastfm",
            authorize: Some("authorize-lastfm"),
            disconnect: "disconnect-lastfm",
        },
        Scrobbler::Librefm => RowIds {
            glyph: "icons/librefm.svg",
            connect: "connect-librefm",
            authorize: Some("authorize-librefm"),
            disconnect: "disconnect-librefm",
        },
        Scrobbler::ListenBrainz => RowIds {
            glyph: "icons/listenbrainz.svg",
            connect: "connect-listenbrainz",
            authorize: None,
            disconnect: "disconnect-listenbrainz",
        },
    }
}

impl ScrobbleTab {
    pub(super) fn render_audioscrobbler_row(
        &self,
        scrobbler: Scrobbler,
        cx: &mut Context<Self>,
    ) -> Div {
        let theme = *DerivedTheme::global(cx);
        let ids = resolve_row_ids(scrobbler);
        let settings = self.settings.read(cx);
        let status = settings.scrobbler_overview().find_status(scrobbler.name());
        let is_connected = status.is_some_and(|status| status.is_connected);
        let connection = settings.scrobbler_connection(scrobbler).clone();
        let username = status.and_then(|status| status.username.clone());
        let status_line = match (&connection.step, is_connected) {
            (_, true) => render_connected_status(username.as_deref().unwrap_or_default(), &theme),
            (ConnectionStep::Waiting, false) => div()
                .flex()
                .items_center()
                .gap_2()
                .text_color(theme.text_secondary)
                .child(render_spinner("scrobble-waiting", 12., &theme))
                .child("Opening browser…"),
            _ => render_muted("Not connected", &theme),
        };
        let settings = self.settings.clone();
        let action = match (&connection.step, is_connected) {
            (_, true) => Some(
                render_disconnect_button(ids.disconnect, &theme)
                    .on_click({
                        let settings = settings.clone();
                        move |_, _, cx| {
                            settings.update(cx, |settings, cx| {
                                settings.disconnect_scrobbler(scrobbler, cx)
                            })
                        }
                    })
                    .into_any_element(),
            ),
            (ConnectionStep::Idle, false) => Some(
                render_pill_button(ids.connect, "Connect", true, false, &theme)
                    .on_click({
                        let settings = settings.clone();
                        move |_, _, cx| {
                            settings.update(cx, |settings, cx| {
                                settings.start_scrobbler_connection(scrobbler, cx)
                            })
                        }
                    })
                    .into_any_element(),
            ),
            _ => None,
        };
        let is_authorizing = matches!(
            connection.step,
            ConnectionStep::Authorized { .. } | ConnectionStep::Submitting { .. }
        );
        let is_submitting = matches!(connection.step, ConnectionStep::Submitting { .. });
        let authorize = ids
            .authorize
            .filter(|_| !is_connected && is_authorizing)
            .map(|authorize_id| {
                let button = render_pill_button(
                    authorize_id,
                    "I've authorized",
                    !is_submitting,
                    is_submitting,
                    &theme,
                );
                let button = match is_submitting {
                    true => button,
                    false => button.on_click(move |_, _, cx| {
                        settings.update(cx, |settings, cx| {
                            settings.finish_scrobbler_connection(scrobbler, cx)
                        })
                    }),
                };
                div()
                    .mt_3()
                    .flex()
                    .flex_col()
                    .items_start()
                    .gap_2()
                    .child(render_hint(
                        "Authorize in the browser, then come back and click below.",
                        &theme,
                    ))
                    .child(button)
            });
        let error = connection
            .error
            .as_deref()
            .filter(|_| !is_connected)
            .map(|error| render_error_line(error, &theme));
        render_row_frame(is_connected, &theme)
            .child(
                render_identity(ids.glyph, scrobbler.display_name(), status_line, &theme)
                    .children(action),
            )
            .children(authorize)
            .children(error)
    }

    pub(super) fn render_listenbrainz_row(
        &self,
        token_input: Option<Entity<InputState>>,
        cx: &mut Context<Self>,
    ) -> Div {
        let theme = *DerivedTheme::global(cx);
        let scrobbler = Scrobbler::ListenBrainz;
        let ids = resolve_row_ids(scrobbler);
        let settings = self.settings.read(cx);
        let status = settings.scrobbler_overview().find_status(scrobbler.name());
        let username = status.and_then(|status| status.username.clone());
        let connection = settings.scrobbler_connection(scrobbler).clone();
        let is_submitting = matches!(connection.step, ConnectionStep::Submitting { .. });
        let status_line = match &token_input {
            None => render_connected_status(username.as_deref().unwrap_or_default(), &theme),
            Some(_) => render_muted("Paste token to connect", &theme),
        };
        let settings = self.settings.clone();
        let disconnect = token_input.is_none().then(|| {
            render_disconnect_button(ids.disconnect, &theme).on_click(move |_, _, cx| {
                settings.update(cx, |settings, cx| {
                    settings.disconnect_scrobbler(scrobbler, cx)
                })
            })
        });
        let form = token_input.map(|input| {
            let has_token = !input.read(cx).value().trim().is_empty();
            let is_enabled = has_token && !is_submitting;
            let button =
                render_pill_button(ids.connect, "Connect", is_enabled, is_submitting, &theme);
            let button = match is_enabled {
                true => {
                    button.on_click(cx.listener(|this, _, _, cx| this.connect_listenbrainz(cx)))
                }
                false => button,
            };
            div()
                .mt_3()
                .flex()
                .flex_col()
                .gap_2()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap_2()
                        .child(
                            div().flex_1().child(
                                TextField::new("listenbrainz-token", &input)
                                    .text_size(13.)
                                    .disabled(is_submitting),
                            ),
                        )
                        .child(button),
                )
                .child(render_token_link(&theme))
                .children(
                    connection
                        .error
                        .as_deref()
                        .map(|error| render_error_line(error, &theme)),
                )
        });
        render_row_frame(status.is_some_and(|status| status.is_connected), &theme)
            .child(
                render_identity(ids.glyph, scrobbler.display_name(), status_line, &theme)
                    .children(disconnect),
            )
            .children(form)
    }
}

fn render_token_link(theme: &DerivedTheme) -> Div {
    let accent = theme.accent;
    div()
        .flex()
        .items_center()
        .gap(px(4.))
        .text_size(px(11.))
        .text_color(theme.text_muted)
        .child("Get your token from")
        .child(
            div()
                .id("listenbrainz-link")
                .debug_selector(|| "listenbrainz-link".into())
                .flex()
                .items_center()
                .gap(px(2.))
                .cursor_pointer()
                .text_color(accent)
                .hover(|style| style.underline())
                .on_click(|_, _, cx| cx.open_url(LISTENBRAINZ_SETTINGS_URL))
                .child("listenbrainz.org/settings")
                .child(
                    svg()
                        .path("icons/external-link.svg")
                        .size(px(10.))
                        .text_color(accent),
                ),
        )
}
