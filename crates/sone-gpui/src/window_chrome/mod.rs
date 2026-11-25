mod resize_edges;
mod title_bar;

use std::path::Path;

use serde_json::json;
use sone_store::{LibraryStore, StoreError};

pub use resize_edges::render_resize_edges;
pub use title_bar::render_title_bar;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TitleBarMode {
    Custom,
    Native,
    Hidden,
}

impl TitleBarMode {
    pub fn resolve(has_native_decorations: bool, is_hidden: bool) -> Self {
        if is_hidden {
            Self::Hidden
        } else if has_native_decorations {
            Self::Native
        } else {
            Self::Custom
        }
    }

    pub fn has_title_bar(self) -> bool {
        self == Self::Custom
    }

    pub fn has_resize_edges(self) -> bool {
        self != Self::Native
    }
}

const HIDE_TITLE_BAR_PREFERENCE: &str = "hide-title-bar";
const LEGACY_MARKER_FILE: &str = "hide-title-bar";

pub fn is_title_bar_hidden(store: &LibraryStore, config_dir: &Path) -> bool {
    match store.preference(HIDE_TITLE_BAR_PREFERENCE) {
        Ok(Some(value)) => value.as_bool().unwrap_or(false),
        Ok(None) => migrate_marker_file(store, config_dir),
        Err(e) => {
            log::warn!("[window] the title bar preference could not be read: {e}");
            false
        }
    }
}

pub fn set_title_bar_hidden(store: &LibraryStore, is_hidden: bool) -> Result<(), StoreError> {
    store.set_preference(HIDE_TITLE_BAR_PREFERENCE, &json!(is_hidden))
}

fn migrate_marker_file(store: &LibraryStore, config_dir: &Path) -> bool {
    let marker = config_dir.join(LEGACY_MARKER_FILE);
    let is_hidden = marker.exists();
    match store.set_preference(HIDE_TITLE_BAR_PREFERENCE, &json!(is_hidden)) {
        Ok(()) if is_hidden => {
            if let Err(e) = std::fs::remove_file(&marker) {
                log::warn!("[window] {} was not removed: {e}", marker.display());
            }
        }
        Ok(()) => {}
        Err(e) => log::warn!("[window] the title bar preference was not saved: {e}"),
    }
    is_hidden
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use sone_store::LibraryStore;

    use super::{is_title_bar_hidden, TitleBarMode, HIDE_TITLE_BAR_PREFERENCE, LEGACY_MARKER_FILE};

    fn open_store() -> LibraryStore {
        LibraryStore::open_in_memory().unwrap()
    }

    #[test]
    fn an_old_marker_file_is_read_once_and_becomes_the_preference() {
        let dir = tempfile::tempdir().unwrap();
        let marker = dir.path().join(LEGACY_MARKER_FILE);
        std::fs::write(&marker, "").unwrap();
        let store = open_store();

        assert!(is_title_bar_hidden(&store, dir.path()));

        assert_eq!(
            store.preference(HIDE_TITLE_BAR_PREFERENCE).unwrap(),
            Some(json!(true))
        );
        assert!(!marker.exists());
        assert!(is_title_bar_hidden(&store, dir.path()));
    }

    #[test]
    fn no_marker_and_no_preference_keeps_the_bar_and_settles_the_preference() {
        let dir = tempfile::tempdir().unwrap();
        let store = open_store();

        assert!(!is_title_bar_hidden(&store, dir.path()));

        assert_eq!(
            store.preference(HIDE_TITLE_BAR_PREFERENCE).unwrap(),
            Some(json!(false))
        );
    }

    #[test]
    fn the_preference_wins_over_a_marker_file_that_shows_up_later() {
        let dir = tempfile::tempdir().unwrap();
        let store = open_store();
        store
            .set_preference(HIDE_TITLE_BAR_PREFERENCE, &json!(false))
            .unwrap();
        std::fs::write(dir.path().join(LEGACY_MARKER_FILE), "").unwrap();

        assert!(!is_title_bar_hidden(&store, dir.path()));
    }

    #[test]
    fn hiding_wins_over_native_decorations() {
        assert_eq!(TitleBarMode::resolve(true, true), TitleBarMode::Hidden);
        assert_eq!(TitleBarMode::resolve(true, false), TitleBarMode::Native);
        assert_eq!(TitleBarMode::resolve(false, true), TitleBarMode::Hidden);
        assert_eq!(TitleBarMode::resolve(false, false), TitleBarMode::Custom);
    }

    #[test]
    fn only_the_custom_mode_draws_a_bar_and_only_native_skips_resize_edges() {
        let visibility: Vec<_> = [
            TitleBarMode::Custom,
            TitleBarMode::Native,
            TitleBarMode::Hidden,
        ]
        .map(|mode| (mode.has_title_bar(), mode.has_resize_edges()))
        .to_vec();
        assert_eq!(visibility, [(true, true), (false, false), (false, true)]);
    }
}
