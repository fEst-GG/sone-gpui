use std::time::{Duration, Instant};

use gpui_kit::*;

use crate::appearance::{render_scrollbar, DerivedTheme, ScrollGutter};
use crate::collection::Library;
use crate::offline::Downloads;
use crate::pages::measure::ContentWidth;
use crate::pages::{CurrentUser, PageScroll};
use crate::playback::Player;
use crate::smooth_scroll::SmoothScroll;
use crate::window_layout::AdaptiveLayout;

const SCROLL_RESTORE_TIMEOUT: Duration = Duration::from_secs(15);
const SCROLL_RESTORE_SETTLED_FRAMES: u32 = 30;
const SCROLL_EPSILON: f32 = 0.5;

struct PendingRestore {
    target: f32,
    started_at: Instant,
    is_applied: bool,
    is_clamped: bool,
    settled_frames: u32,
}

pub enum PageContent {
    Scrolled(AnyView),
    SelfScrolled {
        view: AnyView,
        scroll_handle: ScrollHandle,
    },
}

pub struct PageArea {
    content: Option<PageContent>,
    scroll: PageScroll,
    smooth_scroll: SmoothScroll,
    gutter: ScrollGutter,
    pending_restore: Option<PendingRestore>,
    _observations: [Subscription; 5],
}

impl PageArea {
    pub fn new(player: &Entity<Player>, cx: &mut Context<Self>) -> Self {
        let scroll = PageScroll(ScrollHandle::new());
        let adaptive_layout = AdaptiveLayout::global(cx);
        Self {
            content: None,
            smooth_scroll: SmoothScroll::new(&scroll.0),
            scroll,
            gutter: ScrollGutter::default(),
            pending_restore: None,
            _observations: [
                cx.observe(player, |_, _, cx| cx.notify()),
                cx.observe(&Library::global(cx), |_, _, cx| cx.notify()),
                cx.observe(&Downloads::global(cx), |_, _, cx| cx.notify()),
                cx.observe_global::<CurrentUser>(|_, cx| cx.notify()),
                cx.observe(&adaptive_layout, |_, _, cx| cx.notify()),
            ],
        }
    }

    pub fn page_scroll(&self) -> &PageScroll {
        &self.scroll
    }

    pub fn scroll_handle(&self) -> &ScrollHandle {
        match &self.content {
            Some(PageContent::SelfScrolled { scroll_handle, .. }) => scroll_handle,
            Some(PageContent::Scrolled(_)) | None => &self.scroll.0,
        }
    }

    pub fn is_restoring_scroll(&self) -> bool {
        self.pending_restore.is_some()
    }

    pub fn show(&mut self, content: Option<PageContent>, cx: &mut Context<Self>) {
        if matches!(content, Some(PageContent::Scrolled(_))) {
            self.scroll.0.set_offset(point(px(0.), px(0.)));
            self.gutter.unpin();
        }
        self.content = content;
        cx.notify();
    }

    pub fn restore_scroll_to(&mut self, offset: f32, cx: &mut Context<Self>) {
        self.pending_restore = (offset > 0.).then(|| PendingRestore {
            target: offset,
            started_at: cx.background_executor().now(),
            is_applied: false,
            is_clamped: false,
            settled_frames: 0,
        });
        cx.notify();
    }

    fn advance_restore(&mut self, now: Instant, window: &Window) {
        let Some(mut restore) = self.pending_restore.take() else {
            return;
        };
        if now.saturating_duration_since(restore.started_at) > SCROLL_RESTORE_TIMEOUT {
            return;
        }
        let handle = self.scroll_handle().clone();
        let offset = -f32::from(handle.offset().y);
        let max_offset = f32::from(handle.max_offset().y);
        let is_reachable = max_offset >= restore.target;
        if !restore.is_applied {
            if offset != 0. {
                return;
            }
            if is_reachable {
                handle.set_offset(point(px(0.), px(-restore.target)));
                restore.is_applied = true;
            }
        } else if (offset - restore.target).abs() < SCROLL_EPSILON {
            restore.is_clamped = false;
            restore.settled_frames += 1;
            if restore.settled_frames >= SCROLL_RESTORE_SETTLED_FRAMES {
                return;
            }
        } else if restore.is_clamped && is_reachable {
            handle.set_offset(point(px(0.), px(-restore.target)));
            restore.is_clamped = false;
            restore.settled_frames = 0;
        } else if !is_reachable && (offset - max_offset).abs() < SCROLL_EPSILON {
            restore.is_clamped = true;
            restore.settled_frames = 0;
        } else {
            return;
        }
        self.pending_restore = Some(restore);
        window.request_animation_frame();
    }

    fn render_scrolled(&self, page: AnyView, theme: &DerivedTheme, cx: &Context<Self>) -> Div {
        div()
            .relative()
            .size_full()
            .child(
                div()
                    .id("main-scroll")
                    .size_full()
                    .pr(px(self.gutter.width()))
                    .overflow_y_scroll()
                    .track_scroll(&self.scroll.0)
                    .on_scroll(cx.listener(|this, _, _, _| this.pending_restore = None))
                    .child(page),
            )
            .child(self.gutter.probe(&self.scroll.0))
            .child(self.smooth_scroll.render_listener())
            .child(render_scrollbar(&self.scroll.0, theme))
    }
}

impl Render for PageArea {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        #[cfg(test)]
        crate::redraw::record_render(cx);
        self.advance_restore(cx.background_executor().now(), window);
        let theme = *DerivedTheme::global(cx);
        let content = match &self.content {
            Some(PageContent::Scrolled(page)) => self
                .render_scrolled(page.clone(), &theme, cx)
                .into_any_element(),
            Some(PageContent::SelfScrolled { view, .. }) => view.clone().into_any_element(),
            None => div().into_any_element(),
        };
        div()
            .relative()
            .size_full()
            .child(content)
            .child(ContentWidth::probe())
    }
}
