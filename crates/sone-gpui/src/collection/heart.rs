use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use serde_json::Value;
use tidal_client::tidal_api::{FavoriteKind, TidalTrack};

use super::{toggle_favorite, toggle_favorite_with_notice, Library};
use crate::appearance::DerivedTheme;
use crate::playback::is_video;

const PRESSED_SCALE: f32 = 0.9;

#[derive(Clone)]
pub struct HeartTarget {
    pub kind: FavoriteKind,
    pub id: String,
    pub item: Option<Value>,
}

impl HeartTarget {
    pub fn for_track(track: &TidalTrack) -> Self {
        let kind = if is_video(track) {
            FavoriteKind::Video
        } else {
            FavoriteKind::Track
        };
        Self {
            kind,
            id: track.id.to_string(),
            item: serde_json::to_value(track).ok(),
        }
    }
}

impl HeartTarget {
    pub fn is_favorite(&self, cx: &App) -> bool {
        Library::global(cx)
            .read(cx)
            .is_favorite(self.kind, &self.id)
    }

    pub fn toggle_with_notice(&self, cx: &mut App) {
        toggle_favorite_with_notice(
            self.kind,
            &self.id,
            self.item.clone(),
            describe_heart_failure(self.kind),
            DRAWER_NOTICES,
            cx,
        );
    }

    pub fn toggle(&self, cx: &mut App) {
        toggle_favorite(
            self.kind,
            &self.id,
            self.item.clone(),
            describe_heart_failure(self.kind),
            cx,
        );
    }
}

const DRAWER_NOTICES: (&str, &str) = ("Added to Loved tracks", "Removed from Loved tracks");

fn describe_heart_failure(kind: FavoriteKind) -> &'static str {
    match kind {
        FavoriteKind::Track => "Failed to update Loved tracks",
        FavoriteKind::Video => "Failed to update favorite videos",
        _ => "Failed to update library",
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum HeartStyle {
    Row,
    PlayerBar,
    Maximized,
    Card,
    Drawer,
}

#[derive(IntoElement)]
pub struct HeartButton {
    id: ElementId,
    target: HeartTarget,
    icon_size: f32,
    padding: f32,
    style: HeartStyle,
}

impl HeartButton {
    pub fn for_row(id: impl Into<ElementId>, target: HeartTarget) -> Self {
        Self {
            id: id.into(),
            target,
            icon_size: 18.,
            padding: 6.,
            style: HeartStyle::Row,
        }
    }

    pub fn for_player_bar(id: impl Into<ElementId>, target: HeartTarget) -> Self {
        Self {
            id: id.into(),
            target,
            icon_size: 16.,
            padding: 0.,
            style: HeartStyle::PlayerBar,
        }
    }

    pub fn for_maximized(id: impl Into<ElementId>, target: HeartTarget, icon_size: f32) -> Self {
        Self {
            id: id.into(),
            target,
            icon_size,
            padding: 0.,
            style: HeartStyle::Maximized,
        }
    }

    pub fn for_drawer(id: impl Into<ElementId>, target: HeartTarget) -> Self {
        Self {
            id: id.into(),
            target,
            icon_size: 15.,
            padding: 6.5,
            style: HeartStyle::Drawer,
        }
    }

    pub fn for_card(id: impl Into<ElementId>, target: HeartTarget) -> Self {
        Self {
            id: id.into(),
            target,
            icon_size: 16.,
            padding: 8.,
            style: HeartStyle::Card,
        }
    }
}

impl RenderOnce for HeartButton {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        let is_favorite = self.target.is_favorite(cx);
        let is_pressed = window.use_keyed_state(self.id.clone(), cx, |_, _| false);
        let is_shrunk = matches!(self.style, HeartStyle::PlayerBar | HeartStyle::Maximized)
            && *is_pressed.read(cx);
        let icon_size = if is_shrunk {
            self.icon_size * PRESSED_SCALE
        } else {
            self.icon_size
        };
        let idle_color = match self.style {
            HeartStyle::PlayerBar => theme.text_faint,
            HeartStyle::Maximized if theme.is_dark => theme.text_faint,
            HeartStyle::Maximized => theme.text_secondary,
            HeartStyle::Card => rgb(0xffffff),
            HeartStyle::Row => theme.text_muted,
            HeartStyle::Drawer => theme.text_disabled,
        };
        let is_drawer = self.style == HeartStyle::Drawer;
        let (icon, color, title) = if is_favorite {
            (
                "icons/heart-filled.svg",
                theme.accent,
                if is_drawer {
                    "Remove from Loved tracks"
                } else {
                    "Remove from favorites"
                },
            )
        } else {
            (
                "icons/heart.svg",
                idle_color,
                if is_drawer {
                    "Add to Loved tracks"
                } else {
                    "Add to favorites"
                },
            )
        };
        let hover_background = theme.border_subtle;
        let hover_color = theme.text_primary;
        let group = SharedString::from(format!("heart-{}", self.id));
        let selector = format!("heart-{}-{is_favorite}", self.target.id);
        let (press, release) = (is_pressed.clone(), is_pressed.clone());
        let (leave, target) = (is_pressed, self.target);
        div()
            .id(self.id)
            .debug_selector(|| selector)
            .group(group.clone())
            .p(px(self.padding))
            .flex_shrink_0()
            .rounded_full()
            .cursor_pointer()
            .when(self.style == HeartStyle::Card, |this| {
                this.bg(rgba(0x00000080))
                    .hover(|style| style.bg(rgba(0x000000b3)))
            })
            .when(self.style == HeartStyle::Drawer, |this| {
                this.hover(move |style| style.bg(hover_background))
            })
            .when(
                !matches!(
                    self.style,
                    HeartStyle::PlayerBar | HeartStyle::Maximized | HeartStyle::Card
                ),
                |this| this.tooltip(move |window, cx| Tooltip::new(title).build(window, cx)),
            )
            .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                press.update(cx, |is_pressed, cx| {
                    *is_pressed = true;
                    cx.notify();
                });
            })
            .on_mouse_up(MouseButton::Left, move |_, _, cx| {
                release.update(cx, |is_pressed, cx| {
                    *is_pressed = false;
                    cx.notify();
                });
            })
            .on_mouse_up_out(MouseButton::Left, move |_, _, cx| {
                leave.update(cx, |is_pressed, cx| {
                    if *is_pressed {
                        *is_pressed = false;
                        cx.notify();
                    }
                });
            })
            .on_click(move |_, _, cx| {
                cx.stop_propagation();
                if is_drawer {
                    target.toggle_with_notice(cx);
                } else {
                    target.toggle(cx);
                }
            })
            .child(
                div()
                    .size(px(self.icon_size))
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        svg().path(icon).size(px(icon_size)).text_color(color).when(
                            !is_favorite && self.style != HeartStyle::Card,
                            |this| {
                                this.group_hover(group, move |style| style.text_color(hover_color))
                            },
                        ),
                    ),
            )
    }
}

#[cfg(test)]
mod tests {
    use tidal_client::tidal_api::FavoriteKind;

    use super::describe_heart_failure;

    #[test]
    fn a_failed_heart_names_what_it_tried_to_change() {
        assert_eq!(
            describe_heart_failure(FavoriteKind::Track),
            "Failed to update Loved tracks"
        );
        assert_eq!(
            describe_heart_failure(FavoriteKind::Video),
            "Failed to update favorite videos"
        );
        assert_eq!(
            describe_heart_failure(FavoriteKind::Album),
            "Failed to update library"
        );
    }
}
