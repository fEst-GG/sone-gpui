use base64::Engine;
use fake_tidal::{FakeMedia, FakeTidal, Fault};
use serde_json::json;
use sone_core::SoneError;

use super::resolve_stream_info;
use crate::tidal_api::test_support::connect;
use crate::tidal_api::StreamInfo;

const TRACK_ID: u64 = 7;
const MANIFEST_PATH: &str = "/trackManifests/7";

type ErrorCheck = fn(&SoneError) -> bool;

fn store_media(server: &FakeTidal, media: FakeMedia) {
    server.state().media.insert(TRACK_ID, media);
}

fn limit_formats(server: &FakeTidal, best_format: &'static str) {
    let media = FakeMedia {
        best_format: Some(best_format),
        ..FakeMedia::generate(TRACK_ID)
    };
    store_media(server, media);
}

fn serve_legacy_answer(server: &FakeTidal, mime_type: &str, manifest: &str, quality: &str) {
    let body = json!({
        "manifestMimeType": mime_type,
        "manifest": base64::engine::general_purpose::STANDARD.encode(manifest),
        "audioQuality": quality,
    });
    server.fail_next("GET", "playbackinfo", Fault::Status(200, body.to_string()));
}

fn serve_legacy_stream(server: &FakeTidal, quality: &str) {
    let manifest = r#"{"urls":["http://localhost/a"],"codecs":"mp4a.40.2"}"#;
    serve_legacy_answer(server, "application/vnd.tidal.bts", manifest, quality);
}

fn describe_source(info: &StreamInfo) -> (Option<&str>, Option<&str>, bool) {
    (
        info.audio_quality.as_deref(),
        info.codec.as_deref(),
        info.manifest.is_some(),
    )
}

#[tokio::test]
async fn a_lossless_manifest_wins_over_a_high_legacy_answer() {
    let server = FakeTidal::start().await;
    limit_formats(&server, "FLAC");
    serve_legacy_stream(&server, "HIGH");
    let client = connect(&server, "token-0");

    let info = resolve_stream_info(&client, TRACK_ID, "HI_RES_LOSSLESS", None)
        .await
        .unwrap();

    let request = &server.requests_to("GET", MANIFEST_PATH)[0];
    assert_eq!(
        ["usage", "manifestType", "uriScheme", "adaptive"].map(|name| request.query(name)),
        ["PLAYBACK", "MPEG_DASH", "DATA", "false"]
    );
    assert_eq!(
        describe_source(&info),
        (Some("LOSSLESS"), Some("FLAC"), true)
    );
    assert_eq!((info.bit_depth, info.sample_rate), (Some(16), Some(44_100)));
    assert!(info.manifest.unwrap().contains("<SegmentTemplate"));
}

#[tokio::test]
async fn a_manifest_at_the_ceiling_skips_the_legacy_endpoint() {
    let server = FakeTidal::start().await;
    let client = connect(&server, "token-0");

    let info = resolve_stream_info(&client, TRACK_ID, "HI_RES_LOSSLESS", None)
        .await
        .unwrap();

    assert_eq!(info.audio_quality.as_deref(), Some("HI_RES_LOSSLESS"));
    assert!(server.requests_to("GET", "playbackinfo").is_empty());
}

#[tokio::test]
async fn a_higher_legacy_answer_wins_over_the_manifest() {
    let server = FakeTidal::start().await;
    limit_formats(&server, "AACLC");
    serve_legacy_stream(&server, "LOSSLESS");
    let client = connect(&server, "token-0");

    let info = resolve_stream_info(&client, TRACK_ID, "LOSSLESS", None)
        .await
        .unwrap();

    assert_eq!(server.requests_to("GET", MANIFEST_PATH).len(), 1);
    assert_eq!(
        describe_source(&info),
        (Some("LOSSLESS"), Some("MP4A"), false)
    );
}

#[tokio::test]
async fn a_protected_legacy_answer_never_replaces_the_manifest() {
    let server = FakeTidal::start().await;
    limit_formats(&server, "FLAC");
    let manifest = "<MPD><Period><AdaptationSet><ContentProtection/>\
                    <Representation id=\"FLAC_HIRES,96000,24\" codecs=\"flac\"/>\
                    </AdaptationSet></Period></MPD>";
    serve_legacy_answer(&server, "application/dash+xml", manifest, "HI_RES_LOSSLESS");
    let client = connect(&server, "token-0");

    let info = resolve_stream_info(&client, TRACK_ID, "HI_RES_LOSSLESS", None)
        .await
        .unwrap();

    assert_eq!(server.requests_to("GET", "playbackinfo").len(), 1);
    assert_eq!(info.audio_quality.as_deref(), Some("LOSSLESS"));
}

#[tokio::test]
async fn a_failing_legacy_endpoint_keeps_the_manifest() {
    let server = FakeTidal::start().await;
    limit_formats(&server, "FLAC");
    server.fail_next("GET", "playbackinfo", Fault::Status(500, "{}".into()));
    let client = connect(&server, "token-0");

    let info = resolve_stream_info(&client, TRACK_ID, "HI_RES_LOSSLESS", None)
        .await
        .unwrap();

    assert_eq!(
        describe_source(&info),
        (Some("LOSSLESS"), Some("FLAC"), true)
    );
}

#[tokio::test]
async fn unusable_manifests_fall_back_to_the_legacy_endpoint() {
    let protected_media = FakeMedia {
        is_protected: true,
        ..FakeMedia::generate(TRACK_ID)
    };
    let preview_media = FakeMedia {
        is_preview: true,
        ..FakeMedia::generate(TRACK_ID)
    };
    let encrypted_media = FakeMedia {
        has_content_protection: true,
        ..FakeMedia::generate(TRACK_ID)
    };
    for media in [protected_media, preview_media, encrypted_media] {
        let server = FakeTidal::start().await;
        store_media(&server, media.clone());
        serve_legacy_stream(&server, "HIGH");
        let client = connect(&server, "token-0");

        let info = resolve_stream_info(&client, TRACK_ID, "HI_RES_LOSSLESS", None)
            .await
            .unwrap();

        assert_eq!(
            server.requests_to("GET", MANIFEST_PATH).len(),
            1,
            "{media:?}"
        );
        assert_eq!(describe_source(&info), (Some("HIGH"), Some("MP4A"), false));
    }
}

#[tokio::test]
async fn a_preview_legacy_answer_keeps_its_presentation_and_reason() {
    let server = FakeTidal::start().await;
    store_media(
        &server,
        FakeMedia {
            is_preview: true,
            ..FakeMedia::generate(TRACK_ID)
        },
    );
    let manifest =
        base64::engine::general_purpose::STANDARD.encode(r#"{"urls":["http://localhost/a"]}"#);
    let body = json!({
        "manifestMimeType": "application/vnd.tidal.bts",
        "manifest": manifest,
        "audioQuality": "HIGH",
        "assetPresentation": "PREVIEW",
        "previewReason": "FULL_REQUIRES_SUBSCRIPTION",
    });
    server.fail_next("GET", "playbackinfo", Fault::Status(200, body.to_string()));
    let client = connect(&server, "token-0");

    let info = resolve_stream_info(&client, TRACK_ID, "HI_RES_LOSSLESS", None)
        .await
        .unwrap();

    assert_eq!(info.asset_presentation.as_deref(), Some("PREVIEW"));
    assert_eq!(
        info.preview_reason.as_deref(),
        Some("FULL_REQUIRES_SUBSCRIPTION")
    );
}

#[tokio::test]
async fn a_manifest_error_falls_back_to_the_legacy_endpoint() {
    let server = FakeTidal::start().await;
    server.fail_next("GET", MANIFEST_PATH, Fault::Status(500, "{}".into()));
    serve_legacy_stream(&server, "HIGH");
    let client = connect(&server, "token-0");

    let info = resolve_stream_info(&client, TRACK_ID, "HI_RES_LOSSLESS", None)
        .await
        .unwrap();

    assert_eq!(server.requests_to("GET", MANIFEST_PATH).len(), 1);
    assert_eq!(info.audio_quality.as_deref(), Some("HIGH"));
}

#[tokio::test]
async fn network_errors_and_rate_limits_are_returned_without_the_legacy_endpoint() {
    let rate_limit = Fault::Status(429, "{}".into());
    let cases: [(Fault, ErrorCheck); 2] = [
        (rate_limit, SoneError::is_rate_limited),
        (Fault::DropBeforeApply, SoneError::is_network),
    ];
    for (fault, is_expected) in cases {
        let server = FakeTidal::start().await;
        server.fail_next("GET", MANIFEST_PATH, fault.clone());
        serve_legacy_stream(&server, "HIGH");
        let client = connect(&server, "token-0");

        let error = resolve_stream_info(&client, TRACK_ID, "HI_RES_LOSSLESS", None)
            .await
            .unwrap_err();

        assert!(is_expected(&error), "{fault:?}: {error:?}");
        assert!(server.requests_to("GET", "playbackinfo").is_empty());
    }
}

#[tokio::test]
async fn normalization_values_come_from_the_manifest() {
    let server = FakeTidal::start().await;
    let client = connect(&server, "token-0");

    let info = resolve_stream_info(&client, TRACK_ID, "LOSSLESS", None)
        .await
        .unwrap();

    assert_eq!(
        [
            info.track_replay_gain,
            info.track_peak_amplitude,
            info.album_replay_gain,
            info.album_peak_amplitude,
        ],
        [Some(-6.5), Some(0.9), Some(-7.5), Some(1.0)]
    );
}

#[tokio::test]
async fn hi_res_is_requested_only_with_a_secret_and_a_hi_res_ceiling() {
    let cases = [
        ("LOSSLESS", "secret", vec!["HEAACV1", "AACLC", "FLAC"]),
        ("HI_RES_LOSSLESS", "", vec!["HEAACV1", "AACLC", "FLAC"]),
        (
            "HI_RES_LOSSLESS",
            "secret",
            vec!["HEAACV1", "AACLC", "FLAC", "FLAC_HIRES"],
        ),
    ];
    for (ceiling, secret, formats) in cases {
        let server = FakeTidal::start().await;
        let client = connect(&server, "token-0");
        client.set_credentials("client", secret);

        resolve_stream_info(&client, TRACK_ID, ceiling, None)
            .await
            .unwrap();

        let requests = server.requests_to("GET", MANIFEST_PATH);
        assert_eq!(requests[0].query_list("formats"), formats, "{ceiling}");
        assert!(server.requests_to("GET", "playbackinfo").is_empty());
    }
}

#[tokio::test]
async fn a_lossless_manifest_probes_the_legacy_endpoint_only_for_a_track_with_hi_res() {
    for (offers_hi_res, probe_count) in [(Some(false), 0), (None, 1), (Some(true), 1)] {
        let server = FakeTidal::start().await;
        limit_formats(&server, "FLAC");
        serve_legacy_stream(&server, "LOSSLESS");
        let client = connect(&server, "token-0");

        let info = resolve_stream_info(&client, TRACK_ID, "HI_RES_LOSSLESS", offers_hi_res)
            .await
            .unwrap();

        assert_eq!(
            server.requests_to("GET", "playbackinfo").len(),
            probe_count,
            "{offers_hi_res:?}"
        );
        assert_eq!(
            describe_source(&info),
            (Some("LOSSLESS"), Some("FLAC"), true)
        );
    }
}
