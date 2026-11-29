use std::time::Instant;

use gpui_kit::*;

use super::class_change::HeldMode;
use super::Sidebar;
use crate::animation::Motion;
use crate::appearance::DerivedTheme;
use crate::redraw::render_cached;
use crate::window_layout::Shell;

impl Sidebar {
    pub(super) fn hide(
        &mut self,
        previous_mode: HeldMode,
        motion: Motion,
        now: Instant,
        cx: &mut Context<Self>,
    ) {
        self.settle(now);
        self.width.jump_to(self.target_width(), now);
        self.held_mode = Some(previous_mode);
        self._switch_task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(motion.duration()).await;
            this.update(cx, |this, cx| {
                this.held_mode = None;
                this._switch_task = None;
                cx.notify();
            })
            .ok();
        }));
        cx.notify();
    }
}

pub fn render_leaving_sidebar(
    sidebar: &Entity<Sidebar>,
    progress: f32,
    bottom_inset: f32,
    window: &Window,
    cx: &App,
) -> Option<Div> {
    let state = sidebar.read(cx);
    let held_mode = state
        .held_mode
        .filter(|_| state.layout.shell() != Shell::Desktop)?;
    let theme = DerivedTheme::global(cx);
    (progress > 0.).then(|| {
        div()
            .debug_selector(|| "sidebar-leaving".into())
            .absolute()
            .top_0()
            .bottom(px(bottom_inset))
            .left_0()
            .w(px(held_mode.width))
            .child(render_cached(sidebar.clone(), window).size_full())
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .bg(theme.bg_base)
                    .opacity(1. - progress),
            )
            .child(div().absolute().inset_0().occlude())
    })
}
