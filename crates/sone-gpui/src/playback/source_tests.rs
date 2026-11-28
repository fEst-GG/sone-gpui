use fake_tidal::FakeMedia;
use gpui_kit::TestAppContext;

use super::source::{resolve_stream, PlayableStream};
use crate::backend::AppState;
use crate::collection::test_support::{
    connect_library, serve_next_legacy_stream, PLAYBACK_MANIFEST_QUERY,
};

fn resolve_first_track(can_stream_dash: bool, cx: &mut TestAppContext) -> PlayableStream {
    cx.update(|cx| {
        let state = AppState::global(cx);
        let client = state.tidal_client.clone();
        let ceiling = "HI_RES_LOSSLESS".to_string();
        state.block_on(resolve_stream(
            client,
            None,
            1,
            ceiling,
            None,
            can_stream_dash,
        ))
    })
    .unwrap()
}

#[gpui_kit::test]
fn a_lossless_manifest_plays_over_a_high_legacy_answer(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    let media = FakeMedia {
        best_format: Some("FLAC"),
        ..FakeMedia::generate(1)
    };
    server.state().media.insert(1, media);
    serve_next_legacy_stream(&server, "HIGH");

    let stream = resolve_first_track(true, cx);

    assert!(stream.is_dash() && stream.uri.starts_with("data:application/dash+xml;base64,"));
    assert_eq!(stream.gain(true, true).replay_gain, -6.5);
}

#[gpui_kit::test]
fn a_route_without_dash_streams_through_the_legacy_endpoint(cx: &mut TestAppContext) {
    let server = connect_library(cx, |_| {});
    serve_next_legacy_stream(&server, "HIGH");

    let stream = resolve_first_track(false, cx);

    assert!(server
        .requests_to("GET", PLAYBACK_MANIFEST_QUERY)
        .is_empty());
    assert_eq!(stream.uri, "http://localhost/a");
}
