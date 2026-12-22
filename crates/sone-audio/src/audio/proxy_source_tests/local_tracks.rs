use super::super::*;
use crate::local_media::make_local_uri;
use crate::local_media::tests::{encode, make_local_media, wait_for_end};
use sone_net::proxy::{Capability, HostCaps, Route};

const PCM_BYTES: usize = 1000 * 480 * 4;

fn make_blocked_proxy() -> AudioProxy {
    let settings = sone_net::ProxySettings {
        enabled: true,
        ..Default::default()
    };
    let proxy = AudioProxy::new(settings, HostCaps::assume_all_present());
    assert!(proxy.route_for(Capability::Lossy).is_err());
    assert!(proxy.route_for(Capability::Dash).is_err());
    proxy
}

#[test]
fn a_blocked_proxy_stops_streams_but_not_local_tracks() {
    let proxy = make_blocked_proxy();
    let local_uri = make_local_uri("track");
    assert!(matches!(
        proxy.pipeline_route(&local_uri, false),
        Ok(Route::NoProxy)
    ));
    assert!(proxy.branch_route(&local_uri, false).is_ok());
    for is_dash in [true, false] {
        assert!(proxy.pipeline_route("https://a.example", is_dash).is_err());
        assert!(proxy.branch_route("https://a.example", is_dash).is_err());
    }
}

#[test]
fn a_local_pipeline_carries_the_route_a_streamed_branch_will_need() {
    let proxy = AudioProxy::new(super::http_proxy(), HostCaps::assume_all_present());
    let route = proxy.pipeline_route(&make_local_uri("track"), false);
    assert_eq!(route, proxy.route_for(Capability::Dash));
    assert!(matches!(route, Ok(Route::Via { .. })));
}

#[test]
fn a_local_branch_is_attached_under_a_blocked_proxy() {
    let _ = gst::init();
    let local_media = make_local_media(encode("flacenc"), None);
    let pipeline = gst::Pipeline::new();
    let concat = gst::ElementFactory::make("concat").build().unwrap();
    pipeline.add(&concat).unwrap();
    let next_bin: Arc<Mutex<Option<NextBinState>>> = Arc::default();
    let (tx, rx) = mpsc::channel();
    let executor = std::thread::spawn({
        let next_bin = next_bin.clone();
        let proxy = Arc::new(Mutex::new(make_blocked_proxy()));
        move || run_attach_executor(rx, next_bin, proxy, Arc::default(), local_media)
    });
    let attach = |uri: String| {
        let job = AttachJob::Attach {
            pipeline: pipeline.clone(),
            concat: concat.clone(),
            build_generation: 0,
            uri,
            is_dash: false,
            track_id: 1,
            qid: "1".into(),
            norm_gain: 1.0,
            replay_gain: f64::NAN,
            peak_amplitude: f64::NAN,
        };
        tx.send(job).unwrap();
    };
    attach(make_local_uri("other"));
    attach(make_local_uri("track"));
    drop(tx);
    executor.join().unwrap();

    let branch = next_bin
        .lock()
        .unwrap()
        .take()
        .expect("a branch is attached");
    assert_eq!(branch.uri, make_local_uri("track"));
    assert_eq!(pipeline.children().len(), 3);
    detach_bin(&pipeline, &concat, &branch.bin, &branch.branch_queue);
}

#[test]
fn two_local_tracks_follow_each_other_without_a_gap() {
    let local_media = make_local_media(encode("flacenc"), None);
    let pipeline = gst::Pipeline::new();
    let concat = gst::ElementFactory::make("concat").build().unwrap();
    let sink = gst_app::AppSink::builder().sync(false).build();
    pipeline.add_many([&concat, sink.upcast_ref()]).unwrap();
    concat.link(&sink).unwrap();
    let pcm: Arc<Mutex<Vec<u8>>> = Arc::default();
    sink.set_callbacks(
        gst_app::AppSinkCallbacks::builder()
            .new_sample({
                let pcm = pcm.clone();
                move |sink| {
                    let sample = sink.pull_sample().map_err(|_| gst::FlowError::Eos)?;
                    let buffer = sample.buffer().ok_or(gst::FlowError::Error)?;
                    let map = buffer.map_readable().map_err(|_| gst::FlowError::Error)?;
                    pcm.lock().unwrap().extend_from_slice(&map);
                    Ok(gst::FlowSuccess::Ok)
                }
            })
            .build(),
    );
    pipeline.set_state(gst::State::Paused).unwrap();
    for _ in 0..2 {
        let uri = make_local_uri("track");
        attach_next_bin(&pipeline, &concat, &uri, false, &local_media).unwrap();
    }

    pipeline.set_state(gst::State::Playing).unwrap();
    wait_for_end(pipeline.upcast_ref()).unwrap();
    pipeline.set_state(gst::State::Null).unwrap();

    let original = encode("identity");
    assert!(*pcm.lock().unwrap() == [original.clone(), original].concat());
}

#[cfg(target_os = "linux")]
fn make_bit_perfect_pipeline(
    local_media: &LocalMedia,
    writer_tx: crossbeam_channel::Sender<WriterCommand>,
    writer_gen: Arc<AtomicU64>,
    stream_tracker: Arc<StreamTracker>,
) -> gst::Pipeline {
    let uri = make_local_uri("track");
    let (pipeline, _, _) = build_appsink_pipeline(AppsinkPipelineConfig {
        uri: &uri,
        local_media,
        is_dash: false,
        route: Route::NoProxy,
        exclusive: true,
        bit_perfect: true,
        writer_tx,
        writer_gen,
        sink_closing: Arc::default(),
        stream_tracker,
        negotiated_fmt: &PcmFormat {
            sample_rate: 48_000,
            channels: 2,
            gst_format: "S16LE".into(),
            bytes_per_sample: 2,
        },
        supported_gst_formats: &["S16LE"],
        supported_rates: &[48_000],
        decoded_cell: Arc::default(),
        output_cell: Arc::default(),
        video_sink: None,
    })
    .unwrap();
    pipeline
}

#[cfg(target_os = "linux")]
fn take_chunks(writer_rx: &crossbeam_channel::Receiver<WriterCommand>) -> Vec<AudioChunk> {
    writer_rx
        .try_iter()
        .filter_map(|command| match command {
            WriterCommand::Data(chunk) => Some(chunk),
            _ => None,
        })
        .collect()
}

#[cfg(target_os = "linux")]
#[test]
fn a_local_track_reaches_the_bit_perfect_writer_unchanged() {
    let local_media = make_local_media(encode("flacenc"), None);
    let (writer_tx, writer_rx) = crossbeam_channel::unbounded();
    let pipeline =
        make_bit_perfect_pipeline(&local_media, writer_tx, Arc::default(), Arc::default());

    pipeline.set_state(gst::State::Playing).unwrap();
    wait_for_end(pipeline.upcast_ref()).unwrap();
    pipeline.set_state(gst::State::Null).unwrap();

    let pcm: Vec<u8> = take_chunks(&writer_rx)
        .into_iter()
        .flat_map(|chunk| chunk.data)
        .collect();
    assert_eq!(pcm.len(), PCM_BYTES);
    assert!(pcm == encode("identity"));
}

#[cfg(target_os = "linux")]
#[test]
fn a_seek_renumbers_the_audio_only_once_its_flush_lands() {
    let local_media = make_local_media(encode("flacenc"), None);
    let (writer_tx, writer_rx) = crossbeam_channel::unbounded();
    let writer_gen = Arc::new(AtomicU64::new(0));
    let stream_tracker = Arc::new(StreamTracker::default());
    let pipeline = make_bit_perfect_pipeline(
        &local_media,
        writer_tx,
        Arc::clone(&writer_gen),
        Arc::clone(&stream_tracker),
    );
    let assert_generation = |generation| {
        let chunks = take_chunks(&writer_rx);
        assert!(!chunks.is_empty());
        assert!(chunks.iter().all(|chunk| chunk.generation == generation));
        assert_eq!(stream_tracker.take_end().generation, generation);
    };

    writer_gen.store(1, Ordering::Release);
    pipeline.set_state(gst::State::Playing).unwrap();
    wait_for_end(pipeline.upcast_ref()).unwrap();
    assert_generation(0);

    seek_accurately(&pipeline, 0.).unwrap();
    wait_for_end(pipeline.upcast_ref()).unwrap();
    pipeline.set_state(gst::State::Null).unwrap();
    assert_generation(1);
}
