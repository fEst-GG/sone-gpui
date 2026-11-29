mod color;
mod cover_glow;
mod easing;
mod focus_ring;
mod font;
mod loved_gradient;
mod palette;
mod popover;
mod presets;
mod scroll_gutter;
mod scrollbar;
mod store;
mod tracked_text;
mod typescale;
mod watch;

use gpui_kit::component::scroll::ScrollbarMode;
use gpui_kit::component::theme::{Theme as KitTheme, ThemeMode};
use gpui_kit::{px, App, Global, SharedString};

pub use color::blend_colors;
pub use cover_glow::cover_glow;
pub(crate) use easing::cubic_bezier;
pub use easing::{
    ease_accelerate, ease_drawer, ease_emphasized, ease_in_out, ease_out, ease_standard,
};
pub use focus_ring::{is_ring_visible, render_focus_ring, use_focus_handle};
pub use font::{new_tooltip, open_window, ui_font};
pub use loved_gradient::render_loved_icon;
pub use palette::{derive_theme, DerivedTheme};
pub use popover::render_popover;
#[cfg(test)]
pub use presets::Theme;
pub use presets::{DEFAULT_THEME, PRESET_THEMES};
pub use scroll_gutter::ScrollGutter;
pub use scrollbar::{has_overflow, render_scrollbar, SCROLLBAR_WIDTH};
pub use store::ThemeStore;
pub use tracked_text::{render_tracked_line, render_tracked_text};
pub use typescale::TypeRole;
pub use watch::{ThemeReloaded, ThemeWatcher};

pub const UI_FONT_FAMILY: &str = "Google Sans";

pub struct ActiveColors {
    pub accent: String,
    pub bg_base: String,
}

impl Global for ActiveColors {}

impl ActiveColors {
    pub fn read(cx: &App) -> Self {
        match cx.try_global::<Self>() {
            Some(colors) => Self {
                accent: colors.accent.clone(),
                bg_base: colors.bg_base.clone(),
            },
            None => Self {
                accent: DEFAULT_THEME.accent.to_string(),
                bg_base: DEFAULT_THEME.bg_base.to_string(),
            },
        }
    }
}

#[cfg(test)]
pub fn apply_theme(theme: Theme, cx: &mut App) {
    apply_colors(theme.accent, theme.bg_base, cx);
}

pub fn apply_colors(accent: &str, bg_base: &str, cx: &mut App) {
    let derived = palette::derive_theme(accent, bg_base);
    let mode = if derived.is_dark {
        ThemeMode::Dark
    } else {
        ThemeMode::Light
    };
    KitTheme::change(mode, None, cx);
    KitTheme::update(cx, |kit_theme| {
        kit_theme.font_family = SharedString::from(UI_FONT_FAMILY);
        kit_theme.scrollbar_mode = ScrollbarMode::Always;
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
        colors.muted_foreground = derived.text_faint.into();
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
    cx.set_global(ActiveColors {
        accent: accent.to_string(),
        bg_base: bg_base.to_string(),
    });
    cx.set_global(derived);
}
