use std::borrow::Cow;

use gpui_kit::assets::AllAssets;
use gpui_kit::{AssetSource, Result, SharedString};

const APP_ICONS: [(&str, &[u8]); 6] = [
    (
        "icons/heart-filled.svg",
        include_bytes!("../assets/icons/heart-filled.svg"),
    ),
    (
        "icons/pause-filled.svg",
        include_bytes!("../assets/icons/pause-filled.svg"),
    ),
    (
        "icons/play-filled.svg",
        include_bytes!("../assets/icons/play-filled.svg"),
    ),
    (
        "icons/skip-back-filled.svg",
        include_bytes!("../assets/icons/skip-back-filled.svg"),
    ),
    (
        "icons/skip-forward-filled.svg",
        include_bytes!("../assets/icons/skip-forward-filled.svg"),
    ),
    (
        "icons/sone-logo.svg",
        include_bytes!("../assets/icons/sone-logo.svg"),
    ),
];

pub struct AppAssets;

impl AssetSource for AppAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        match APP_ICONS.iter().find(|(name, _)| *name == path) {
            Some((_, bytes)) => Ok(Some(Cow::Borrowed(bytes))),
            None => AllAssets.load(path),
        }
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let mut names = AllAssets.list(path)?;
        names.extend(
            APP_ICONS
                .iter()
                .filter(|(name, _)| name.starts_with(path))
                .map(|(name, _)| SharedString::from(*name)),
        );
        Ok(names)
    }
}
