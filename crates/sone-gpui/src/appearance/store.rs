use std::path::PathBuf;

use gpui_kit::{App, Global};
use sone_core::theme_file::{
    read_theme_file, write_theme_file, ThemeCustom, ThemeFile, CUSTOM_PRESET,
};

use super::presets::{DEFAULT_THEME, PRESET_THEMES};

pub struct ThemeStore {
    path: PathBuf,
}

impl Global for ThemeStore {}

impl ThemeStore {
    pub fn init(path: PathBuf, cx: &mut App) {
        cx.set_global(Self { path });
    }

    pub fn path(cx: &App) -> Option<PathBuf> {
        cx.try_global::<Self>().map(|store| store.path.clone())
    }
}

pub fn load_colors(path: &std::path::Path) -> (String, String) {
    let default = (
        DEFAULT_THEME.accent.to_string(),
        DEFAULT_THEME.bg_base.to_string(),
    );
    match read_theme_file(path) {
        Ok(None) => default,
        Ok(Some(file)) => match PRESET_THEMES.iter().find(|theme| theme.name == file.preset) {
            Some(theme) if file.preset != CUSTOM_PRESET => {
                (theme.accent.to_string(), theme.bg_base.to_string())
            }
            _ => (file.custom.accent, file.custom.background),
        },
        Err(message) => {
            log::warn!("[theme] {message}; using the default theme");
            default
        }
    }
}

pub fn save_colors(path: &std::path::Path, accent: &str, bg_base: &str) -> Result<(), String> {
    let preset = PRESET_THEMES
        .iter()
        .find(|theme| {
            theme.accent.eq_ignore_ascii_case(accent) && theme.bg_base.eq_ignore_ascii_case(bg_base)
        })
        .map_or(CUSTOM_PRESET, |theme| theme.name);
    write_theme_file(
        path,
        &ThemeFile {
            version: None,
            preset: preset.to_string(),
            custom: ThemeCustom {
                accent: accent.to_string(),
                background: bg_base.to_string(),
            },
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_or_invalid_file_gives_the_default_and_stays_untouched() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("theme.json");
        let default = (
            DEFAULT_THEME.accent.to_string(),
            DEFAULT_THEME.bg_base.to_string(),
        );
        assert_eq!(load_colors(&path), default);
        assert!(!path.exists());

        std::fs::write(
            &path,
            r##"{"preset":"Nope","custom":{"accent":"#000","background":"#000"}}"##,
        )
        .unwrap();
        assert_eq!(load_colors(&path), default);
        assert!(std::fs::read_to_string(&path).unwrap().contains("Nope"));
    }

    #[test]
    fn a_saved_theme_loads_back_as_a_preset_or_as_custom_colors() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("theme.json");

        save_colors(&path, "#2563eb", "#f5f3ee").unwrap();
        assert_eq!(read_theme_file(&path).unwrap().unwrap().preset, "Daylight");
        assert_eq!(load_colors(&path), ("#2563EB".into(), "#F5F3EE".into()));

        save_colors(&path, "#123456", "#654321").unwrap();
        assert_eq!(read_theme_file(&path).unwrap().unwrap().preset, "custom");
        assert_eq!(load_colors(&path), ("#123456".into(), "#654321".into()));
    }
}
