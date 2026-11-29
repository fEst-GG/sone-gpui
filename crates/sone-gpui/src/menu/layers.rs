use gpui_kit::*;

use super::dialogs::{ConfirmDialog, DeletionTarget, DialogEvent};
use super::picker::{Picker, PickerEvent, PickerPurpose};
use super::{
    DialogRequest, FolderDialog, FolderDraft, MenuHost, OpenDialog, OpenPicker, PlaylistDialog,
    PlaylistDraft,
};

impl MenuHost {
    pub(super) fn show_picker(
        &mut self,
        purpose: PickerPurpose,
        anchor: Bounds<Pixels>,
        is_beside_anchor: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let picker = cx.new(|cx| Picker::new(purpose, window, cx));
        let subscription =
            cx.subscribe_in(
                &picker,
                window,
                |this, picker, event, window, cx| match event {
                    PickerEvent::Closed => this.close(window, cx),
                    PickerEvent::CreationRequested => {
                        let purpose = picker.read(cx).purpose().clone();
                        this.show_creation_dialog(purpose, window, cx);
                    }
                },
            );
        window.focus(&picker.focus_handle(cx), cx);
        self.picker = Some(OpenPicker {
            picker,
            anchor,
            is_beside_anchor,
            _subscription: subscription,
        });
        cx.notify();
    }

    fn show_creation_dialog(
        &mut self,
        purpose: PickerPurpose,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match purpose {
            PickerPurpose::AddTracks(track_ids) => {
                let draft = PlaylistDraft::New {
                    track_ids,
                    folder_id: None,
                };
                self.show_playlist_dialog(draft, window, cx);
            }
            PickerPurpose::MovePlaylist(playlist) => {
                self.show_folder_dialog(FolderDraft::New(playlist), window, cx);
            }
        }
    }

    pub(super) fn show_playlist_dialog(
        &mut self,
        draft: PlaylistDraft,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.is_dialog_handed_off {
            self.close(window, cx);
            cx.emit(DialogRequest::Playlist(draft));
            return;
        }
        let dialog = cx.new(|cx| PlaylistDialog::new(draft, window, cx));
        self.show_dialog(dialog, false, window, cx);
    }

    pub(super) fn show_folder_dialog(
        &mut self,
        draft: FolderDraft,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.is_dialog_handed_off {
            self.close(window, cx);
            cx.emit(DialogRequest::Folder(draft));
            return;
        }
        let dialog = cx.new(|cx| FolderDialog::new(draft, window, cx));
        self.show_dialog(dialog, false, window, cx);
    }

    pub(super) fn show_confirmation(
        &mut self,
        target: DeletionTarget,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.is_dialog_handed_off {
            self.close(window, cx);
            cx.emit(DialogRequest::Confirmation(target));
            return;
        }
        let dialog = cx.new(|cx| ConfirmDialog::new(target, window, cx));
        self.show_dialog(dialog, true, window, cx);
    }

    fn show_dialog<T: Render + EventEmitter<DialogEvent>>(
        &mut self,
        dialog: Entity<T>,
        is_confirmation: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let subscription =
            cx.subscribe_in(&dialog, window, |this, _, event, window, cx| match event {
                DialogEvent::Completed => this.close(window, cx),
                DialogEvent::Dismissed => this.dismiss_dialog(window, cx),
            });
        self.dialog = Some(OpenDialog {
            view: dialog.into(),
            is_confirmation,
            _subscription: subscription,
        });
        cx.notify();
    }

    fn dismiss_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let is_confirmation = self
            .dialog
            .take()
            .is_some_and(|dialog| dialog.is_confirmation);
        match &self.picker {
            Some(layer) => window.focus(&layer.picker.focus_handle(cx), cx),
            None if is_confirmation && self.menu.is_some() => window.focus(&self.focus_handle, cx),
            None => self.close(window, cx),
        }
        cx.notify();
    }
}
