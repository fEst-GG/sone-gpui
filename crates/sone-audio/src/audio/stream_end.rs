use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use gst::prelude::*;
use gstreamer as gst;

use super::playback_error::{report_error, ErrorCause, PLAYBACK_ERROR};
use super::VideoSink;
use crate::local_media::is_local_uri;
use crate::EventSink;

const EARLY_END_MARGIN: gst::ClockTime = gst::ClockTime::from_seconds(5);
const EARLY_END_MESSAGE: &str = "stream-ended-early";
const DESCRIPTION_FIELD: &str = "description";

// A file has no connection to lose, and a video's sound may be shorter than its picture.
pub(super) fn can_end_early(uri: &str, video_sink: Option<&Arc<dyn VideoSink>>) -> bool {
    video_sink.is_none() && !is_local_uri(uri)
}

// dashdemux answers a 5xx segment response with an ordinary end of stream, so only the
// position tells an interrupted stream from a finished one.
fn is_early(position: gst::ClockTime, duration: gst::ClockTime) -> bool {
    duration.saturating_sub(position) > EARLY_END_MARGIN
}

fn read_end_position(
    pad: &gst::Pad,
    last_buffer_end: Option<gst::ClockTime>,
) -> Option<gst::ClockTime> {
    let event = pad.sticky_event::<gst::event::Segment>(0)?;
    let segment = event.segment().downcast_ref::<gst::ClockTime>()?;
    let end = last_buffer_end.or(segment.start())?;
    segment.to_stream_time(segment.stop().map_or(end, |stop| end.min(stop)))
}

pub(super) fn describe_early_end(
    position: Option<gst::ClockTime>,
    duration: Option<gst::ClockTime>,
) -> Option<String> {
    let (position, duration) = position.zip(duration)?;
    is_early(position, duration).then(|| {
        format!(
            "Stream ended early at {:.1}s of {:.1}s",
            position.seconds_f64(),
            duration.seconds_f64()
        )
    })
}

fn watch_stream_end(
    pad: &gst::Pad,
    on_flush: impl Fn() + Send + Sync + 'static,
    on_end: impl Fn(Option<gst::ClockTime>) -> gst::PadProbeReturn + Send + Sync + 'static,
) {
    let last_buffer_end = Mutex::new(None);
    let mask = gst::PadProbeType::BUFFER
        | gst::PadProbeType::EVENT_DOWNSTREAM
        | gst::PadProbeType::EVENT_FLUSH;
    pad.add_probe(mask, move |pad, info| {
        let mut last_buffer_end = last_buffer_end
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if let Some(buffer) = info.buffer() {
            *last_buffer_end = buffer
                .pts()
                .map(|pts| pts + buffer.duration().unwrap_or_default());
            return gst::PadProbeReturn::Ok;
        }
        match info.event().map(|event| event.type_()) {
            Some(gst::EventType::FlushStop) => {
                *last_buffer_end = None;
                on_flush();
            }
            Some(gst::EventType::Eos) => return on_end(read_end_position(pad, *last_buffer_end)),
            _ => {}
        }
        gst::PadProbeReturn::Ok
    });
}

pub(super) struct StreamEnd {
    pub(super) generation: u64,
    pub(super) position: Option<gst::ClockTime>,
}

#[derive(Default)]
pub(super) struct StreamTracker {
    generation: AtomicU64,
    end: Mutex<Option<StreamEnd>>,
}

impl StreamTracker {
    pub(super) fn generation(&self) -> u64 {
        self.generation.load(Ordering::Acquire)
    }

    pub(super) fn set_generation(&self, generation: u64) {
        self.generation.store(generation, Ordering::Release);
    }

    // A seek raises the writer's generation before its flush gets here, so whatever the
    // pipeline still pushes until the flush keeps the old one.
    pub(super) fn follow(self: &Arc<Self>, sink_pad: &gst::Pad, writer_gen: Arc<AtomicU64>) {
        self.set_generation(writer_gen.load(Ordering::Acquire));
        let flush_tracker = Arc::clone(self);
        let end_tracker = Arc::clone(self);
        watch_stream_end(
            sink_pad,
            move || flush_tracker.set_generation(writer_gen.load(Ordering::Acquire)),
            move |position| {
                *end_tracker
                    .end
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner) = Some(StreamEnd {
                    generation: end_tracker.generation(),
                    position,
                });
                gst::PadProbeReturn::Ok
            },
        );
    }

    pub(super) fn take_end(&self) -> StreamEnd {
        self.end
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
            .unwrap_or_else(|| StreamEnd {
                generation: self.generation(),
                position: None,
            })
    }
}

pub(super) struct BranchDuration {
    branch_queue: gst::glib::WeakRef<gst::Element>,
    value: Arc<Mutex<Option<gst::ClockTime>>>,
}

impl BranchDuration {
    // Never from a streaming thread: dashdemux answers the query under the lock it also holds
    // while a seek waits for that thread.
    pub(super) fn refresh(&self) {
        let duration = self
            .branch_queue
            .upgrade()
            .and_then(|branch_queue| branch_queue.static_pad("sink"))
            .and_then(|sink_pad| sink_pad.peer_query_duration::<gst::ClockTime>());
        if duration.is_some() {
            *self.value.lock().unwrap_or_else(PoisonError::into_inner) = duration;
        }
    }
}

// Let through, the early end would make concat move on to the next track.
pub(super) fn hold_back_early_end(branch_queue: &gst::Element) -> BranchDuration {
    let duration = BranchDuration {
        branch_queue: branch_queue.downgrade(),
        value: Arc::default(),
    };
    let Some(src_pad) = branch_queue.static_pad("src") else {
        return duration;
    };
    let value = Arc::clone(&duration.value);
    let branch_queue = branch_queue.downgrade();
    let on_end = move |position| {
        let duration = *value.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(description) = describe_early_end(position, duration) else {
            return gst::PadProbeReturn::Ok;
        };
        if let Some(branch_queue) = branch_queue.upgrade() {
            let structure = gst::Structure::builder(EARLY_END_MESSAGE)
                .field(DESCRIPTION_FIELD, description)
                .build();
            let message = gst::message::Application::builder(structure)
                .src(&branch_queue)
                .build();
            let _ = branch_queue.post_message(message);
        }
        gst::PadProbeReturn::Drop
    };
    watch_stream_end(&src_pad, || {}, on_end);
    duration
}

pub(super) fn read_early_end(message: &gst::message::Application) -> Option<String> {
    let structure = message
        .structure()
        .filter(|structure| structure.name() == EARLY_END_MESSAGE)?;
    structure.get(DESCRIPTION_FIELD).ok()
}

pub(super) fn report_early_end(event_sink: &Arc<dyn EventSink>, description: &str) {
    log::error!("[audio] {description}");
    report_error(
        event_sink,
        PLAYBACK_ERROR,
        description,
        ErrorCause::EndedEarly,
    );
}

#[cfg(test)]
mod tests {
    use gstreamer::ClockTime;

    use super::describe_early_end;

    #[test]
    fn only_an_end_well_short_of_a_known_duration_is_early() {
        let duration = Some(ClockTime::from_seconds(600));
        let preview_duration = Some(ClockTime::from_seconds(30));
        let cases = [
            (Some(ClockTime::from_seconds(21)), duration, true),
            (Some(ClockTime::from_mseconds(594_900)), duration, true),
            (Some(ClockTime::from_seconds(595)), duration, false),
            (Some(ClockTime::from_mseconds(600_400)), duration, false),
            (Some(ClockTime::from_seconds(21)), None, false),
            (None, duration, false),
            (
                Some(ClockTime::from_mseconds(29_900)),
                preview_duration,
                false,
            ),
        ];
        for (position, duration, expected) in cases {
            assert_eq!(
                describe_early_end(position, duration).is_some(),
                expected,
                "{position:?} of {duration:?}"
            );
        }
    }
}
