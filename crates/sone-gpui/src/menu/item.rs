use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use crate::appearance::{DerivedTheme, TypeRole};

pub const MENU_WIDTH: f32 = 240.;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MenuAction {
    PlayNow,
    PlayNext,
    AddToQueue,
    AddToPlaylist,
    MoveToFolder,
    ToggleFavorite,
    GoToRadio,
    Share,
    RemoveFromPlaylist,
    DeletePlaylist,
    RenameFolder,
    CreatePlaylist,
    DeleteFolder,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ItemTone {
    Normal,
    Accent,
    Danger,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MenuItem {
    pub action: MenuAction,
    pub icon: &'static str,
    pub label: &'static str,
    pub tone: ItemTone,
    pub is_disabled: bool,
}

impl MenuItem {
    pub fn new(action: MenuAction, icon: &'static str, label: &'static str) -> Self {
        Self {
            action,
            icon,
            label,
            tone: ItemTone::Normal,
            is_disabled: false,
        }
    }

    pub fn tone(mut self, tone: ItemTone) -> Self {
        self.tone = tone;
        self
    }

    pub fn disabled(mut self, is_disabled: bool) -> Self {
        self.is_disabled = is_disabled;
        self
    }

    pub fn has_panel(&self) -> bool {
        matches!(
            self.action,
            MenuAction::AddToPlaylist | MenuAction::MoveToFolder
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MenuEntry {
    Item(MenuItem),
    Divider,
}

pub fn render_menu_frame(width: f32, theme: &DerivedTheme) -> Div {
    div()
        .w(px(width))
        .bg(theme.bg_surface)
        .rounded_xl()
        .border_1()
        .border_color(theme.border_popover)
        .shadow_2xl()
        .overflow_hidden()
        .flex()
        .flex_col()
        .occlude()
}

pub fn render_divider(theme: &DerivedTheme) -> Div {
    div().my_1().border_t_1().border_color(theme.bg_inset)
}

pub fn render_spinner(id: &'static str, size: f32, theme: &DerivedTheme) -> impl IntoElement {
    svg()
        .path("icons/loader-circle.svg")
        .size(px(size))
        .flex_shrink_0()
        .text_color(theme.text_muted)
        .with_animation(
            id,
            Animation::new(std::time::Duration::from_secs(1)).repeat(),
            |this, delta| this.with_transformation(Transformation::rotate(percentage(delta))),
        )
}

pub fn render_item(
    item: &MenuItem,
    is_highlighted: bool,
    is_busy: bool,
    theme: &DerivedTheme,
) -> Stateful<Div> {
    let (text, hover_text) = match item.tone {
        ItemTone::Danger => (theme.error, theme.error),
        _ => (theme.text_secondary, theme.text_primary),
    };
    let icon_color = match item.tone {
        ItemTone::Danger => theme.error,
        ItemTone::Accent => theme.accent,
        ItemTone::Normal => theme.text_muted,
    };
    let hover_bg = theme.hl_faint;
    let action = item.action;
    div()
        .id(item.label)
        .debug_selector(|| format!("menu-{action:?}"))
        .w_full()
        .flex()
        .items_center()
        .gap_3()
        .px_4()
        .py(px(10.))
        .text_size(px(14.))
        .line_height(px(21.))
        .font_weight(TypeRole::BodyMedium.weight())
        .text_color(text)
        .map(|this| match item.is_disabled {
            true => this.opacity(0.4).cursor_default(),
            false => this
                .cursor_pointer()
                .hover(move |style| style.bg(hover_bg).text_color(hover_text)),
        })
        .when(is_highlighted, |this| {
            this.bg(hover_bg).text_color(hover_text)
        })
        .child(if is_busy {
            render_spinner("menu-spinner", 18., theme).into_any_element()
        } else {
            svg()
                .path(item.icon)
                .size(px(18.))
                .flex_shrink_0()
                .text_color(icon_color)
                .into_any_element()
        })
        .child(div().flex_1().min_w_0().child(item.label))
        .when(item.has_panel(), |this| {
            this.child(
                svg()
                    .path("icons/chevron-right.svg")
                    .size(px(16.))
                    .flex_shrink_0()
                    .text_color(theme.text_muted),
            )
        })
}
