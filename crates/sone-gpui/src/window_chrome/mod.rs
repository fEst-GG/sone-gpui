mod resize_edges;
mod title_bar;

use std::path::{Path, PathBuf};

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

    pub fn shows_title_bar(self) -> bool {
        self == Self::Custom
    }

    pub fn shows_resize_edges(self) -> bool {
        self != Self::Native
    }
}

pub fn hide_title_bar_path(config_dir: &Path) -> PathBuf {
    config_dir.join("hide-title-bar")
}

#[cfg(test)]
mod tests {
    use super::TitleBarMode;

    #[test]
    fn hiding_wins_over_native_decorations() {
        assert_eq!(TitleBarMode::resolve(true, true), TitleBarMode::Hidden);
        assert_eq!(TitleBarMode::resolve(true, false), TitleBarMode::Native);
        assert_eq!(TitleBarMode::resolve(false, true), TitleBarMode::Hidden);
        assert_eq!(TitleBarMode::resolve(false, false), TitleBarMode::Custom);
    }

    #[test]
    fn only_the_custom_mode_draws_a_bar_and_only_native_skips_resize_edges() {
        let shown: Vec<_> = [
            TitleBarMode::Custom,
            TitleBarMode::Native,
            TitleBarMode::Hidden,
        ]
        .map(|mode| (mode.shows_title_bar(), mode.shows_resize_edges()))
        .to_vec();
        assert_eq!(shown, [(true, true), (false, false), (false, true)]);
    }
}
