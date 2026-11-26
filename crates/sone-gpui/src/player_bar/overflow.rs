use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::drawer_buttons::{is_tab_active, toggle_tab};
use super::mini_button::{toggle_mini_player, tooltip_for};
use super::quality_badge::QualityBadge;
use super::{open_maximized_player, PlayerBar};
use crate::appearance::DerivedTheme;
use crate::icon_button::IconButton;
use crate::now_playing::DrawerTab;
use crate::popup_menu::{render_menu_panel, MenuRow};
use crate::signal_path::SignalPathPanel;
use crate::window_layout::LayoutClass;

const MENU_MIN_WIDTH: f32 = 200.;
const MENU_GAP: f32 = 6.;
pub(super) const BUTTON_SIZE: f32 = 28.;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct BarLayout {
    pub is_compact: bool,
    pub has_inline_badge: bool,
    pub has_track_actions: bool,
}

impl BarLayout {
    pub fn for_class(class: LayoutClass) -> Self {
        Self {
            is_compact: class != LayoutClass::Wide,
            has_inline_badge: class >= LayoutClass::Rail,
            has_track_actions: class >= LayoutClass::Rail,
        }
    }
}

impl PlayerBar {
    pub(super) fn render_overflow_menu(
        &self,
        badge: Option<&QualityBadge>,
        has_track: bool,
        is_mini_player_open: bool,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let button = IconButton::new("player-overflow", "icons/ellipsis.svg")
            .size(BUTTON_SIZE)
            .with_active(self.is_overflow_open)
            .tooltip("More options")
            .on_click(cx.listener(|this, _, _, cx| {
                this.is_overflow_open = !this.is_overflow_open;
                cx.notify();
            }));
        div()
            .relative()
            .flex_shrink_0()
            .child(self.overflow_bounds.probe())
            .child(button)
            .when(self.is_overflow_open, |this| {
                let panel = render_menu_panel(theme)
                    .id("player-overflow-menu")
                    .min_w(px(MENU_MIN_WIDTH))
                    .py_1()
                    .on_mouse_down_out(cx.listener(|this, event: &MouseDownEvent, _, cx| {
                        if this.overflow_bounds.contains(&event.position) {
                            return;
                        }
                        this.is_overflow_open = false;
                        cx.notify();
                    }))
                    .child(self.render_tab_row(DrawerTab::Lyrics, "Lyrics", cx))
                    .child(self.render_tab_row(DrawerTab::Queue, "Play queue", cx))
                    .when_some(badge, |this, badge| {
                        this.child(self.render_badge_row(badge, cx))
                    })
                    .when(has_track, |this| {
                        this.child(self.render_mini_player_row(is_mini_player_open, cx))
                            .child(
                                MenuRow::new("overflow-maximize", "Fullscreen player")
                                    .selector("overflow-maximize")
                                    .icon("icons/maximize-2.svg")
                                    .on_click(
                                        self.close_after(|_, cx| open_maximized_player(cx), cx),
                                    ),
                            )
                    });
                this.child(
                    deferred(
                        div()
                            .absolute()
                            .bottom_full()
                            .right_0()
                            .pb(px(MENU_GAP))
                            .child(panel),
                    )
                    .with_priority(1),
                )
            })
    }

    fn render_tab_row(
        &self,
        tab: DrawerTab,
        label: &'static str,
        cx: &mut Context<Self>,
    ) -> MenuRow {
        let is_active = is_tab_active(tab, cx);
        let id = format!("overflow-drawer-{}", tab.label());
        MenuRow::new(SharedString::from(id.clone()), label)
            .selector(id)
            .icon(tab.icon())
            .with_selected(is_active)
            .on_click(self.close_after(move |_, cx| toggle_tab(tab, cx), cx))
    }

    fn render_mini_player_row(&self, is_open: bool, cx: &mut Context<Self>) -> MenuRow {
        MenuRow::new("overflow-mini-player", tooltip_for(is_open))
            .selector("overflow-mini-player")
            .icon("icons/picture-in-picture-2.svg")
            .with_selected(is_open)
            .on_click(self.close_after(|_, cx| toggle_mini_player(cx), cx))
    }

    fn render_badge_row(&self, badge: &QualityBadge, cx: &mut Context<Self>) -> MenuRow {
        MenuRow::new("overflow-quality", badge.label)
            .selector("overflow-quality")
            .accessory(badge.detail.clone())
            .on_click(self.close_after(
                |_, cx| SignalPathPanel::global(cx).update(cx, |panel, cx| panel.open(cx)),
                cx,
            ))
    }

    fn close_after(
        &self,
        action: impl Fn(&mut Window, &mut App) + 'static,
        cx: &mut Context<Self>,
    ) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
        let player_bar = cx.entity();
        move |_, window, cx| {
            action(window, cx);
            player_bar.update(cx, |this, cx| {
                this.is_overflow_open = false;
                cx.notify();
            });
        }
    }
}
