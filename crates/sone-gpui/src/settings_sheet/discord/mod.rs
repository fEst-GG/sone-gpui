mod preview;
mod sample;
mod snap;
#[cfg(test)]
mod tests;

use std::time::Duration;

use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::*;

use super::controls::{render_section_header, SettingRow, Switch, TextField};
use crate::appearance::{DerivedTheme, TypeRole};
use crate::header::DisplayName;
use crate::playback::Player;
use crate::settings::AppSettings;
use preview::{render_label, render_profile_card, render_server_row};
use sample::Sample;

const SAVE_DELAY: Duration = Duration::from_millis(500);
const PLACEHOLDER: &str = "{track} by {artist} on {album}";
const TAGS: [(&str, &str); 3] = [
    ("discord-tag-track", "{track}"),
    ("discord-tag-artist", "{artist}"),
    ("discord-tag-album", "{album}"),
];

pub struct DiscordTab {
    player: Entity<Player>,
    settings: Entity<AppSettings>,
    is_snap: bool,
    is_copied: bool,
    input: Option<Entity<InputState>>,
    is_save_pending: bool,
    _copy_task: Option<Task<()>>,
    _save_task: Option<Task<()>>,
    _input_subscription: Option<Subscription>,
    _subscriptions: [Subscription; 3],
}

impl DiscordTab {
    pub fn new(player: Entity<Player>, is_snap: bool, cx: &mut Context<Self>) -> Self {
        let settings = AppSettings::global(cx);
        let subscriptions = [
            cx.observe(&settings, |_, _, cx| cx.notify()),
            cx.observe(&player, |_, _, cx| cx.notify()),
            cx.on_release(|this, cx| this.flush_save(cx)),
        ];
        Self {
            player,
            settings,
            is_snap,
            is_copied: false,
            input: None,
            is_save_pending: false,
            _copy_task: None,
            _save_task: None,
            _input_subscription: None,
            _subscriptions: subscriptions,
        }
    }

    fn open_input(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Entity<InputState> {
        if let Some(input) = &self.input {
            return input.clone();
        }
        let text = self.settings.read(cx).get().discord_status_text.clone();
        let input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder(PLACEHOLDER)
                .default_value(text)
        });
        self._input_subscription = Some(cx.subscribe(&input, |this, _, event, cx| {
            if matches!(event, InputEvent::Change) {
                this.schedule_save(cx);
            }
            cx.notify();
        }));
        self.input = Some(input.clone());
        input
    }

    fn close_input(&mut self, cx: &mut App) {
        self.flush_save(cx);
        self.input = None;
        self._input_subscription = None;
        self._save_task = None;
    }

    fn schedule_save(&mut self, cx: &mut Context<Self>) {
        self.is_save_pending = true;
        self._save_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(SAVE_DELAY).await;
            this.update(cx, |this, cx| this.flush_save(cx)).ok();
        }));
    }

    fn flush_save(&mut self, cx: &mut App) {
        if !self.is_save_pending {
            return;
        }
        self.is_save_pending = false;
        let Some(input) = &self.input else {
            return;
        };
        let text = input.read(cx).value();
        self.settings.update(cx, |settings, cx| {
            settings.set_discord_status_text(&text, cx)
        });
    }

    fn insert_tag(&mut self, tag: &'static str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(input) = &self.input else {
            return;
        };
        input.update(cx, |input, cx| {
            input.focus(window, cx);
            input.insert(tag, window, cx);
        });
        self.schedule_save(cx);
        cx.notify();
    }

    fn render_tags(&self, theme: &DerivedTheme, cx: &mut Context<Self>) -> Div {
        let accent = theme.accent;
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(7.))
            .pt(px(6.))
            .child(
                div()
                    .text_size(px(11.))
                    .text_color(theme.text_muted)
                    .child("Customize with tags:"),
            )
            .children(TAGS.map(|(id, tag)| {
                div()
                    .id(id)
                    .debug_selector(move || id.to_string())
                    .px_2()
                    .py(px(3.))
                    .rounded(px(7.))
                    .border_1()
                    .border_color(accent.alpha(0.3))
                    .bg(accent.alpha(0.1))
                    .font_family(crate::signal_path::MONO)
                    .text_size(px(11.))
                    .font_weight(TypeRole::LabelLarge.emphasized_weight())
                    .text_color(accent)
                    .cursor_pointer()
                    .hover(move |style| style.bg(accent.alpha(0.2)))
                    .on_click(
                        cx.listener(move |this, _, window, cx| this.insert_tag(tag, window, cx)),
                    )
                    .child(tag)
            }))
    }

    fn render_customization(
        &mut self,
        input: &Entity<InputState>,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> Div {
        let sample = Sample::from_player(self.player.read(cx));
        let status = sample.fill(&input.read(cx).value());
        div()
            .px_4()
            .pt(px(14.))
            .pb_3()
            .border_t_1()
            .border_color(theme.border_subtle)
            .flex()
            .flex_col()
            .gap(px(6.))
            .child(
                div()
                    .text_size(px(11.))
                    .text_color(theme.text_muted)
                    .child("Status text"),
            )
            .child(TextField::new("discord-status-text", input))
            .child(self.render_tags(theme, cx))
            .child(render_label("In a server", theme))
            .child(render_server_row(DisplayName::read(cx), &status, theme))
            .child(render_label("On your profile", theme))
            .child(render_profile_card(&sample, &status, theme))
    }
}

impl Render for DiscordTab {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        let is_enabled = self.settings.read(cx).get().discord_rpc;
        let settings = self.settings.clone();
        let customization = match is_enabled {
            true => {
                let input = self.open_input(window, cx);
                Some(self.render_customization(&input, &theme, cx))
            }
            false => {
                self.close_input(cx);
                None
            }
        };
        div()
            .child(render_section_header("Discord", true, &theme))
            .child(
                SettingRow::new("discord-rpc", "Discord Rich Presence")
                    .subtitle("Show what you're listening to on Discord")
                    .control(Switch::new("discord-rpc-switch", is_enabled).on_toggle(
                        move |_, cx| {
                            settings.update(cx, |settings, cx| {
                                settings.set_discord_rpc(!settings.get().discord_rpc, cx)
                            })
                        },
                    )),
            )
            .children(self.is_snap.then(|| self.render_snap_notice(&theme, cx)))
            .children(customization)
    }
}
