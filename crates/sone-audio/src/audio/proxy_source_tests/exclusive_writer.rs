use super::*;

#[test]
fn a_writer_stays_silent_about_a_track_end_claimed_before_it() {
    let sink = Arc::new(RecordingSink::default());
    let event_sink: Arc<dyn EventSink> = sink.clone();
    let track_end = TrackEndClaim::default();
    let (tx, handle, format, ..) =
        spawn_null_writer(event_sink, CurrentCloseFlag::default(), track_end.clone());
    let finished_count = || {
        let events = sink.0.lock().unwrap();
        events
            .iter()
            .filter(|name| *name == "track-finished")
            .count()
    };

    assert!(track_end.try_claim(1));
    tx.send(WriterCommand::Data(AudioChunk {
        data: vec![0; 8],
        format,
        generation: 1,
    }))
    .unwrap();
    tx.send(WriterCommand::EndOfTrack {
        emit_finished: true,
        generation: 1,
        close_flag: PipelineCloseFlag::default(),
    })
    .unwrap();
    tx.send(WriterCommand::Shutdown).unwrap();
    handle.join().unwrap();

    assert_eq!(finished_count(), 0);
}
