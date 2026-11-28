use gpui_kit::Rgba;

use crate::appearance::DerivedTheme;

fn format_color(color: Rgba) -> String {
    let channel = |value: f32| (value.clamp(0., 1.) * 255.).round() as u8;
    let (red, green, blue) = (channel(color.r), channel(color.g), channel(color.b));
    match color.a >= 1. {
        true => format!("#{red:02X}{green:02X}{blue:02X}"),
        false => format!("rgba({red},{green},{blue},{:.2})", color.a),
    }
}

pub(super) fn format_theme_css(theme: &DerivedTheme) -> String {
    let variables = [
        ("bg-base", theme.bg_base),
        ("bg-elevated", theme.bg_elevated),
        ("bg-inset", theme.bg_inset),
        ("accent", theme.accent),
        ("accent-hover", theme.accent_hover),
        ("on-accent", theme.on_accent),
        ("text-primary", theme.text_primary),
        ("text-secondary", theme.text_secondary),
        ("text-muted", theme.text_muted),
        ("text-faint", theme.text_faint),
        ("border-subtle", theme.border_subtle),
        ("slider-fill", theme.slider_fill),
        ("slider-track", theme.slider_track),
    ];
    let lines: Vec<String> = variables
        .into_iter()
        .map(|(name, color)| format!("  --th-{name}: {};", format_color(color)))
        .collect();
    format!(":root {{\n{}\n}}", lines.join("\n"))
}
