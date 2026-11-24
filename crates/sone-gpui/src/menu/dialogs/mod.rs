mod confirm;
mod folder;
mod frame;
mod playlist;

pub use confirm::{ConfirmDialog, DeletionTarget};
pub use folder::{FolderDialog, FolderDraft};
pub use playlist::{PlaylistDialog, PlaylistDraft};

pub enum DialogEvent {
    Dismissed,
    Completed,
}
