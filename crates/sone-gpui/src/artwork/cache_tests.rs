mod retry;
mod reuse;

use std::sync::Arc;

use fake_tidal::FakeTidal;
use gpui_kit::base::Root;
use gpui_kit::{
    div, px, size, AppContext, Context, Entity, InteractiveElement, IntoElement, ParentElement,
    Render, RenderImage, SharedString, StatefulInteractiveElement, Styled, TestAppContext,
    VisualTestContext, Window,
};
use sone_core::now_secs;

use super::cache::clear_images;
use super::cached_artwork::Artwork;
use super::decode::DecodedImage;
use super::{encode_rgba_png, render_image, ArtworkCache, ImageKind, TidalImage};
use crate::backend::AppState;
use crate::collection::test_support::{connect_library, wait_until};

const PIXEL_BYTES: usize = 4;
const COVER_COUNT: usize = 40;

struct CoverList {
    range: std::ops::Range<usize>,
    held_image: Option<Arc<RenderImage>>,
    cover_length: f32,
    max_zoom: f32,
    render_count: usize,
}

impl Render for CoverList {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        ArtworkCache::schedule_eviction(cx);
        self.render_count += 1;
        div()
            .id("covers")
            .size_full()
            .overflow_y_scroll()
            .children(
                self.held_image
                    .iter()
                    .map(|image| render_image(image).size(px(8.))),
            )
            .children(self.range.clone().map(|index| {
                let image = TidalImage::new(Some(make_url(index)), ImageKind::Album)
                    .zoom(1., self.max_zoom);
                div()
                    .size(px(self.cover_length))
                    .flex_shrink_0()
                    .child(image)
            }))
    }
}

fn make_url(index: usize) -> SharedString {
    format!("https://resources.tidal.com/images/c{index}/160x160.jpg").into()
}

fn connect(cx: &mut TestAppContext, image_limit: usize) -> FakeTidal {
    let server = connect_library(cx, |_| {});
    cx.update(|cx| cx.set_global(ArtworkCache::with_limit(image_limit * PIXEL_BYTES)));
    server
}

fn open_list(
    cx: &mut TestAppContext,
    range: std::ops::Range<usize>,
) -> (Entity<CoverList>, &mut VisualTestContext) {
    let mut list = None;
    let (_, cx) = cx.add_window_view(|window, cx| {
        let view = cx.new(|_| CoverList {
            range,
            held_image: None,
            cover_length: 40.,
            max_zoom: 1.,
            render_count: 0,
        });
        list = Some(view.clone());
        Root::new(view, window, cx)
    });
    cx.simulate_resize(size(px(100.), px(4000.)));
    (list.unwrap(), cx)
}

fn draw(cx: &mut VisualTestContext) {
    cx.update(|window, cx| window.draw(cx).clear(cx));
    cx.run_until_parked();
}

fn show(list: &Entity<CoverList>, range: std::ops::Range<usize>, cx: &mut VisualTestContext) {
    list.update(cx, |list, cx| {
        list.range = range;
        cx.notify();
    });
    draw(cx);
}

fn find_image(index: usize, cx: &mut VisualTestContext) -> Option<Arc<RenderImage>> {
    cx.update(
        |_, cx| match cx.global::<ArtworkCache>().peek(&make_url(index)) {
            Some(Artwork::Ready(image)) => Some(image),
            _ => None,
        },
    )
}

fn wait_for(range: std::ops::Range<usize>, cx: &mut VisualTestContext) {
    wait_until(cx, |cx| {
        draw(cx);
        range.clone().all(|index| find_image(index, cx).is_some())
    });
    draw(cx);
}

fn count_painted(cx: &mut VisualTestContext) -> usize {
    cx.update(|_, cx| cx.global::<ArtworkCache>().painted_count())
}

fn count_decoded(cx: &mut VisualTestContext) -> usize {
    cx.update(|_, cx| cx.global::<ArtworkCache>().total_bytes() / PIXEL_BYTES)
}

fn is_in_atlas(image: &RenderImage, cx: &mut VisualTestContext) -> bool {
    cx.update(|window, _| window.has_image_atlas_entry(image))
}

#[gpui_kit::test]
fn covers_shown_earlier_leave_the_memory_and_the_atlas_past_the_limit(cx: &mut TestAppContext) {
    let _server = connect(cx, 10);
    let (list, cx) = open_list(cx, 0..5);
    wait_for(0..5, cx);
    let first = find_image(0, cx).unwrap();
    assert!(is_in_atlas(&first, cx));
    for start in (5..COVER_COUNT).step_by(5) {
        show(&list, start..start + 5, cx);
        wait_for(start..start + 5, cx);
        assert!(count_decoded(cx) <= 10, "{}", count_decoded(cx));
        assert!(count_painted(cx) <= 10, "{}", count_painted(cx));
    }

    assert!(find_image(0, cx).is_none());
    assert!(!is_in_atlas(&first, cx));
    assert_eq!(Arc::strong_count(&first), 1);
}

#[gpui_kit::test]
fn a_cover_scrolled_out_and_back_comes_from_the_disk(cx: &mut TestAppContext) {
    let server = connect(cx, 5);
    let (list, cx) = open_list(cx, 0..5);
    wait_for(0..5, cx);
    show(&list, 5..10, cx);
    wait_for(5..10, cx);
    assert!(find_image(0, cx).is_none());
    let request_count = server.requests_to("GET", "/images/").len();

    show(&list, 0..5, cx);
    wait_for(0..5, cx);

    let image = find_image(0, cx).unwrap();
    assert!(is_in_atlas(&image, cx));
    assert_eq!(server.requests_to("GET", "/images/").len(), request_count);
}

#[gpui_kit::test]
fn visible_covers_stay_past_the_limit_in_every_window(cx: &mut TestAppContext) {
    let _server = connect(cx, 2);
    let (_, main) = open_list(cx, 0..5);
    wait_for(0..5, main);
    let main_images: Vec<_> = (0..5)
        .map(|index| find_image(index, main).unwrap())
        .collect();
    let mut main = main.clone();
    let (mini_list, mini) = open_list(&mut main, 20..23);
    wait_for(20..23, mini);
    show(&mini_list, 23..26, mini);
    wait_for(23..26, mini);

    for image in &main_images {
        assert!(is_in_atlas(image, &mut main));
    }
    assert!((0..5).all(|index| find_image(index, &mut main).is_some()));
    assert!((20..23).all(|index| find_image(index, &mut main).is_none()));
}

#[gpui_kit::test]
fn closing_a_window_releases_the_covers_only_it_showed(cx: &mut TestAppContext) {
    let _server = connect(cx, 2);
    let (_, main) = open_list(cx, 0..2);
    wait_for(0..2, main);
    let mut main = main.clone();
    let (_, mini) = open_list(&mut main, 20..23);
    wait_for(20..23, mini);

    mini.update(|window, _| window.remove_window());
    draw(&mut main);

    assert!((20..23).all(|index| find_image(index, &mut main).is_none()));
}

#[gpui_kit::test]
fn covers_far_outside_the_window_are_not_loaded(cx: &mut TestAppContext) {
    let server = connect(cx, COVER_COUNT);
    let (list, cx) = open_list(cx, 0..0);
    cx.simulate_resize(size(px(100.), px(80.)));
    show(&list, 0..COVER_COUNT, cx);

    wait_for(0..10, cx);

    assert!(find_image(COVER_COUNT - 1, cx).is_none());
    assert_eq!(server.requests_to("GET", "/images/").len(), 10);
}

#[gpui_kit::test]
fn a_replaced_cover_is_released_once_it_is_no_longer_drawn(cx: &mut TestAppContext) {
    let _server = connect(cx, 10);
    let (_, cx) = open_list(cx, 0..2);
    wait_for(0..2, cx);
    let previous = find_image(0, cx).unwrap();
    let replacement = find_image(1, cx).unwrap();
    cx.update(|_, cx| {
        let cache = cx.global_mut::<ArtworkCache>();
        assert!(cache.refresh(&make_url(0), DecodedImage::full(replacement)));
        ArtworkCache::notify_views(&make_url(0), cx);
    });
    draw(cx);

    assert_eq!(count_decoded(cx), 2);
    assert!(!is_in_atlas(&previous, cx));
    assert_eq!(Arc::strong_count(&previous), 1);
}

#[gpui_kit::test]
fn an_image_a_view_holds_past_its_eviction_stays_until_the_view_lets_go(cx: &mut TestAppContext) {
    let _server = connect(cx, 2);
    let (list, cx) = open_list(cx, 0..2);
    wait_for(0..2, cx);
    let held_image = find_image(0, cx).unwrap();
    list.update(cx, |list, _| list.held_image = Some(held_image.clone()));
    show(&list, 5..9, cx);
    wait_for(5..9, cx);
    cx.update(|_, cx| clear_images(cx));
    draw(cx);
    assert!(is_in_atlas(&held_image, cx));

    list.update(cx, |list, _| list.held_image = None);
    show(&list, 5..9, cx);

    assert!(!is_in_atlas(&held_image, cx));
}

#[gpui_kit::test]
fn clearing_releases_every_image_at_once(cx: &mut TestAppContext) {
    let _server = connect(cx, 10);
    let (_, cx) = open_list(cx, 0..3);
    wait_for(0..3, cx);
    let image = find_image(0, cx).unwrap();

    cx.update(|_, cx| clear_images(cx));

    assert_eq!((count_decoded(cx), count_painted(cx)), (0, 0));
    assert!(!is_in_atlas(&image, cx));
    assert_eq!(Arc::strong_count(&image), 1);
}

#[gpui_kit::test]
fn the_cover_unused_for_longest_goes_first(cx: &mut TestAppContext) {
    let _server = connect(cx, 2);
    let (list, cx) = open_list(cx, 0..1);
    wait_for(0..1, cx);
    show(&list, 0..2, cx);
    wait_for(0..2, cx);
    show(&list, 0..1, cx);

    show(&list, 2..3, cx);
    wait_for(2..3, cx);

    assert!(find_image(0, cx).is_some());
    assert!(find_image(1, cx).is_none());
}

#[gpui_kit::test]
fn a_frame_without_covers_releases_the_ones_before_it(cx: &mut TestAppContext) {
    let _server = connect(cx, 2);
    let (list, cx) = open_list(cx, 0..5);
    wait_for(0..5, cx);

    show(&list, 0..0, cx);

    assert_eq!(count_decoded(cx), 2);
}

fn store_large_cover(cx: &mut TestAppContext, index: usize) {
    let rgba = [200, 100, 50, 255].repeat(320 * 320);
    cx.update(|cx| {
        let cache = AppState::global(cx).image_cache.clone();
        let png = encode_rgba_png(&rgba, 320, 320);
        cache.write(&make_url(index), &png, now_secs()).unwrap();
    });
}

fn read_side(index: usize, cx: &mut VisualTestContext) -> Option<i32> {
    find_image(index, cx).map(|image| image.size(0).width.0)
}

fn resize_covers(list: &Entity<CoverList>, cover_length: f32, cx: &mut VisualTestContext) {
    list.update(cx, |list, _| list.cover_length = cover_length);
    show(list, 0..1, cx);
}

#[gpui_kit::test]
fn a_cover_is_kept_at_the_size_it_is_shown_at(cx: &mut TestAppContext) {
    let _server = connect(cx, 1 << 20);
    store_large_cover(cx, 0);
    let (list, cx) = open_list(cx, 0..1);
    wait_for(0..1, cx);
    let scale_factor = cx.update(|window, _| window.scale_factor());
    assert_eq!(scale_factor, 2.);
    assert_eq!(read_side(0, cx), Some(96));
    let small_image = find_image(0, cx).unwrap();

    resize_covers(&list, 90., cx);
    wait_until(cx, |cx| {
        draw(cx);
        read_side(0, cx) == Some(192)
    });
    assert!(!is_in_atlas(&small_image, cx));
    assert_eq!(count_decoded(cx), 192 * 192);

    resize_covers(&list, 40., cx);
    assert_eq!(read_side(0, cx), Some(192));

    resize_covers(&list, 400., cx);
    wait_until(cx, |cx| {
        draw(cx);
        read_side(0, cx) == Some(320)
    });
}

#[gpui_kit::test]
fn a_cover_that_zooms_on_hover_is_loaded_at_its_zoomed_size(cx: &mut TestAppContext) {
    let _server = connect(cx, 1 << 20);
    store_large_cover(cx, 0);
    let (list, cx) = open_list(cx, 0..0);
    list.update(cx, |list, _| {
        (list.cover_length, list.max_zoom) = (32., 1.1)
    });

    show(&list, 0..1, cx);
    wait_for(0..1, cx);

    assert_eq!(read_side(0, cx), Some(96));
}
