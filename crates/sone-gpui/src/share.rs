use gpui_kit::{App, ClipboardItem};

use crate::toast::{ToastKind, Toaster};

const SHARE_BASE_URL: &str = "https://tidal.com";

pub enum ShareTarget<'a> {
    Track(u64),
    Album(u64),
    Video(u64),
    Artist(u64),
    Playlist(&'a str),
    Mix(&'a str),
}

impl ShareTarget<'_> {
    pub fn url(&self) -> String {
        match self {
            Self::Track(id) => format!("{SHARE_BASE_URL}/track/{id}/u"),
            Self::Album(id) => format!("{SHARE_BASE_URL}/album/{id}"),
            Self::Video(id) => format!("{SHARE_BASE_URL}/video/{id}"),
            Self::Artist(id) => format!("{SHARE_BASE_URL}/artist/{id}"),
            Self::Playlist(id) => format!("{SHARE_BASE_URL}/playlist/{id}"),
            Self::Mix(id) => format!("{SHARE_BASE_URL}/mix/{id}"),
        }
    }
}

pub fn copy_share_link(target: ShareTarget, cx: &mut App) {
    cx.write_to_clipboard(ClipboardItem::new_string(target.url()));
    Toaster::show("Copied share link to clipboard", ToastKind::Success, cx);
}

#[cfg(test)]
mod tests {
    use super::ShareTarget;

    #[test]
    fn an_album_shares_its_tidal_page() {
        assert_eq!(ShareTarget::Album(5).url(), "https://tidal.com/album/5");
    }
}
