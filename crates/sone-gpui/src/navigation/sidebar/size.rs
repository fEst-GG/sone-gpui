use std::time::Duration;

use gpui_kit::*;
use serde_json::json;

use super::Sidebar;
use crate::animation::{Curve, Motion, Transition};
use crate::collection::Library;
use crate::navigation::AppView;
use crate::window_layout::{HeightChange, LayoutClass, Shell};

pub(super) const COLLAPSED_PREFERENCE: &str = "sidebar-collapsed";
pub(super) const WIDTH_PREFERENCE: &str = "sidebar-width";
const BORDER_WIDTH: f32 = 1.;
pub(super) const WIDTH_DURATION: Duration = Duration::from_millis(300);
pub(super) const COLLAPSED_WIDTH: f32 = 60.;
const DEFAULT_WIDTH: f32 = 280.;
pub(super) const MIN_WIDTH: f32 = 240.;
const MAX_WIDTH: f32 = 640.;
const COLLAPSE_THRESHOLD: f32 = 180.;
const EXPANDED_THRESHOLD: f32 = 480.;
const EXPANDED_WIDTH: f32 = 560.;
const PERSIST_DELAY: Duration = Duration::from_millis(300);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SidebarMode {
    Collapsed,
    Default,
    Expanded,
    Fullscreen,
}

impl SidebarMode {
    pub fn is_rail(self) -> bool {
        matches!(self, SidebarMode::Collapsed | SidebarMode::Fullscreen)
    }

    pub fn has_columns(self) -> bool {
        matches!(self, SidebarMode::Expanded | SidebarMode::Fullscreen)
    }
}

pub(super) fn clamp_width(width: f32) -> f32 {
    width.clamp(MIN_WIDTH, MAX_WIDTH)
}

pub(super) fn default_width() -> f32 {
    DEFAULT_WIDTH
}

impl Sidebar {
    pub fn mode(&self) -> SidebarMode {
        match (self.is_fullscreen, self.is_collapsed) {
            (true, _) => SidebarMode::Fullscreen,
            (false, true) => SidebarMode::Collapsed,
            (false, false) if self.open_width >= EXPANDED_THRESHOLD => SidebarMode::Expanded,
            (false, false) => SidebarMode::Default,
        }
    }

    pub fn shown_mode(&self) -> SidebarMode {
        if self.is_library_page() {
            return SidebarMode::Fullscreen;
        }
        match (self.layout, self.is_peeking) {
            (LayoutClass::Narrow, _) if self.is_collapsed => SidebarMode::Collapsed,
            (LayoutClass::Narrow, _) | (LayoutClass::Rail, true) => SidebarMode::Default,
            (LayoutClass::Rail, false) => SidebarMode::Collapsed,
            _ => self.mode(),
        }
    }

    pub fn is_fullscreen(&self) -> bool {
        self.shown_mode() == SidebarMode::Fullscreen
    }

    pub(super) fn is_library_page(&self) -> bool {
        self.current_view == AppView::Library
    }

    pub(super) fn is_adapted(&self) -> bool {
        matches!(self.layout, LayoutClass::Narrow | LayoutClass::Rail)
    }

    pub(super) fn is_rail(&self) -> bool {
        self.rendered_mode().is_rail()
    }

    pub(super) fn target_width(&self) -> f32 {
        if self.layout.shell() != Shell::Desktop {
            return 0.;
        }
        match (self.shown_mode().is_rail(), self.is_adapted()) {
            (true, _) => COLLAPSED_WIDTH,
            (false, true) => MIN_WIDTH,
            (false, false) => self.open_width,
        }
    }

    pub(super) fn sync_panel(&self, cx: &mut Context<Self>) {
        let can_collapse = !self.is_library_page();
        let (mode, can_resize) = (self.rendered_mode(), can_collapse && !self.is_adapted());
        let is_compact = self.is_compact();
        let list_width = self.layout_width() - BORDER_WIDTH;
        self.panel.update(cx, |panel, cx| {
            panel.set_compact(is_compact, cx);
            panel.set_resizable(can_resize, cx);
            panel.set_collapsible(can_collapse, cx);
            panel.set_mode(mode, list_width, cx)
        });
    }

    pub(super) fn is_compact(&self) -> bool {
        self.is_cramped && !self.layout.uses_mobile_shell() && !self.is_fullscreen()
    }

    pub(super) fn set_cramped(
        &mut self,
        is_cramped: bool,
        change: Option<HeightChange>,
        cx: &mut Context<Self>,
    ) {
        if self.is_cramped == is_cramped {
            return;
        }
        let was_compact = self.is_compact();
        self.is_cramped = is_cramped;
        self.sync_panel(cx);
        if was_compact != self.is_compact() {
            self.veil_cramped_panel(change, cx);
        }
        cx.notify();
    }

    pub(super) fn apply_mode(&mut self, cx: &mut Context<Self>) {
        if self.layout.shell() != Shell::Desktop {
            self.sync_panel(cx);
            cx.notify();
            return;
        }
        let now = cx.background_executor().now();
        let is_clipped = self.is_clipped(now);
        self.settle(now);
        self.is_slot_clipped = is_clipped;
        self.sync_panel(cx);
        let width = self.target_width();
        self.width.retarget(width, Motion::read(cx), now);
        cx.notify();
    }

    pub fn toggle_collapsed(&mut self, cx: &mut Context<Self>) {
        if self.layout == LayoutClass::Rail {
            self.is_peeking = !self.is_peeking;
            self.apply_mode(cx);
            return;
        }
        self._persist_task = None;
        match (self.is_fullscreen, self.is_collapsed) {
            (true, _) => self.is_fullscreen = false,
            (false, is_collapsed) => self.is_collapsed = !is_collapsed,
        }
        self.apply_mode(cx);
        self.persist(COLLAPSED_PREFERENCE, json!(self.is_collapsed), cx);
    }

    pub fn toggle_enlarged(&mut self, cx: &mut Context<Self>) {
        if self.is_adapted() {
            return;
        }
        self._persist_task = None;
        match self.mode() {
            SidebarMode::Expanded => self.open_width = DEFAULT_WIDTH,
            SidebarMode::Default => self.open_width = EXPANDED_WIDTH,
            SidebarMode::Collapsed | SidebarMode::Fullscreen => return,
        }
        self.apply_mode(cx);
        self.persist(WIDTH_PREFERENCE, json!(self.open_width), cx);
    }

    pub fn widen(&mut self, cx: &mut Context<Self>) {
        match self.shown_mode() {
            SidebarMode::Collapsed => self.toggle_collapsed(cx),
            SidebarMode::Default => self.toggle_enlarged(cx),
            SidebarMode::Expanded | SidebarMode::Fullscreen => {}
        }
    }

    pub fn narrow(&mut self, cx: &mut Context<Self>) {
        match self.shown_mode() {
            SidebarMode::Fullscreen | SidebarMode::Default => self.toggle_collapsed(cx),
            SidebarMode::Expanded => self.toggle_enlarged(cx),
            SidebarMode::Collapsed => {}
        }
    }

    pub fn toggle_fullscreen(&mut self, cx: &mut Context<Self>) {
        if self.is_adapted() && !self.is_fullscreen {
            return;
        }
        self._persist_task = None;
        self.is_fullscreen = !self.is_fullscreen;
        let was_collapsed = self.is_collapsed;
        if self.is_fullscreen {
            self.is_collapsed = false;
        }
        self.apply_mode(cx);
        if was_collapsed != self.is_collapsed {
            self.persist(COLLAPSED_PREFERENCE, json!(false), cx);
        }
    }

    pub fn leave_fullscreen(&mut self, cx: &mut Context<Self>) {
        if self.is_fullscreen {
            self.toggle_fullscreen(cx);
        }
    }

    pub(super) fn drag_to(&mut self, width: f32, cx: &mut Context<Self>) {
        if self.is_adapted() {
            return;
        }
        self.is_collapsed = width < COLLAPSE_THRESHOLD;
        if !self.is_collapsed {
            self.open_width = clamp_width(width);
        }
        self.sync_panel(cx);
        self.width = Transition::new(self.target_width(), WIDTH_DURATION, Curve::InOut);
        let (collapsed, open_width) = (self.is_collapsed, self.open_width);
        self._persist_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(PERSIST_DELAY).await;
            this.update(cx, |this, cx| {
                this.persist(WIDTH_PREFERENCE, json!(open_width), cx);
                this.persist(COLLAPSED_PREFERENCE, json!(collapsed), cx);
            })
            .ok();
        }));
        self.is_resizing = true;
        cx.notify();
    }

    fn persist(&self, key: &'static str, value: serde_json::Value, cx: &mut Context<Self>) {
        let collection = Library::global(cx).read(cx).collection().clone();
        cx.background_executor()
            .spawn(async move {
                if let Err(e) = collection.store().set_preference(key, &value) {
                    log::warn!("[sidebar] {e}");
                }
            })
            .detach();
    }

    pub(super) fn restore_size(&mut self, cx: &mut Context<Self>) {
        let collection = Library::global(cx).read(cx).collection().clone();
        let read_task = cx.background_executor().spawn(async move {
            let store = collection.store();
            (
                store.preference(COLLAPSED_PREFERENCE),
                store.preference(WIDTH_PREFERENCE),
            )
        });
        self._restore_task = Some(cx.spawn(async move |this, cx| {
            let (collapsed, width) = read_task.await;
            this.update(cx, |this, cx| {
                match collapsed {
                    Ok(value) => {
                        this.is_collapsed = value.and_then(|value| value.as_bool()).unwrap_or(false)
                    }
                    Err(e) => log::warn!("[sidebar] {e}"),
                }
                match width {
                    Ok(value) => {
                        let stored_width = value.and_then(|value| value.as_f64());
                        this.open_width =
                            stored_width.map_or(DEFAULT_WIDTH, |w| clamp_width(w as f32));
                    }
                    Err(e) => log::warn!("[sidebar] {e}"),
                }
                this.sync_panel(cx);
                this.width = Transition::new(this.target_width(), WIDTH_DURATION, Curve::InOut);
                cx.notify();
            })
            .ok();
        }));
    }
}
