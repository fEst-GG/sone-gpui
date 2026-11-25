use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use gpui_kit::base::Root;
use gpui_kit::{
    div, px, size, AnyView, AppContext, Context, Entity, IntoElement, Modifiers, MouseButton,
    MouseDownEvent, ParentElement, Pixels, Render, Styled, TestAppContext, VisualTestContext,
    Window,
};

use crate::appearance::{apply_theme, DEFAULT_THEME};
use crate::artwork::ArtworkCache;
use crate::backend::AppState;
use crate::collection::test_support::open_library;
use crate::menu::MenuHost;
use crate::navigation::{AppView, ViewSelected};
use crate::playback::Player;
use crate::toast::Toaster;

struct Harness {
    pages: Vec<AnyView>,
    menu_host: Entity<MenuHost>,
    toaster: Entity<Toaster>,
}

impl Render for Harness {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .relative()
            .size_full()
            .p_4()
            .children(self.pages.clone())
            .child(self.toaster.clone())
            .child(self.menu_host.clone())
    }
}

pub(super) fn open_player(cx: &mut TestAppContext) -> Entity<Player> {
    cx.update(|cx| {
        gpui_kit::init(cx);
        apply_theme(DEFAULT_THEME, cx);
        cx.set_global(ArtworkCache::default());
    });
    if !cx.update(|cx| cx.has_global::<AppState>()) {
        open_library(cx, |_| {});
    }
    let (_, events) = tokio::sync::mpsc::unbounded_channel();
    cx.new(|cx| Player::new(events, 1., "LOSSLESS".into(), false, cx))
}

pub(super) fn open_page(cx: &mut TestAppContext, page: AnyView) -> &mut VisualTestContext {
    let (_, cx) = cx.add_window_view(|window, cx| {
        let harness = cx.new(|cx| Harness {
            pages: vec![page],
            menu_host: MenuHost::global(cx),
            toaster: Toaster::global(cx),
        });
        Root::new(harness, window, cx)
    });
    cx.simulate_resize(size(px(1200.), px(800.)));
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx
}

pub(super) fn collect_views<T: gpui_kit::EventEmitter<ViewSelected> + 'static>(
    entity: &Entity<T>,
    cx: &mut VisualTestContext,
) -> Rc<RefCell<Vec<AppView>>> {
    let selected_views = Rc::new(RefCell::new(Vec::new()));
    let log = selected_views.clone();
    let subscription = cx.update(|_, cx| {
        cx.subscribe(entity, move |_, ViewSelected(view), _| {
            log.borrow_mut().push(view.clone())
        })
    });
    std::mem::forget(subscription);
    selected_views
}

pub(super) fn read_bounds(cx: &mut VisualTestContext, selector: &str) -> gpui_kit::Bounds<Pixels> {
    let selector: &'static str = Box::leak(selector.to_string().into_boxed_str());
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.debug_bounds(selector)
        .unwrap_or_else(|| panic!("{selector} is not drawn"))
}

pub(super) fn is_shown(cx: &mut VisualTestContext, selector: &'static str) -> bool {
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.debug_bounds(selector).is_some()
}

pub(super) fn hover(cx: &mut VisualTestContext, at: gpui_kit::Point<Pixels>) {
    cx.simulate_mouse_move(at, None, Modifiers::default());
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

pub(super) fn right_click(cx: &mut VisualTestContext, at: gpui_kit::Point<Pixels>) {
    cx.simulate_event(MouseDownEvent {
        button: MouseButton::Right,
        position: at,
        click_count: 1,
        ..Default::default()
    });
    cx.executor().advance_clock(Duration::from_millis(300));
    cx.update(|window, cx| window.draw(cx).clear(cx));
}

pub(super) fn click(cx: &mut VisualTestContext, selector: &str) {
    let selector: &'static str = Box::leak(selector.to_string().into_boxed_str());
    let bounds = cx
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("{selector} is not drawn"));
    cx.simulate_click(bounds.center(), Modifiers::default());
    cx.update(|window, cx| window.draw(cx).clear(cx));
}
