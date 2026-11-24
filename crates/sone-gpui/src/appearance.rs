use gpui_kit::component::theme::{Theme as KitTheme, ThemeMode};
use gpui_kit::{px, rgba, App, FontWeight, Global, Rgba, SharedString};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Theme {
    pub name: &'static str,
    pub accent: &'static str,
    pub bg_base: &'static str,
}

pub const PRESET_THEMES: [Theme; 15] = [
    Theme::new("Midnight Cyan", "#00FFFF", "#020202"),
    Theme::new("Violet Night", "#A855F7", "#130F1A"),
    Theme::new("Cyberpunk", "#FCE300", "#18180C"),
    Theme::new("Forest", "#22C55E", "#0E1410"),
    Theme::new("Ocean", "#3B82F6", "#0E1118"),
    Theme::new("Sakura", "#F9A8D4", "#140F12"),
    Theme::new("Rose", "#F43F5E", "#140E0F"),
    Theme::new("Ember", "#F97316", "#151010"),
    Theme::new("Copper", "#E8915A", "#12100E"),
    Theme::new("Noir", "#FFFFFF", "#020202"),
    Theme::new("Daylight", "#2563EB", "#F5F3EE"),
    Theme::new("Snowfall", "#0891B2", "#F8FAFC"),
    Theme::new("Paper", "#7C3AED", "#FAF5FF"),
    Theme::new("Meadow", "#16A34A", "#F2F6EE"),
    Theme::new("Blossom", "#E11D48", "#FEF3F2"),
];

pub const DEFAULT_THEME: Theme = PRESET_THEMES[0];

pub const UI_FONT_FAMILY: &str = "Google Sans";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TypeRole {
    DisplayLarge,
    DisplayMedium,
    DisplaySmall,
    HeadlineLarge,
    HeadlineMedium,
    HeadlineSmall,
    TitleLarge,
    TitleMedium,
    TitleSmall,
    BodyLarge,
    BodyMedium,
    BodySmall,
    LabelLarge,
    LabelMedium,
    LabelSmall,
}

const WEIGHT_REGULAR: FontWeight = FontWeight(400.);
const WEIGHT_MEDIUM: FontWeight = FontWeight(500.);
const WEIGHT_BOLD: FontWeight = FontWeight(700.);

const TYPESCALE: [(TypeRole, FontWeight, FontWeight); 15] = [
    (TypeRole::DisplayLarge, WEIGHT_REGULAR, WEIGHT_MEDIUM),
    (TypeRole::DisplayMedium, WEIGHT_REGULAR, WEIGHT_MEDIUM),
    (TypeRole::DisplaySmall, WEIGHT_REGULAR, WEIGHT_MEDIUM),
    (TypeRole::HeadlineLarge, WEIGHT_REGULAR, WEIGHT_MEDIUM),
    (TypeRole::HeadlineMedium, WEIGHT_REGULAR, WEIGHT_MEDIUM),
    (TypeRole::HeadlineSmall, WEIGHT_REGULAR, WEIGHT_MEDIUM),
    (TypeRole::TitleLarge, WEIGHT_REGULAR, WEIGHT_MEDIUM),
    (TypeRole::TitleMedium, WEIGHT_MEDIUM, WEIGHT_BOLD),
    (TypeRole::TitleSmall, WEIGHT_MEDIUM, WEIGHT_BOLD),
    (TypeRole::BodyLarge, WEIGHT_REGULAR, WEIGHT_MEDIUM),
    (TypeRole::BodyMedium, WEIGHT_REGULAR, WEIGHT_MEDIUM),
    (TypeRole::BodySmall, WEIGHT_REGULAR, WEIGHT_MEDIUM),
    (TypeRole::LabelLarge, WEIGHT_MEDIUM, WEIGHT_BOLD),
    (TypeRole::LabelMedium, WEIGHT_MEDIUM, WEIGHT_BOLD),
    (TypeRole::LabelSmall, WEIGHT_MEDIUM, WEIGHT_BOLD),
];

impl TypeRole {
    pub fn weight(self) -> FontWeight {
        TYPESCALE[self as usize].1
    }

    pub fn emphasized_weight(self) -> FontWeight {
        TYPESCALE[self as usize].2
    }
}

impl Theme {
    const fn new(name: &'static str, accent: &'static str, bg_base: &'static str) -> Self {
        Self {
            name,
            accent,
            bg_base,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DerivedTheme {
    pub is_dark: bool,
    pub bg_base: Rgba,
    pub bg_surface: Rgba,
    pub bg_surface_hover: Rgba,
    pub bg_elevated: Rgba,
    pub bg_sidebar: Rgba,
    pub bg_overlay: Rgba,
    pub bg_inset: Rgba,
    pub bg_inset_hover: Rgba,
    pub bg_button: Rgba,
    pub bg_button_hover: Rgba,
    pub accent: Rgba,
    pub accent_hover: Rgba,
    pub on_accent: Rgba,
    pub text_primary: Rgba,
    pub text_secondary: Rgba,
    pub text_muted: Rgba,
    pub text_faint: Rgba,
    pub text_disabled: Rgba,
    pub border_subtle: Rgba,
    pub border_popover: Rgba,
    pub scrollbar: Rgba,
    pub scrollbar_hover: Rgba,
    pub card_edge: Rgba,
    pub hl_faint: Rgba,
    pub hl_med: Rgba,
    pub hl_strong: Rgba,
    pub slider_track: Rgba,
    pub slider_fill: Rgba,
    pub slider_border: Rgba,
    pub success: Rgba,
    pub error: Rgba,
    pub warning: Rgba,
}

impl Global for DerivedTheme {}

impl DerivedTheme {
    pub fn global(cx: &App) -> &Self {
        cx.global::<Self>()
    }
}

pub fn derive_theme(accent: &str, bg_base: &str) -> DerivedTheme {
    let (_, _, bg_lightness) = hex_to_hsl(bg_base);
    let is_dark = bg_lightness < 50.0;
    let direction = if is_dark { 1.0 } else { -1.0 };

    let bg_elevated = shift_lightness(bg_base, 2.5 * direction);
    let bg_button = shift_lightness(bg_base, 14.0 * direction);
    let bg_button_hover = shift_lightness(bg_base, 19.0 * direction);
    let pick = |dark: Rgba, light: Rgba| if is_dark { dark } else { light };

    DerivedTheme {
        is_dark,
        bg_base: parse_hex(bg_base),
        bg_surface: shift_lightness(bg_base, 4.0 * direction),
        bg_surface_hover: shift_lightness(bg_base, 9.0 * direction),
        bg_elevated,
        bg_sidebar: shift_lightness(bg_base, -2.0),
        bg_overlay: shift_lightness(bg_base, -3.0),
        bg_inset: shift_lightness(bg_base, 7.0 * direction),
        bg_inset_hover: shift_lightness(bg_base, 11.0 * direction),
        bg_button,
        bg_button_hover,
        accent: parse_hex(accent),
        accent_hover: scale_brightness(accent, 0.88),
        on_accent: pick(parse_hex("#000000"), parse_hex("#ffffff")),
        text_primary: pick(parse_hex("#ffffff"), parse_hex("#111111")),
        text_secondary: pick(parse_hex("#b3b3b3"), parse_hex("#444444")),
        text_muted: pick(parse_hex("#a6a6a6"), parse_hex("#666666")),
        text_faint: parse_hex("#666666"),
        text_disabled: pick(parse_hex("#535353"), parse_hex("#aaaaaa")),
        border_subtle: pick(to_rgba(255, 255, 255, 0.06), to_rgba(0, 0, 0, 0.08)),
        border_popover: pick(to_rgba(255, 255, 255, 0.10), to_rgba(0, 0, 0, 0.12)),
        scrollbar: bg_button,
        scrollbar_hover: bg_button_hover,
        card_edge: pick(to_rgba(0, 0, 0, 0.0), to_rgba(0, 0, 0, 0.12)),
        hl_faint: pick(to_rgba(255, 255, 255, 0.04), to_rgba(0, 0, 0, 0.05)),
        hl_med: pick(to_rgba(255, 255, 255, 0.08), to_rgba(0, 0, 0, 0.07)),
        hl_strong: pick(to_rgba(255, 255, 255, 0.12), to_rgba(0, 0, 0, 0.10)),
        slider_track: pick(to_rgba(255, 255, 255, 0.15), to_rgba(0, 0, 0, 0.15)),
        slider_fill: pick(to_rgba(255, 255, 255, 0.65), to_rgba(0, 0, 0, 0.45)),
        slider_border: pick(bg_elevated, to_rgba(255, 255, 255, 0.35)),
        success: parse_hex("#1ed760"),
        error: parse_hex("#ff6666"),
        warning: parse_hex("#ffa726"),
    }
}

pub fn apply_theme(theme: Theme, cx: &mut App) {
    let derived = derive_theme(theme.accent, theme.bg_base);
    let mode = if derived.is_dark {
        ThemeMode::Dark
    } else {
        ThemeMode::Light
    };
    KitTheme::change(mode, None, cx);
    KitTheme::update(cx, |kit_theme| {
        kit_theme.font_family = SharedString::from(UI_FONT_FAMILY);
        kit_theme.font_size = px(16.);
        kit_theme.radius = px(6.);
        let colors = &mut kit_theme.colors;
        colors.background = derived.bg_base.into();
        colors.foreground = derived.text_primary.into();
        colors.border = derived.border_subtle.into();
        colors.input = derived.border_popover.into();
        colors.ring = derived.accent.into();
        colors.caret = derived.accent.into();
        colors.selection = derived.accent.alpha(0.4).into();
        colors.primary = derived.accent.into();
        colors.primary_hover = derived.accent_hover.into();
        colors.primary_active = derived.accent_hover.into();
        colors.primary_foreground = derived.on_accent.into();
        colors.secondary = derived.bg_button.into();
        colors.secondary_hover = derived.bg_button_hover.into();
        colors.secondary_active = derived.bg_button_hover.into();
        colors.secondary_foreground = derived.text_primary.into();
        colors.accent = derived.hl_med.into();
        colors.accent_foreground = derived.text_primary.into();
        colors.muted = derived.bg_surface.into();
        colors.muted_foreground = derived.text_muted.into();
        colors.popover = derived.bg_elevated.into();
        colors.popover_foreground = derived.text_primary.into();
        colors.sidebar = derived.bg_sidebar.into();
        colors.sidebar_foreground = derived.text_secondary.into();
        colors.sidebar_border = derived.border_subtle.into();
        colors.sidebar_accent = derived.hl_med.into();
        colors.sidebar_accent_foreground = derived.text_primary.into();
        colors.sidebar_primary = derived.accent.into();
        colors.sidebar_primary_foreground = derived.on_accent.into();
        colors.list = derived.bg_base.into();
        colors.list_hover = derived.hl_faint.into();
        colors.list_active = derived.hl_med.into();
        colors.list_even = derived.bg_base.into();
        colors.list_head = derived.bg_base.into();
        colors.scrollbar = derived.card_edge.into();
        colors.scrollbar_thumb = derived.scrollbar.into();
        colors.scrollbar_thumb_hover = derived.scrollbar_hover.into();
        colors.slider_bar = derived.accent.into();
        colors.slider_thumb = derived.text_primary.into();
        colors.progress_bar = derived.accent.into();
        colors.skeleton = derived.bg_surface_hover.into();
        colors.link = derived.accent.into();
        colors.link_hover = derived.accent_hover.into();
        colors.link_active = derived.accent_hover.into();
        colors.danger = derived.error.into();
        colors.success = derived.success.into();
        colors.warning = derived.warning.into();
    });
    cx.set_global(derived);
}

fn to_rgba(red: u8, green: u8, blue: u8, alpha: f32) -> Rgba {
    let hex = (u32::from(red) << 24) | (u32::from(green) << 16) | (u32::from(blue) << 8);
    let mut color = rgba(hex);
    color.a = alpha;
    color
}

fn parse_hex_channels(hex: &str) -> (u8, u8, u8) {
    let digits = hex.trim_start_matches('#');
    let parse_channel = |text: &str| u8::from_str_radix(text, 16).unwrap_or(0);
    if digits.len() == 3 {
        let doubled_digits: Vec<String> = digits.chars().map(|c| format!("{c}{c}")).collect();
        (
            parse_channel(&doubled_digits[0]),
            parse_channel(&doubled_digits[1]),
            parse_channel(&doubled_digits[2]),
        )
    } else {
        (
            parse_channel(digits.get(0..2).unwrap_or("0")),
            parse_channel(digits.get(2..4).unwrap_or("0")),
            parse_channel(digits.get(4..6).unwrap_or("0")),
        )
    }
}

fn parse_hex(hex: &str) -> Rgba {
    let (red, green, blue) = parse_hex_channels(hex);
    to_rgba(red, green, blue, 1.0)
}

fn hex_to_hsl(hex: &str) -> (f64, f64, f64) {
    let (red, green, blue) = parse_hex_channels(hex);
    let r = f64::from(red) / 255.0;
    let g = f64::from(green) / 255.0;
    let b = f64::from(blue) / 255.0;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    let lightness = (max + min) / 2.0;
    let mut saturation = 0.0;
    let mut hue = 0.0;
    if max != min {
        let delta = max - min;
        saturation = if lightness > 0.5 {
            delta / (2.0 - max - min)
        } else {
            delta / (max + min)
        };
        hue = if max == r {
            ((g - b) / delta + if g < b { 6.0 } else { 0.0 }) / 6.0
        } else if max == g {
            ((b - r) / delta + 2.0) / 6.0
        } else {
            ((r - g) / delta + 4.0) / 6.0
        };
    }
    (hue * 360.0, saturation * 100.0, lightness * 100.0)
}

fn hsl_to_rgba(hue: f64, saturation: f64, lightness: f64) -> Rgba {
    let s = saturation / 100.0;
    let l = lightness / 100.0;
    let chroma = (1.0 - (2.0 * l - 1.0).abs()) * s;
    let x = chroma * (1.0 - ((hue / 60.0) % 2.0 - 1.0).abs());
    let m = l - chroma / 2.0;
    let (r, g, b) = match hue {
        h if h < 60.0 => (chroma, x, 0.0),
        h if h < 120.0 => (x, chroma, 0.0),
        h if h < 180.0 => (0.0, chroma, x),
        h if h < 240.0 => (0.0, x, chroma),
        h if h < 300.0 => (x, 0.0, chroma),
        _ => (chroma, 0.0, x),
    };
    let to_channel = |v: f64| ((v + m) * 255.0).round() as u8;
    to_rgba(to_channel(r), to_channel(g), to_channel(b), 1.0)
}

fn shift_lightness(hex: &str, delta: f64) -> Rgba {
    let (hue, saturation, lightness) = hex_to_hsl(hex);
    hsl_to_rgba(hue, saturation, (lightness + delta).clamp(0.0, 100.0))
}

fn scale_brightness(hex: &str, factor: f64) -> Rgba {
    let (hue, saturation, lightness) = hex_to_hsl(hex);
    hsl_to_rgba(hue, saturation, (lightness * factor).clamp(0.0, 100.0))
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn typescale_rows_follow_the_role_order() {
        for (index, (role, _, _)) in TYPESCALE.iter().enumerate() {
            assert_eq!(*role as usize, index);
        }
    }

    #[test]
    fn typescale_weights_match_material_3_expressive() {
        let read_weights = |role: TypeRole| (role.weight().0, role.emphasized_weight().0);
        assert_eq!(read_weights(TypeRole::DisplayLarge), (400., 500.));
        assert_eq!(read_weights(TypeRole::HeadlineSmall), (400., 500.));
        assert_eq!(read_weights(TypeRole::TitleLarge), (400., 500.));
        assert_eq!(read_weights(TypeRole::TitleMedium), (500., 700.));
        assert_eq!(read_weights(TypeRole::TitleSmall), (500., 700.));
        assert_eq!(read_weights(TypeRole::BodySmall), (400., 500.));
        assert_eq!(read_weights(TypeRole::LabelLarge), (500., 700.));
        assert_eq!(read_weights(TypeRole::LabelSmall), (500., 700.));
    }

    #[test]
    fn default_theme_is_midnight_cyan() {
        assert_eq!(DEFAULT_THEME.name, "Midnight Cyan");
        assert_eq!(DEFAULT_THEME.accent, "#00FFFF");
        assert_eq!(DEFAULT_THEME.bg_base, "#020202");
    }

    #[test]
    fn preset_names_are_unique() {
        let mut names: Vec<_> = PRESET_THEMES.iter().map(|t| t.name).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), PRESET_THEMES.len());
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
}
