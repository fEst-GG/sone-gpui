use gpui_kit::component::input::InputState;
use gpui_kit::*;
use sone_net::ProxySettings;

use super::NetworkTab;

#[derive(Debug, Clone, Copy)]
pub(super) enum Field {
    Host,
    Port,
    Username,
    Password,
}

impl Field {
    pub(super) fn parse_port(text: &str, current: u16) -> u16 {
        let digits: String = text.chars().filter(char::is_ascii_digit).collect();
        match digits.as_str() {
            "" => 0,
            digits => digits.parse().unwrap_or(current),
        }
    }

    pub(super) fn format_port(port: u16) -> String {
        match port {
            0 => String::new(),
            port => port.to_string(),
        }
    }
}

#[derive(Clone)]
pub(super) struct Fields {
    pub(super) host: Entity<InputState>,
    pub(super) port: Entity<InputState>,
    pub(super) username: Entity<InputState>,
    pub(super) password: Entity<InputState>,
}

impl Fields {
    pub(super) fn new(
        proxy: &ProxySettings,
        window: &mut Window,
        cx: &mut Context<NetworkTab>,
    ) -> Self {
        let host = proxy.host.clone();
        let port = Field::format_port(proxy.port);
        let username = proxy.username.clone().unwrap_or_default();
        let password = proxy.password.clone().unwrap_or_default();
        Self {
            host: cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder("host")
                    .default_value(host)
            }),
            port: cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder("port")
                    .default_value(port)
            }),
            username: cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder("Username")
                    .default_value(username)
            }),
            password: cx.new(|cx| {
                InputState::new(window, cx)
                    .placeholder("Password")
                    .masked(true)
                    .default_value(password)
            }),
        }
    }

    pub(super) fn inputs(&self) -> [(Field, Entity<InputState>); 4] {
        [
            (Field::Host, self.host.clone()),
            (Field::Port, self.port.clone()),
            (Field::Username, self.username.clone()),
            (Field::Password, self.password.clone()),
        ]
    }
}
