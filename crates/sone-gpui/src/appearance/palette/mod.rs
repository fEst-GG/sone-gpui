use gpui_kit::{rgba, App, Global, Rgba};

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
mod tests;
