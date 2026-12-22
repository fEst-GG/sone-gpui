use super::*;
use crate::device_reservation::private_bus::PrivateBus;
use crate::device_reservation::ACQUIRE_TIMEOUT;

const CARD_NAME: &str = "org.freedesktop.ReserveDevice1.Audio5";

#[test]
fn a_writer_stays_silent_about_a_track_end_claimed_before_it() {
    let sink = Arc::new(RecordingSink::default());
    let event_sink: Arc<dyn EventSink> = sink.clone();
    let track_end = TrackEndClaim::default();
    let (tx, handle, format, ..) = spawn_null_writer(
        None,
        event_sink,
        CurrentCloseFlag::default(),
        track_end.clone(),
    );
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
        ending: TrackEnding::Finished,
        generation: 1,
        close_flag: PipelineCloseFlag::default(),
    })
    .unwrap();
    tx.send(WriterCommand::Shutdown).unwrap();
    handle.join().unwrap();

    assert_eq!(finished_count(), 0);
}

#[test]
fn audio_queued_behind_a_seek_is_played_to_its_end() {
    let sink = Arc::new(RecordingSink::default());
    let event_sink: Arc<dyn EventSink> = sink.clone();
    let state = WriterState::default();
    state.paused.store(true, Ordering::Release);
    let (tx, handle, format, ..) = spawn_test_writer(
        "null",
        None,
        None,
        &state,
        event_sink,
        CurrentCloseFlag::default(),
        TrackEndClaim::default(),
    );
    for generation in 0..3 {
        if generation > 0 {
            tx.send(WriterCommand::SeekFlush).unwrap();
        }
        tx.send(WriterCommand::Data(AudioChunk {
            data: vec![0; 8],
            format: format.clone(),
            generation,
        }))
        .unwrap();
        tx.send(WriterCommand::EndOfTrack {
            ending: TrackEnding::Finished,
            generation,
            close_flag: PipelineCloseFlag::default(),
        })
        .unwrap();
    }
    tx.send(WriterCommand::Shutdown).unwrap();

    state.paused.store(false, Ordering::Release);

    handle.join().unwrap();
    let events = sink.0.lock().unwrap();
    let finished_count = events
        .iter()
        .filter(|name| *name == "track-finished")
        .count();
    assert_eq!(finished_count, 3);
}

#[test]
fn a_writer_hands_its_card_back_once_it_stops() {
    let bus = PrivateBus::start();
    let reservation =
        DeviceReservation::acquire_on(Some(bus.address.clone()), 5, "null", ACQUIRE_TIMEOUT);
    let owner = reservation.unique_name();
    assert!(owner.is_some());
    let event_sink: Arc<dyn EventSink> = Arc::new(RecordingSink::default());
    let pause_flag = AtomicBool::new(false);
    let (tx, handle, ..) = spawn_null_writer(
        Some(reservation),
        event_sink,
        CurrentCloseFlag::default(),
        TrackEndClaim::default(),
    );
    assert_eq!(bus.owner_of(CARD_NAME), owner);

    let lingering_writer = shutdown_writer(Some(tx), Some(handle), None, &pause_flag, TEST_LIMIT);

    assert!(lingering_writer.is_none());
    assert_eq!(bus.owner_of(CARD_NAME), None);
}
