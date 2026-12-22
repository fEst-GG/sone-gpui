use super::super::*;
use crate::video::tests::hls::serve_hls_fixture;
use crate::video::tests::FakeVideoSink;
use sone_net::proxy::Route;
use std::time::{Duration, Instant};

#[test]
fn a_bit_perfect_video_locks_the_format_once_its_audio_caps_arrive() {
    let dir = tempfile::tempdir().unwrap();
    let Some(uri) = serve_hls_fixture(dir.path()) else {
        return;
    };
    let (writer_tx, writer_rx) = crossbeam_channel::unbounded();
    let decoded_cell: Arc<Mutex<Option<crate::pipeline_probe::PadCaps>>> = Arc::default();
    let (pipeline, _, _) = build_appsink_pipeline(AppsinkPipelineConfig {
        uri: &uri,
        local_media: &LocalMedia::default(),
        is_dash: false,
        route: Route::NoProxy,
        exclusive: true,
        bit_perfect: true,
        writer_tx,
        writer_gen: Arc::default(),
        sink_closing: Arc::default(),
        stream_tracker: Arc::default(),
        negotiated_fmt: &PcmFormat {
            sample_rate: 44_100,
            channels: 2,
            gst_format: "S16LE".into(),
            bytes_per_sample: 2,
        },
        supported_gst_formats: &["S16LE", "S32LE"],
        supported_rates: &[44_100, 48_000],
        decoded_cell: Arc::clone(&decoded_cell),
        output_cell: Arc::default(),
        video_sink: Some(Arc::new(FakeVideoSink::default())),
    })
    .unwrap();

    pipeline.set_state(gst::State::Playing).unwrap();
    let deadline = Instant::now() + Duration::from_secs(10);
    let mut promotion = None;
    let mut decoded_format = None;
    while (promotion.is_none() || decoded_format.is_none()) && Instant::now() < deadline {
        if let Ok(WriterCommand::PendingPromotion { from, .. }) =
            writer_rx.recv_timeout(Duration::from_millis(100))
        {
            promotion = Some(from);
        }
        decoded_format = decoded_cell
            .lock()
            .unwrap()
            .as_ref()
            .map(|caps| caps.format.clone());
    }
    pipeline.set_state(gst::State::Null).unwrap();

    assert!(promotion.is_some());
    assert_eq!(promotion, decoded_format);
}
