use std::sync::Arc;

use gst::prelude::*;
use gstreamer as gst;

use crate::EventSink;

pub(super) const PLAYBACK_ERROR: &str = "playback_error";
const NETWORK_ELEMENTS: [&str; 4] = ["souphttpsrc", "curlhttpsrc", "dashdemux", "dashdemux2"];
const LOCAL_FLOW_REASONS: [&str; 2] = ["not-negotiated", "not-linked"];

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum ErrorCause {
    Network,
    EndedEarly,
    Other,
}

impl ErrorCause {
    fn as_str(self) -> &'static str {
        match self {
            Self::Network => "network",
            Self::EndedEarly => "ended_early",
            Self::Other => "other",
        }
    }
}

pub(super) fn find_cause(src: Option<&gst::Object>, debug: &str) -> ErrorCause {
    // The source reports these too, on behalf of whatever downstream refused its data.
    if LOCAL_FLOW_REASONS
        .iter()
        .any(|reason| debug.contains(reason))
    {
        return ErrorCause::Other;
    }
    let mut object = src.cloned();
    while let Some(current) = object {
        let factory = current
            .downcast_ref::<gst::Element>()
            .and_then(|element| element.factory());
        if factory.is_some_and(|factory| NETWORK_ELEMENTS.contains(&factory.name().as_str())) {
            return ErrorCause::Network;
        }
        object = current.parent();
    }
    ErrorCause::Other
}

pub(super) fn report_error(
    event_sink: &Arc<dyn EventSink>,
    kind: &str,
    message: &str,
    cause: ErrorCause,
) {
    let payload = serde_json::json!({
        "kind": kind,
        "message": message,
        "cause": cause.as_str(),
    });
    event_sink.emit("audio-error", payload).ok();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_an_error_of_the_connection_is_a_network_one() {
        gst::init().unwrap();
        let make = |factory| gst::ElementFactory::make(factory).build().unwrap();
        let demuxer = make("dashdemux");
        let segment_queue = make("queue");
        demuxer
            .downcast_ref::<gst::Bin>()
            .unwrap()
            .add(&segment_queue)
            .unwrap();
        let cases = [
            (make("souphttpsrc"), "Not Found (404)", ErrorCause::Network),
            (demuxer, "Couldn't download fragments", ErrorCause::Network),
            (
                segment_queue,
                "streaming stopped, reason error (-5)",
                ErrorCause::Network,
            ),
            (
                make("souphttpsrc"),
                "reason not-negotiated (-4)",
                ErrorCause::Other,
            ),
            (
                make("flacdec"),
                "Could not decode stream",
                ErrorCause::Other,
            ),
            (make("fakesink"), "Could not open device", ErrorCause::Other),
        ];
        for (element, debug, expected) in &cases {
            let src = element.upcast_ref();
            assert_eq!(find_cause(Some(src), debug), *expected, "{debug}");
        }
        assert_eq!(find_cause(None, ""), ErrorCause::Other);
    }
}
