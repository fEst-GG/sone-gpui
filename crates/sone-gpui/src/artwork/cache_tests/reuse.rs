use gpui_kit::base::Root;
use gpui_kit::{
    div, px, size, AppContext, Context, Entity, IntoElement, ParentElement, Render,
    StyleRefinement, Styled, TestAppContext, VisualTestContext, Window,
};

use super::{
    connect, count_decoded, find_image, is_in_atlas, show, wait_for, wait_until, ArtworkCache,
    CoverList,
};

struct Panels {
    cached_list: Option<Entity<CoverList>>,
    list: Entity<CoverList>,
}

impl Render for Panels {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        ArtworkCache::schedule_eviction(cx);
        let style = StyleRefinement::default().size_full();
        div()
            .size_full()
            .flex()
            .child(self.list.clone())
            .children(self.cached_list.clone().map(|list| list.cached(style)))
    }
}

fn open_panels(cx: &mut TestAppContext) -> (Entity<Panels>, &mut VisualTestContext) {
    let build_list = |cx: &mut TestAppContext, range| {
        cx.new(|_| CoverList {
            range,
            held_image: None,
            cover_length: 40.,
            max_zoom: 1.,
            render_count: 0,
        })
    };
    let (cached_list, list) = (build_list(cx, 0..3), build_list(cx, 0..0));
    let panels = cx.new(|_| Panels {
        cached_list: Some(cached_list),
        list,
    });
    let root = panels.clone();
    let (_, cx) = cx.add_window_view(|window, cx| Root::new(root, window, cx));
    cx.simulate_resize(size(px(400.), px(4000.)));
    wait_for(0..3, cx);
    (panels, cx)
}

fn browse(panels: &Entity<Panels>, cx: &mut VisualTestContext) {
    let list = panels.read_with(cx, |panels, _| panels.list.clone());
    for start in [20, 25, 30] {
        show(&list, start..start + 5, cx);
        wait_for(start..start + 5, cx);
        show(&list, start..start + 4, cx);
    }
}

#[gpui_kit::test]
fn the_covers_of_a_reused_view_stay_while_another_view_fills_the_cache(cx: &mut TestAppContext) {
    let _server = connect(cx, 2);
    let (panels, cx) = open_panels(cx);
    let images: Vec<_> = (0..3).map(|index| find_image(index, cx).unwrap()).collect();

    browse(&panels, cx);

    assert!((0..3).all(|index| find_image(index, cx).is_some()));
    assert!(images.iter().all(|image| is_in_atlas(image, cx)));
    assert!((20..30).all(|index| find_image(index, cx).is_none()));
}

#[gpui_kit::test]
fn a_reused_view_that_leaves_releases_its_covers(cx: &mut TestAppContext) {
    let _server = connect(cx, 2);
    let (panels, cx) = open_panels(cx);
    browse(&panels, cx);
    let image = find_image(0, cx).unwrap();

    panels.update(cx, |panels, cx| {
        panels.cached_list = None;
        cx.notify();
    });
    browse(&panels, cx);

    assert!((0..3).all(|index| find_image(index, cx).is_none()));
    assert!(!is_in_atlas(&image, cx));
    assert_eq!(count_decoded(cx), 4);
}

#[gpui_kit::test]
fn the_covers_of_a_reused_view_count_as_used_until_it_leaves(cx: &mut TestAppContext) {
    let _server = connect(cx, 5);
    let (panels, cx) = open_panels(cx);
    browse(&panels, cx);

    let list = panels.read_with(cx, |panels, _| panels.list.clone());
    show(&list, 0..0, cx);

    panels.update(cx, |panels, cx| {
        panels.cached_list = None;
        cx.notify();
    });
    show(&list, 40..42, cx);
    wait_for(40..42, cx);

    assert!((0..3).all(|index| find_image(index, cx).is_some()));
}

#[gpui_kit::test]
fn a_loaded_cover_redraws_only_the_views_that_show_it(cx: &mut TestAppContext) {
    let _server = connect(cx, 100);
    let (panels, cx) = open_panels(cx);
    let (list, cached_list) = panels.read_with(cx, |panels, _| {
        (panels.list.clone(), panels.cached_list.clone().unwrap())
    });
    let count_renders = |list: &Entity<CoverList>, cx: &VisualTestContext| {
        list.read_with(cx, |list, _| list.render_count)
    };
    let previous_count = count_renders(&cached_list, cx);

    list.update(cx, |list, cx| {
        list.range = 20..25;
        cx.notify();
    });
    let requested_count = count_renders(&list, cx);
    wait_until(cx, |cx| {
        (20..25).all(|index| find_image(index, cx).is_some())
    });

    assert!(count_renders(&list, cx) > requested_count);
    assert_eq!(count_renders(&cached_list, cx), previous_count);
}

#[gpui_kit::test]
fn a_cover_that_loads_after_it_left_the_screen_is_evicted_without_a_frame(cx: &mut TestAppContext) {
    let server = connect(cx, 2);
    let held_reply = server.hold_next("GET", "/images/c9/160x160.jpg");
    let (panels, cx) = open_panels(cx);
    let list = panels.read_with(cx, |panels, _| panels.list.clone());
    show(&list, 9..10, cx);
    wait_until(cx, |_| server.held_count() == 0);
    show(&list, 0..0, cx);
    let has_loaded = std::rc::Rc::new(std::cell::Cell::new(false));
    let _subscription = cx.update(|_, cx| {
        let has_loaded = has_loaded.clone();
        cx.observe_global::<ArtworkCache>(move |_| has_loaded.set(true))
    });
    has_loaded.set(false);

    held_reply.release();
    wait_until(cx, |_| has_loaded.get());

    assert!(find_image(9, cx).is_none());
}
