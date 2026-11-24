use gpui_kit::Rgba;

use super::{derive_theme, DerivedTheme};
use crate::appearance::presets::{DEFAULT_THEME, PRESET_THEMES};

fn to_css(color: Rgba) -> String {
    let to_channel = |v: f32| (v * 255.0).round() as u8;
    let (r, g, b) = (
        to_channel(color.r),
        to_channel(color.g),
        to_channel(color.b),
    );
    if color.a >= 1.0 {
        format!("#{r:02x}{g:02x}{b:02x}")
    } else {
        format!("rgba({r},{g},{b},{})", color.a)
    }
}

fn to_css_fields(theme: &DerivedTheme) -> Vec<(&'static str, String)> {
    vec![
        ("bgBase", to_css(theme.bg_base)),
        ("bgSurface", to_css(theme.bg_surface)),
        ("bgSurfaceHover", to_css(theme.bg_surface_hover)),
        ("bgElevated", to_css(theme.bg_elevated)),
        ("bgSidebar", to_css(theme.bg_sidebar)),
        ("bgOverlay", to_css(theme.bg_overlay)),
        ("bgInset", to_css(theme.bg_inset)),
        ("bgInsetHover", to_css(theme.bg_inset_hover)),
        ("bgButton", to_css(theme.bg_button)),
        ("bgButtonHover", to_css(theme.bg_button_hover)),
        ("accent", to_css(theme.accent)),
        ("accentHover", to_css(theme.accent_hover)),
        ("onAccent", to_css(theme.on_accent)),
        ("textPrimary", to_css(theme.text_primary)),
        ("textSecondary", to_css(theme.text_secondary)),
        ("textMuted", to_css(theme.text_muted)),
        ("textFaint", to_css(theme.text_faint)),
        ("textDisabled", to_css(theme.text_disabled)),
        ("borderSubtle", to_css(theme.border_subtle)),
        ("borderPopover", to_css(theme.border_popover)),
        ("scrollbar", to_css(theme.scrollbar)),
        ("scrollbarHover", to_css(theme.scrollbar_hover)),
        ("cardEdge", to_css(theme.card_edge)),
        ("hlFaint", to_css(theme.hl_faint)),
        ("hlMed", to_css(theme.hl_med)),
        ("hlStrong", to_css(theme.hl_strong)),
        ("sliderTrack", to_css(theme.slider_track)),
        ("sliderFill", to_css(theme.slider_fill)),
        ("sliderBorder", to_css(theme.slider_border)),
        ("success", to_css(theme.success)),
        ("error", to_css(theme.error)),
        ("warning", to_css(theme.warning)),
    ]
}

fn to_owned_pairs(pairs: &[(&'static str, &str)]) -> Vec<(&'static str, String)> {
    pairs.iter().map(|(k, v)| (*k, v.to_string())).collect()
}

#[test]
fn card_edge_is_a_faint_dark_line_on_light_themes_and_invisible_on_dark_ones() {
    assert_eq!(
        to_css(derive_theme("#111111", "#F5F3EE").card_edge),
        "rgba(0,0,0,0.12)"
    );
    assert_eq!(
        to_css(derive_theme("#3B82F6", "#0E1118").card_edge),
        "rgba(0,0,0,0)"
    );
}

#[test]
fn midnight_cyan_matches_the_web_derivation() {
    let theme = derive_theme(DEFAULT_THEME.accent, DEFAULT_THEME.bg_base);
    assert!(theme.is_dark);
    assert_eq!(
        to_css_fields(&theme),
        to_owned_pairs(&[
            ("bgBase", "#020202"),
            ("bgSurface", "#0c0c0c"),
            ("bgSurfaceHover", "#191919"),
            ("bgElevated", "#080808"),
            ("bgSidebar", "#000000"),
            ("bgOverlay", "#000000"),
            ("bgInset", "#141414"),
            ("bgInsetHover", "#1e1e1e"),
            ("bgButton", "#262626"),
            ("bgButtonHover", "#323232"),
            ("accent", "#00ffff"),
            ("accentHover", "#00e0e0"),
            ("onAccent", "#000000"),
            ("textPrimary", "#ffffff"),
            ("textSecondary", "#b3b3b3"),
            ("textMuted", "#a6a6a6"),
            ("textFaint", "#666666"),
            ("textDisabled", "#535353"),
            ("borderSubtle", "rgba(255,255,255,0.06)"),
            ("borderPopover", "rgba(255,255,255,0.1)"),
            ("scrollbar", "#262626"),
            ("scrollbarHover", "#323232"),
            ("cardEdge", "rgba(0,0,0,0)"),
            ("hlFaint", "rgba(255,255,255,0.04)"),
            ("hlMed", "rgba(255,255,255,0.08)"),
            ("hlStrong", "rgba(255,255,255,0.12)"),
            ("sliderTrack", "rgba(255,255,255,0.15)"),
            ("sliderFill", "rgba(255,255,255,0.65)"),
            ("sliderBorder", "#080808"),
            ("success", "#1ed760"),
            ("error", "#ff6666"),
            ("warning", "#ffa726"),
        ])
    );
}

#[test]
fn daylight_matches_the_web_derivation() {
    let daylight = PRESET_THEMES.iter().find(|t| t.name == "Daylight").unwrap();
    let theme = derive_theme(daylight.accent, daylight.bg_base);
    assert!(!theme.is_dark);
    assert_eq!(
        to_css_fields(&theme),
        to_owned_pairs(&[
            ("bgBase", "#f5f3ee"),
            ("bgSurface", "#edeae1"),
            ("bgSurfaceHover", "#e4dfd1"),
            ("bgElevated", "#f0ede6"),
            ("bgSidebar", "#f1eee8"),
            ("bgOverlay", "#efece4"),
            ("bgInset", "#e8e3d8"),
            ("bgInsetHover", "#e0dacb"),
            ("bgButton", "#dbd3c1"),
            ("bgButtonHover", "#d1c8b1"),
            ("accent", "#2563eb"),
            ("accentHover", "#1452db"),
            ("onAccent", "#ffffff"),
            ("textPrimary", "#111111"),
            ("textSecondary", "#444444"),
            ("textMuted", "#666666"),
            ("textFaint", "#666666"),
            ("textDisabled", "#aaaaaa"),
            ("borderSubtle", "rgba(0,0,0,0.08)"),
            ("borderPopover", "rgba(0,0,0,0.12)"),
            ("scrollbar", "#dbd3c1"),
            ("scrollbarHover", "#d1c8b1"),
            ("cardEdge", "rgba(0,0,0,0.12)"),
            ("hlFaint", "rgba(0,0,0,0.05)"),
            ("hlMed", "rgba(0,0,0,0.07)"),
            ("hlStrong", "rgba(0,0,0,0.1)"),
            ("sliderTrack", "rgba(0,0,0,0.15)"),
            ("sliderFill", "rgba(0,0,0,0.45)"),
            ("sliderBorder", "rgba(255,255,255,0.35)"),
            ("success", "#1ed760"),
            ("error", "#ff6666"),
            ("warning", "#ffa726"),
        ])
    );
}

#[test]
fn violet_night_surfaces_and_hover_match_the_web_derivation() {
    let theme = derive_theme("#A855F7", "#130F1A");
    assert_eq!(to_css(theme.bg_surface), "#1c1627");
    assert_eq!(to_css(theme.bg_sidebar), "#0e0b14");
    assert_eq!(to_css(theme.bg_overlay), "#0c0910");
    assert_eq!(to_css(theme.bg_button_hover), "#403257");
    assert_eq!(to_css(theme.accent_hover), "#952ff5");
}

#[test]
fn short_hex_expands_like_the_long_form() {
    assert_eq!(
        derive_theme("#fff", "#000"),
        derive_theme("#FFFFFF", "#000000")
    );
}
