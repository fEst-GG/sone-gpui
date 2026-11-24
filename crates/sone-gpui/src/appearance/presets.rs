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

impl Theme {
    const fn new(name: &'static str, accent: &'static str, bg_base: &'static str) -> Self {
        Self {
            name,
            accent,
            bg_base,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{DEFAULT_THEME, PRESET_THEMES};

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
}
