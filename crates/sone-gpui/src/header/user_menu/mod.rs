use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use sone_audio::audio::AudioDevice;

use crate::appearance::{render_popover, DerivedTheme, TypeRole};
use crate::artwork::{ImageKind, TidalImage};
use crate::navigation::{AppView, ViewSelected};
use crate::pages::json::JsonExt;
use crate::pages::loading::request;
use crate::pages::measure::MeasuredBounds;
use crate::pages::{api, profile_art};
use crate::popup_menu::{render_menu_divider, render_menu_panel, MenuRow, RowTone};

const MENU_WIDTH: f32 = 288.;
const DEFAULT_NAME: &str = "TIDAL User";

pub struct DisplayName(pub Option<SharedString>);

impl Global for DisplayName {}

impl DisplayName {
    pub fn read(cx: &App) -> SharedString {
        cx.try_global::<Self>()
            .and_then(|name| name.0.clone())
            .unwrap_or_else(|| DEFAULT_NAME.into())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuEntry {
    Settings,
    TvMode,
    Shortcuts,
    About,
}

impl MenuEntry {
    pub fn label(self) -> &'static str {
        match self {
            MenuEntry::Settings => "Settings",
            MenuEntry::TvMode => "TV mode",
            MenuEntry::Shortcuts => "Shortcuts",
            MenuEntry::About => "About",
        }
    }

    fn icon(self) -> &'static str {
        match self {
            MenuEntry::Settings => "icons/settings.svg",
            MenuEntry::TvMode => "icons/tv.svg",
            MenuEntry::Shortcuts => "icons/keyboard.svg",
            MenuEntry::About => "icons/info.svg",
        }
    }
}

pub struct EntryOpened(pub MenuEntry);

pub struct LogOutRequested;

pub struct UserMenu {
    is_open: bool,
    button_bounds: MeasuredBounds,
    name: SharedString,
    avatar: Option<SharedString>,
    devices: Vec<AudioDevice>,
    is_listing_requested: bool,
    _listing_task: Option<Task<()>>,
    _settings_subscription: Option<Subscription>,
    _tasks: Vec<Task<()>>,
}

impl EventEmitter<ViewSelected> for UserMenu {}
impl EventEmitter<EntryOpened> for UserMenu {}
impl EventEmitter<LogOutRequested> for UserMenu {}

impl UserMenu {
    pub fn new() -> Self {
        Self {
            is_open: false,
            button_bounds: MeasuredBounds::default(),
            name: DEFAULT_NAME.into(),
            avatar: None,
            devices: Vec::new(),
            is_listing_requested: false,
            _listing_task: None,
            _settings_subscription: None,
            _tasks: Vec::new(),
        }
    }

    pub fn load_user(&mut self, user_id: u64, cx: &mut Context<Self>) {
        let name = request(
            cx,
            move |client| api::fetch_user_name(client, user_id),
            |this, result, cx| {
                let name = result.ok().and_then(|pair| {
                    pair.get(0)
                        .and_then(|name| name.as_str())
                        .filter(|name| !name.is_empty())
                        .map(str::to_string)
                });
                if let Some(name) = name {
                    this.name = name.into();
                    cx.set_global(DisplayName(Some(this.name.clone())));
                    cx.notify();
                }
            },
        );
        let avatar = request(
            cx,
            move |client| api::fetch_profile(client, user_id),
            |this, result, cx| {
                if let Ok(profile) = result {
                    this.avatar =
                        profile_art::pick_avatar_href(profile.list("pictureFiles")).map(Into::into);
                    cx.notify();
                }
            },
        );
        self._tasks.push(name);
        self._tasks.push(avatar);
    }

    pub fn close(&mut self, cx: &mut Context<Self>) {
        if self.is_open {
            self.is_open = false;
            cx.notify();
        }
    }

    fn render_avatar(&self, size: f32, theme: &DerivedTheme) -> Div {
        div()
            .size(px(size))
            .flex_shrink_0()
            .rounded_full()
            .overflow_hidden()
            .bg(theme.bg_button)
            .child(TidalImage::new(self.avatar.clone(), ImageKind::Artist).circle())
    }

    fn render_entry(&self, entry: MenuEntry, cx: &mut Context<Self>) -> MenuRow {
        MenuRow::new(entry.label(), entry.label())
            .selector(format!("user-menu-{}", entry.label()))
            .icon(entry.icon())
            .on_click(cx.listener(move |this, _, _, cx| {
                this.is_open = false;
                cx.emit(EntryOpened(entry));
                cx.notify();
            }))
    }

    fn render_menu(&self, theme: &DerivedTheme, cx: &mut Context<Self>) -> impl IntoElement {
        let hover_bg = theme.hl_faint;
        render_menu_panel(theme)
            .id("user-menu")
            .on_mouse_down_out(cx.listener(|this, event: &MouseDownEvent, _, cx| {
                if this.is_open && !this.button_bounds.contains(&event.position) {
                    this.is_open = false;
                    cx.notify();
                }
            }))
            .w(px(MENU_WIDTH))
            .py_1()
            .child(
                div()
                    .id("user-menu-profile")
                    .debug_selector(|| "user-menu-profile".to_string())
                    .w_full()
                    .px_4()
                    .py_3()
                    .flex()
                    .items_center()
                    .gap_3()
                    .border_b_1()
                    .border_color(theme.border_subtle)
                    .cursor_pointer()
                    .hover(move |style| style.bg(hover_bg))
                    .child(self.render_avatar(36., theme))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(px(13.))
                            .font_weight(TypeRole::LabelLarge.weight())
                            .text_color(theme.text_primary)
                            .truncate()
                            .child(self.name.clone()),
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.is_open = false;
                        cx.emit(ViewSelected(AppView::Profile));
                        cx.notify();
                    })),
            )
            .children(self.render_output_rows(cx))
            .child(render_menu_divider(theme))
            .child(self.render_entry(MenuEntry::Settings, cx))
            .child(self.render_entry(MenuEntry::TvMode, cx))
            .child(render_menu_divider(theme))
            .child(self.render_entry(MenuEntry::Shortcuts, cx))
            .child(render_menu_divider(theme))
            .child(self.render_entry(MenuEntry::About, cx))
            .child(render_menu_divider(theme))
            .child(
                MenuRow::new("user-menu-logout", "Log out")
                    .selector("user-menu-logout")
                    .icon("icons/log-out.svg")
                    .tone(RowTone::Danger)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.is_open = false;
                        cx.emit(LogOutRequested);
                        cx.notify();
                    })),
            )
    }
}

impl Render for UserMenu {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.is_open {
            self.sync_output(cx);
        }
        let theme = *DerivedTheme::global(cx);
        let hover_bg = theme.bg_button_hover;
        div()
            .relative()
            .child(
                div()
                    .id("user-menu-button")
                    .debug_selector(|| "user-menu-button".to_string())
                    .relative()
                    .child(self.button_bounds.probe())
                    .size(px(32.))
                    .rounded_full()
                    .overflow_hidden()
                    .cursor_pointer()
                    .bg(theme.bg_button)
                    .hover(move |style| style.bg(hover_bg))
                    .child(self.render_avatar(32., &theme))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.is_open = !this.is_open;
                        if this.is_open {
                            this.refresh_output_devices(cx);
                        }
                        cx.notify();
                    })),
            )
            .when(self.is_open, |this| {
                this.child(render_popover(
                    Anchor::TopRight,
                    self.render_menu(&theme, cx),
                ))
            })
    }
}

mod output;
#[cfg(test)]
mod output_tests;
#[cfg(test)]
mod pre_roll_tests;
#[cfg(test)]
mod tests;
