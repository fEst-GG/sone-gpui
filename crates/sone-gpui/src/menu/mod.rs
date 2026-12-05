mod actions;
mod dialogs;
mod entries;
mod item;
mod layers;
mod picker;
mod target;
#[cfg(test)]
mod tests;
mod track_loading;
mod triggers;
mod view;

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use gpui_kit::*;

use crate::navigation::ViewSelected;
use crate::playback::Player;
use crate::save_for_later::SavedForLater;
use entries::list_entries;
use item::{MenuAction, MenuEntry, MenuItem};
use picker::{Picker, PickerPurpose};

use dialogs::{FolderDialog, PlaylistDialog};

pub use dialogs::{DeletionTarget, FolderDraft, PlaylistDraft};
pub use item::render_spinner;
pub use picker::{add_tracks_to_playlist, format_add_failure};
pub use target::{
    read_radio_id, truncate_label, MediaTarget, MenuTarget, PlaylistContext, TrackTarget,
};
pub use triggers::{new_more_button, open_on_click, open_on_right_click, render_hover_more_button};

pub type AnchorBounds = Rc<Cell<Bounds<Pixels>>>;

#[derive(Clone)]
pub enum MenuAnchor {
    Cursor(Point<Pixels>),
    Button(Bounds<Pixels>),
}

struct OpenMenu {
    target: MenuTarget,
    anchor: MenuAnchor,
    highlighted_index: Option<usize>,
    busy_action: Option<MenuAction>,
    frozen_save_state: Option<bool>,
    bounds: AnchorBounds,
    _load_task: Option<Task<()>>,
    panel_action: Option<MenuAction>,
    panel_anchors: Rc<RefCell<HashMap<MenuAction, Bounds<Pixels>>>>,
}

struct OpenPicker {
    picker: Entity<Picker>,
    anchor: Bounds<Pixels>,
    is_beside_anchor: bool,
    _subscription: Subscription,
}

struct OpenDialog {
    view: AnyView,
    is_confirmation: bool,
    _subscription: Subscription,
}

pub struct MenuHost {
    player: Entity<Player>,
    menu: Option<OpenMenu>,
    picker: Option<OpenPicker>,
    dialog: Option<OpenDialog>,
    focus_handle: FocusHandle,
    previous_focus: Option<FocusHandle>,
    is_dialog_handed_off: bool,
}

struct GlobalMenuHost(Entity<MenuHost>);

impl Global for GlobalMenuHost {}

impl EventEmitter<ViewSelected> for MenuHost {}
impl EventEmitter<DialogRequest> for MenuHost {}

pub enum DialogRequest {
    Playlist(PlaylistDraft),
    Folder(FolderDraft),
    Confirmation(DeletionTarget),
}

impl MenuHost {
    pub fn init(player: Entity<Player>, cx: &mut App) {
        let host = cx.new(|cx| Self {
            player,
            menu: None,
            picker: None,
            dialog: None,
            focus_handle: cx.focus_handle(),
            previous_focus: None,
            is_dialog_handed_off: false,
        });
        cx.set_global(GlobalMenuHost(host));
    }

    pub fn global(cx: &App) -> Entity<Self> {
        cx.global::<GlobalMenuHost>().0.clone()
    }

    pub fn set_dialog_handed_off(&mut self, is_handed_off: bool) {
        self.is_dialog_handed_off = is_handed_off;
    }

    pub fn open(target: MenuTarget, anchor: MenuAnchor, window: &mut Window, cx: &mut App) {
        Self::global(cx).update(cx, |this, cx| {
            if this.is_open_at(&anchor) {
                this.close(window, cx);
                return;
            }
            this.picker = None;
            if !matches!(target, MenuTarget::Folder(_)) {
                SavedForLater::global(cx).update(cx, |saved, cx| saved.load_if_missing(cx));
            }
            this.menu = Some(OpenMenu {
                target,
                anchor,
                highlighted_index: None,
                busy_action: None,
                frozen_save_state: None,
                bounds: AnchorBounds::default(),
                _load_task: None,
                panel_action: None,
                panel_anchors: Rc::default(),
            });
            this.take_focus(window, cx);
            cx.notify();
        });
    }

    pub fn open_playlist_picker(
        track_ids: Vec<u64>,
        anchor: Bounds<Pixels>,
        window: &mut Window,
        cx: &mut App,
    ) {
        Self::global(cx).update(cx, |this, cx| {
            let is_same_anchor = this
                .picker
                .as_ref()
                .is_some_and(|layer| !layer.is_beside_anchor && layer.anchor == anchor);
            if is_same_anchor {
                this.close(window, cx);
                return;
            }
            this.menu = None;
            this.take_focus(window, cx);
            this.show_picker(
                PickerPurpose::AddTracks(track_ids),
                anchor,
                false,
                window,
                cx,
            );
        });
    }

    pub fn open_playlist_dialog(draft: PlaylistDraft, window: &mut Window, cx: &mut App) {
        Self::global(cx).update(cx, |this, cx| {
            this.take_focus(window, cx);
            this.show_playlist_dialog(draft, window, cx);
        });
    }

    pub fn open_confirmation(target: DeletionTarget, window: &mut Window, cx: &mut App) {
        Self::global(cx).update(cx, |this, cx| {
            this.take_focus(window, cx);
            this.show_confirmation(target, window, cx);
        });
    }

    fn is_open_at(&self, anchor: &MenuAnchor) -> bool {
        match (&self.menu, anchor) {
            (Some(layer), MenuAnchor::Button(bounds)) => {
                matches!(layer.anchor, MenuAnchor::Button(current) if current == *bounds)
            }
            _ => false,
        }
    }

    pub fn is_open(&self) -> bool {
        self.menu.is_some() || self.picker.is_some() || self.dialog.is_some()
    }

    fn take_focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.is_open() || self.previous_focus.is_none() {
            self.previous_focus = window.focused(cx);
        }
        window.focus(&self.focus_handle, cx);
    }

    pub fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.menu = None;
        self.picker = None;
        self.dialog = None;
        match self.previous_focus.take() {
            Some(previous_focus) => window.focus(&previous_focus, cx),
            None => window.blur(cx),
        }
        cx.notify();
    }

    pub fn dismiss(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.menu = None;
        self.picker = None;
        self.dialog = None;
        self.previous_focus = None;
        window.blur(cx);
        cx.notify();
    }

    fn list_items(&self, cx: &App) -> Vec<MenuItem> {
        self.list_entries(cx)
            .into_iter()
            .filter_map(|entry| match entry {
                MenuEntry::Item(item) => Some(item),
                MenuEntry::Divider => None,
            })
            .collect()
    }

    fn list_entries(&self, cx: &App) -> Vec<MenuEntry> {
        self.menu
            .as_ref()
            .map(|layer| list_entries(&layer.target, layer.frozen_save_state, cx))
            .unwrap_or_default()
    }
}
