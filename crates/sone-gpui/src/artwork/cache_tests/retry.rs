use fake_tidal::Fault;
use gpui_kit::TestAppContext;

use super::super::cached_artwork::RETRY_DELAY;
use super::{connect, draw, find_image, make_url, open_list, wait_until, Artwork, ArtworkCache};

#[gpui_kit::test]
fn a_cover_that_failed_is_drawn_again_when_its_retry_is_due(cx: &mut TestAppContext) {
    let server = connect(cx, 10);
    let path = "/images/c0/160x160.jpg";
    server.fail_next("GET", path, Fault::Status(404, String::new()));
    let (list, cx) = open_list(cx, 0..1);
    wait_until(cx, |cx| {
        draw(cx);
        cx.update(|_, cx| {
            matches!(
                cx.global::<ArtworkCache>().peek(&make_url(0)),
                Some(Artwork::Unavailable)
            )
        })
    });
    let count_renders =
        |cx: &mut gpui_kit::VisualTestContext| list.read_with(cx, |list, _| list.render_count);
    let previous_count = count_renders(cx);

    cx.executor().advance_clock(RETRY_DELAY);
    cx.run_until_parked();

    assert!(count_renders(cx) > previous_count);
    assert!(find_image(0, cx).is_none());
}
