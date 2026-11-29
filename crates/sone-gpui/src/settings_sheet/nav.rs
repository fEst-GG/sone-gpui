use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use crate::appearance::{is_ring_visible, render_focus_ring, use_focus_handle};
use crate::appearance::{render_tracked_line, DerivedTheme, TypeRole};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TabId {
    Playback,
    Appearance,
    Scrobble,
    Discord,
    General,
    Network,
    Utilities,
    Mcp,
    Overlay,
}

impl TabId {
    pub fn label(self) -> &'static str {
        match self {
            Self::Playback => "Playback",
            Self::Appearance => "Appearance",
            Self::Scrobble => "Scrobbling",
            Self::Discord => "Discord",
            Self::General => "General",
            Self::Network => "Network",
            Self::Utilities => "Utilities",
            Self::Mcp => "MCP",
            Self::Overlay => "OBS Overlay",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Self::Playback => "settings-tab-playback",
            Self::Appearance => "settings-tab-appearance",
            Self::Scrobble => "settings-tab-scrobble",
            Self::Discord => "settings-tab-discord",
            Self::General => "settings-tab-general",
            Self::Network => "settings-tab-network",
            Self::Utilities => "settings-tab-utilities",
            Self::Mcp => "settings-tab-mcp",
            Self::Overlay => "settings-tab-overlay",
        }
    }

    fn icon(self) -> &'static str {
        match self {
            Self::Playback => "icons/volume-2.svg",
            Self::Appearance => "icons/palette.svg",
            Self::Scrobble => "icons/radio.svg",
            Self::Discord => "icons/discord.svg",
            Self::General => "icons/app-window.svg",
            Self::Network => "icons/globe.svg",
            Self::Utilities => "icons/file-text.svg",
            Self::Mcp => "icons/cpu.svg",
            Self::Overlay => "icons/tv-minimal.svg",
        }
    }
}

pub const GROUPS: [(&str, &[TabId]); 3] = [
    ("Experience", &[TabId::Playback, TabId::Appearance]),
    (
        "Integrations",
        &[TabId::Scrobble, TabId::Discord, TabId::Mcp, TabId::Overlay],
    ),
    (
        "System",
        &[TabId::General, TabId::Network, TabId::Utilities],
    ),
];

pub fn render_group_label(label: &str, is_first: bool, theme: &DerivedTheme) -> Div {
    div()
        .px(px(11.))
        .mt(px(if is_first { 2. } else { 14. }))
        .mb_1()
        .font_weight(TypeRole::LabelLarge.emphasized_weight())
        .text_color(theme.text_faint)
        .child(render_tracked_line(&label.to_uppercase(), 9.5, 0.1158))
}

type TabHandler = Box<dyn Fn(TabId, &mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct NavTab {
    tab: TabId,
    is_active: bool,
    on_select: TabHandler,
}

impl NavTab {
    pub fn new(
        tab: TabId,
        is_active: bool,
        on_select: impl Fn(TabId, &mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            tab,
            is_active,
            on_select: Box::new(on_select),
        }
    }
}

impl RenderOnce for NavTab {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        let tab = self.tab;
        let key = tab.key();
        let focus_handle = use_focus_handle(key, "focus", window, cx);
        let is_ringed = is_ring_visible(&focus_handle, window);
        let hover_bg = theme.bg_inset.alpha(0.5);
        let color = match self.is_active {
            true => theme.accent,
            false => theme.text_secondary,
        };
        div()
            .id(key)
            .debug_selector(move || key.to_string())
            .relative()
            .flex()
            .items_center()
            .gap_3()
            .px(px(13.))
            .py(px(10.))
            .rounded_md()
            .text_size(px(14.))
            .font_weight(TypeRole::BodyMedium.weight())
            .text_color(color)
            .track_focus(&focus_handle)
            .map(|this| match self.is_active {
                true => this.bg(theme.accent.alpha(0.1)),
                false => this.hover(move |style| style.bg(hover_bg)),
            })
            .when(self.is_active, |this| {
                this.child(
                    div()
                        .absolute()
                        .left_0()
                        .top_2()
                        .bottom_2()
                        .w(px(2.5))
                        .debug_selector(move || format!("{key}-strip"))
                        .rounded_full()
                        .bg(theme.accent),
                )
            })
            .child(
                svg()
                    .path(tab.icon())
                    .size(px(17.))
                    .flex_shrink_0()
                    .text_color(color),
            )
            .child(tab.label())
            .when(is_ringed, |this| {
                this.child(render_focus_ring(0., 6., &theme))
            })
            .on_click(move |_, window, cx| (self.on_select)(tab, window, cx))
    }
}
