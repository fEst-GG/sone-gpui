use gpui_kit::*;

use crate::appearance::DerivedTheme;
use crate::motion::spin;
use crate::popup_menu::RowTone;

pub const MENU_WIDTH: f32 = 240.;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum MenuAction {
    PlayNow,
    PlayNext,
    AddToQueue,
    AddToPlaylist,
    MoveToFolder,
    ToggleFavorite,
    ToggleSaveForLater,
    TogglePin,
    GoToRadio,
    Share,
    RemoveFromPlaylist,
    DeletePlaylist,
    RenameFolder,
    CreatePlaylist,
    DeleteFolder,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MenuItem {
    pub action: MenuAction,
    pub icon: &'static str,
    pub label: &'static str,
    pub tone: RowTone,
    pub is_disabled: bool,
}

impl MenuItem {
    pub fn new(action: MenuAction, icon: &'static str, label: &'static str) -> Self {
        Self {
            action,
            icon,
            label,
            tone: RowTone::Normal,
            is_disabled: false,
        }
    }

    pub fn tone(mut self, tone: RowTone) -> Self {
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

pub fn render_spinner(size: f32, theme: &DerivedTheme) -> impl IntoElement {
    spin(
        svg()
            .path("icons/loader-circle.svg")
            .size(px(size))
            .flex_shrink_0()
            .text_color(theme.text_muted),
    )
}
