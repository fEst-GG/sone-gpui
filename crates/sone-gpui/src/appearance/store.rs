use std::path::PathBuf;
use std::sync::Arc;

use gpui_kit::{App, Global};
use sone_core::theme_file::{ThemeCustom, ThemeFile, CUSTOM_PRESET};
use sone_core::theme_watch::ThemeSync;

use super::presets::{DEFAULT_THEME, PRESET_THEMES};

#[derive(Clone)]
pub struct ThemeStore {
    path: PathBuf,
    sync: Arc<ThemeSync>,
}

impl Global for ThemeStore {}

impl ThemeStore {
    pub fn new(path: PathBuf) -> Self {
        Self {
            path,
            sync: Arc::new(ThemeSync::new()),
        }
    }

    pub fn init(self, cx: &mut App) {
        cx.set_global(self);
    }

    pub fn get(cx: &App) -> Option<Self> {
        cx.try_global::<Self>().cloned()
    }

    pub fn path(&self) -> &std::path::Path {
        &self.path
    }

    pub fn sync(&self) -> Arc<ThemeSync> {
        self.sync.clone()
    }

    pub fn load(&self) -> (String, String) {
        match self.sync.read(&self.path) {
            Ok(file) => file.map_or_else(make_default_colors, |file| resolve_colors(&file)),
            Err(message) => {
                log::warn!("[theme] {message}; using the default theme");
                make_default_colors()
            }
        }
    }

    pub fn save(&self, accent: &str, bg_base: &str) -> Result<(), String> {
        let preset = PRESET_THEMES
            .iter()
            .find(|theme| {
                theme.accent.eq_ignore_ascii_case(accent)
                    && theme.bg_base.eq_ignore_ascii_case(bg_base)
            })
            .map_or(CUSTOM_PRESET, |theme| theme.name);
        let file = ThemeFile {
            version: None,
            preset: preset.to_string(),
            custom: ThemeCustom {
                accent: accent.to_string(),
                background: bg_base.to_string(),
            },
        };
        self.sync.write(&self.path, &file)
    }
}

fn make_default_colors() -> (String, String) {
    (
        DEFAULT_THEME.accent.to_string(),
        DEFAULT_THEME.bg_base.to_string(),
    )
}

pub fn resolve_colors(file: &ThemeFile) -> (String, String) {
    match PRESET_THEMES.iter().find(|theme| theme.name == file.preset) {
        Some(theme) if file.preset != CUSTOM_PRESET => {
            (theme.accent.to_string(), theme.bg_base.to_string())
        }
        _ => (file.custom.accent.clone(), file.custom.background.clone()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sone_core::theme_file::read_theme_file;

    #[test]
    fn a_missing_or_invalid_file_gives_the_default_and_stays_untouched() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("theme.json");
        let store = ThemeStore::new(path.clone());
        let default = (
            DEFAULT_THEME.accent.to_string(),
            DEFAULT_THEME.bg_base.to_string(),
        );
        assert_eq!(store.load(), default);
        assert!(!path.exists());

        std::fs::write(
            &path,
            r##"{"preset":"Nope","custom":{"accent":"#000","background":"#000"}}"##,
        )
        .unwrap();
        assert_eq!(store.load(), default);
        assert!(std::fs::read_to_string(&path).unwrap().contains("Nope"));
    }

    #[test]
    fn a_saved_theme_loads_back_as_a_preset_or_as_custom_colors() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("theme.json");
        let store = ThemeStore::new(path.clone());

        store.save("#2563eb", "#f5f3ee").unwrap();
        assert_eq!(read_theme_file(&path).unwrap().unwrap().preset, "Daylight");
        assert_eq!(store.load(), ("#2563EB".into(), "#F5F3EE".into()));

        store.save("#123456", "#654321").unwrap();
        assert_eq!(read_theme_file(&path).unwrap().unwrap().preset, "custom");
        assert_eq!(store.load(), ("#123456".into(), "#654321".into()));
    }
}
