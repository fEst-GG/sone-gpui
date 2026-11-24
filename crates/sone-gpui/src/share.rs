use gpui_kit::{App, ClipboardItem};

use crate::toast::{ToastKind, Toaster};

const SHARE_BASE_URL: &str = "https://tidal.com";

pub enum ShareTarget<'a> {
    Playlist(&'a str),
}

impl ShareTarget<'_> {
    pub fn url(&self) -> String {
        match self {
            Self::Playlist(id) => format!("{SHARE_BASE_URL}/playlist/{id}"),
        }
    }
}

pub fn copy_share_link(target: ShareTarget, cx: &mut App) {
    cx.write_to_clipboard(ClipboardItem::new_string(target.url()));
    Toaster::show("Copied share link to clipboard", ToastKind::Success, cx);
}
