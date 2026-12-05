use std::cell::RefCell;
use std::rc::Rc;

use gpui_kit::{Modifiers, TestAppContext};
use tidal_client::save_for_later::{SaveForLaterRef, SaveForLaterType};

use super::tests::open_sidebar;
use crate::navigation::{AppView, ViewSelected};
use crate::save_for_later::SavedForLater;

fn set_saved(cx: &mut gpui_kit::VisualTestContext, count: u64) {
    cx.update(|window, cx| {
        SavedForLater::global(cx).update(cx, |saved, cx| {
            saved.replace(
                (0..count).map(|id| SaveForLaterRef::new(SaveForLaterType::Track, id)),
                cx,
            )
        });
        window.draw(cx).clear(cx);
    });
}

#[gpui_kit::test]
fn the_entry_shows_how_many_items_are_saved_only_while_there_are_some(cx: &mut TestAppContext) {
    let (_, cx) = open_sidebar(cx, |_| {});
    assert!(cx.debug_bounds("nav-save-for-later").is_some());
    assert!(cx.debug_bounds("saved-count").is_none());

    set_saved(cx, 7);
    assert!(cx.debug_bounds("saved-count").is_some());

    set_saved(cx, 0);
    assert!(cx.debug_bounds("saved-count").is_none());
}

#[gpui_kit::test]
fn the_entry_is_active_on_its_page_only(cx: &mut TestAppContext) {
    let (sidebar, cx) = open_sidebar(cx, |_| {});
    assert!(cx.debug_bounds("nav-active-save for later").is_none());

    sidebar.update(cx, |sidebar, cx| {
        sidebar.set_current_view(AppView::SaveForLater, cx)
    });
    cx.update(|window, cx| window.draw(cx).clear(cx));

    assert!(cx.debug_bounds("nav-active-save for later").is_some());
}

#[gpui_kit::test]
fn clicking_the_entry_opens_the_page(cx: &mut TestAppContext) {
    let (sidebar, cx) = open_sidebar(cx, |_| {});
    let views = Rc::new(RefCell::new(Vec::new()));
    let _subscription = cx.update(|_, cx| {
        let views = views.clone();
        cx.subscribe(&sidebar, move |_, ViewSelected(view), _| {
            views.borrow_mut().push(view.clone());
        })
    });

    let entry = cx.debug_bounds("nav-save-for-later").unwrap();
    cx.simulate_click(entry.center(), Modifiers::default());

    assert_eq!(*views.borrow(), [AppView::SaveForLater]);
}
