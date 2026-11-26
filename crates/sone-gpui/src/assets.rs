use std::borrow::Cow;

use gpui_kit::assets::AllAssets;
use gpui_kit::{App, AssetSource, Result, SharedString};

const APP_ICONS: [(&str, &[u8]); 19] = [
    (
        "icons/circle-help.svg",
        include_bytes!("../assets/icons/circle-help.svg"),
    ),
    (
        "icons/discord.svg",
        include_bytes!("../assets/icons/discord.svg"),
    ),
    (
        "icons/github.svg",
        include_bytes!("../assets/icons/github.svg"),
    ),
    (
        "icons/heart-filled.svg",
        include_bytes!("../assets/icons/heart-filled.svg"),
    ),
    (
        "icons/lastfm.svg",
        include_bytes!("../assets/icons/lastfm.svg"),
    ),
    (
        "icons/librefm.svg",
        include_bytes!("../assets/icons/librefm.svg"),
    ),
    (
        "icons/listenbrainz.svg",
        include_bytes!("../assets/icons/listenbrainz.svg"),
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
        "icons/resize-grip.svg",
        include_bytes!("../assets/icons/resize-grip.svg"),
    ),
    (
        "icons/sone-icon.png",
        include_bytes!("../assets/icons/sone-icon.png"),
    ),
    (
        "icons/sone-logo.svg",
        include_bytes!("../assets/icons/sone-logo.svg"),
    ),
    (
        "icons/social-facebook.svg",
        include_bytes!("../assets/icons/social-facebook.svg"),
    ),
    (
        "icons/social-instagram.svg",
        include_bytes!("../assets/icons/social-instagram.svg"),
    ),
    (
        "icons/social-snapchat.svg",
        include_bytes!("../assets/icons/social-snapchat.svg"),
    ),
    (
        "icons/social-tiktok.svg",
        include_bytes!("../assets/icons/social-tiktok.svg"),
    ),
    (
        "icons/social-twitter.svg",
        include_bytes!("../assets/icons/social-twitter.svg"),
    ),
];

const UI_FONTS: [&[u8]; 6] = [
    include_bytes!("../assets/fonts/GoogleSans-Regular.ttf"),
    include_bytes!("../assets/fonts/GoogleSans-Medium.ttf"),
    include_bytes!("../assets/fonts/GoogleSans-Bold.ttf"),
    include_bytes!("../assets/fonts/SONESymbols-Regular.ttf"),
    include_bytes!("../assets/fonts/SONEEmoji-Regular.ttf"),
    include_bytes!("../assets/fonts/NotoSansSymbols-Regular.ttf"),
];

pub fn register_fonts(cx: &mut App) -> Result<()> {
    cx.text_system()
        .add_fonts(UI_FONTS.iter().map(|bytes| Cow::Borrowed(*bytes)).collect())
}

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

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;
    use std::fs;
    use std::path::Path;

    use gpui_kit::AssetSource;

    use super::AppAssets;

    fn collect_icon_paths(directory: &Path, paths: &mut BTreeSet<String>) {
        for entry in fs::read_dir(directory).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                collect_icon_paths(&path, paths);
                continue;
            }
            if path.extension().is_none_or(|extension| extension != "rs") {
                continue;
            }
            let source = fs::read_to_string(&path).unwrap();
            for (start, _) in source.match_indices("\"icons/") {
                let rest = &source[start + 1..];
                let Some(end) = rest.find('"') else { continue };
                let name = &rest[..end];
                if name.ends_with(".svg") && !name.contains('{') {
                    paths.insert(name.to_string());
                }
            }
        }
    }

    #[test]
    fn every_icon_the_source_names_exists_in_the_asset_set() {
        let mut paths = BTreeSet::new();
        collect_icon_paths(
            &Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
            &mut paths,
        );

        let missing: Vec<&String> = paths
            .iter()
            .filter(|path| !matches!(AppAssets.load(path), Ok(Some(_))))
            .collect();

        assert!(matches!(
            AppAssets.load(&format!("icons/{}.svg", "nope-nothing")),
            Ok(None) | Err(_)
        ));
        assert!(missing.is_empty(), "missing icons: {missing:?}");
        assert!(
            paths.len() > 30,
            "the scan found only {} icons",
            paths.len()
        );
    }
}
