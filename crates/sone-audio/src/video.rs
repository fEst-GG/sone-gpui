use std::sync::Arc;

use gst::prelude::*;
use gstreamer as gst;
use gstreamer_app as gst_app;

use crate::audio::{STREAM_BUFFER_DURATION_NS, STREAM_BUFFER_SIZE_BYTES};

const BYTES_PER_PIXEL: usize = 4;

pub struct VideoFrame {
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
}

pub trait VideoSink: Send + Sync {
    fn on_frame(&self, frame: VideoFrame);
    fn on_end_of_stream(&self);
}

// The legacy hlsdemux under uridecodebin switches variants through a new pad group whose decoder
// negotiates before the video branch links, so a hardware decoder settles on GPU memory that
// videoconvert refuses. hlsdemux2, which needs uridecodebin3, switches on the same pads.
pub(crate) fn make_video_decodebin(uri: &str) -> Result<gst::Element, String> {
    let decodebin = gst::ElementFactory::make("uridecodebin3")
        .property("uri", uri)
        .property("buffer-duration", STREAM_BUFFER_DURATION_NS)
        .property("buffer-size", STREAM_BUFFER_SIZE_BYTES)
        .property("use-buffering", true)
        .build()
        .map_err(|e| format!("Failed to create uridecodebin3: {e}"))?;
    let bin = decodebin
        .downcast_ref::<gst::Bin>()
        .ok_or("uridecodebin3 is not a bin")?;
    bin.connect_deep_element_added(|_, _, element| {
        let Some(factory) = element.factory() else {
            return;
        };
        match factory.name().as_str() {
            "hlsdemux2" => element.set_property("start-bitrate", u32::MAX),
            "hlsdemux" => start_legacy_hls_on_top_variant(element),
            _ => {}
        }
        let class = factory.metadata(gst::ELEMENT_METADATA_KLASS).unwrap_or("");
        if ["Demuxer", "Decoder", "Source"]
            .iter()
            .any(|kind| class.contains(kind))
        {
            log::debug!("[video] using {}", factory.name());
        }
    });
    decodebin.connect_pad_removed(|_, pad| {
        log::debug!("[video] the decoder removed pad {}", pad.name());
    });
    Ok(decodebin)
}

const MAX_CONNECTION_SPEED_KBPS: u32 = 4_294_967;

// hlsdemux has no start-bitrate: it picks its first variant from connection-speed (0 = the
// playlist's first entry), and while that is non-zero it stops measuring fragments, so it is
// cleared once data flows.
fn start_legacy_hls_on_top_variant(demuxer: &gst::Element) {
    demuxer.set_property("connection-speed", MAX_CONNECTION_SPEED_KBPS);
    demuxer.connect_pad_added(|demuxer, pad| {
        let demuxer = demuxer.downgrade();
        pad.add_probe(gst::PadProbeType::BUFFER, move |_, _| {
            if let Some(demuxer) = demuxer.upgrade() {
                demuxer.set_property("connection-speed", 0u32);
            }
            gst::PadProbeReturn::Remove
        });
    });
}

pub(crate) fn pad_stream_type(pad: &gst::Pad) -> Option<gst::StreamType> {
    let Some(caps) = pad.current_caps() else {
        return pad.stream().map(|stream| stream.stream_type());
    };
    let name = caps.structure(0)?.name();
    Some(if name.starts_with("video/") {
        gst::StreamType::VIDEO
    } else if name.starts_with("audio/") {
        gst::StreamType::AUDIO
    } else {
        gst::StreamType::UNKNOWN
    })
}

pub(crate) fn is_video_pad(pad: &gst::Pad) -> bool {
    pad_stream_type(pad).is_some_and(|kind| kind.contains(gst::StreamType::VIDEO))
}

pub(crate) fn link_video_pad(
    sink: Option<&Arc<dyn VideoSink>>,
    pipeline: &gst::glib::WeakRef<gst::Pipeline>,
    pad: &gst::Pad,
) {
    let (Some(sink), Some(pipeline)) = (sink, pipeline.upgrade()) else {
        return;
    };
    if let Err(e) = attach_video_branch(pipeline.upcast_ref(), pad, Arc::clone(sink)) {
        log::error!("[video] failed to attach the video branch: {e}");
    }
}

pub(crate) fn attach_video_branch(
    bin: &gst::Bin,
    pad: &gst::Pad,
    sink: Arc<dyn VideoSink>,
) -> Result<(), String> {
    let queue = gst::ElementFactory::make("queue")
        .build()
        .map_err(|e| format!("Failed to create video queue: {e}"))?;
    let convert = gst::ElementFactory::make("videoconvert")
        .build()
        .map_err(|e| format!("Failed to create videoconvert: {e}"))?;
    let appsink = gst_app::AppSink::builder()
        .caps(
            &gst::Caps::builder("video/x-raw")
                .field("format", "BGRA")
                .build(),
        )
        .max_buffers(2)
        .drop(true)
        .build();
    let end_sink = Arc::clone(&sink);
    appsink.set_callbacks(
        gst_app::AppSinkCallbacks::builder()
            .new_sample(move |appsink| {
                let sample = appsink.pull_sample().map_err(|_| gst::FlowError::Eos)?;
                if let Some(frame) = read_frame(&sample) {
                    sink.on_frame(frame);
                }
                Ok(gst::FlowSuccess::Ok)
            })
            .eos(move |_| end_sink.on_end_of_stream())
            .build(),
    );
    if let Some(queue_pad) = queue.static_pad("sink") {
        queue_pad.add_probe(gst::PadProbeType::EVENT_DOWNSTREAM, |_, info| {
            if let Some(gst::PadProbeData::Event(event)) = &info.data {
                if let gst::EventView::Caps(caps) = event.view() {
                    log::debug!("[video] decoded caps {}", caps.caps());
                }
            }
            gst::PadProbeReturn::Ok
        });
    }
    let elements = [&queue, &convert, appsink.upcast_ref()];
    bin.add_many(elements)
        .map_err(|e| format!("Failed to add the video branch: {e}"))?;
    let result = link_branch(elements, pad);
    if result.is_ok() {
        log::debug!("[video] linked pad {} to a new video branch", pad.name());
    } else {
        for element in elements {
            let _ = element.set_state(gst::State::Null);
            let _ = bin.remove(element);
        }
    }
    result
}

fn link_branch(elements: [&gst::Element; 3], pad: &gst::Pad) -> Result<(), String> {
    gst::Element::link_many(elements)
        .map_err(|e| format!("Failed to link the video branch: {e}"))?;
    for element in elements {
        element
            .sync_state_with_parent()
            .map_err(|e| format!("Failed to start the video branch: {e}"))?;
    }
    let queue_pad = elements[0]
        .static_pad("sink")
        .ok_or("the video queue has no sink pad")?;
    pad.link(&queue_pad)
        .map_err(|e| format!("Failed to link the video pad: {e:?}"))?;
    Ok(())
}

fn read_frame(sample: &gst::Sample) -> Option<VideoFrame> {
    let structure = sample.caps()?.structure(0)?;
    let width = u32::try_from(structure.get::<i32>("width").ok()?).ok()?;
    let height = u32::try_from(structure.get::<i32>("height").ok()?).ok()?;
    let map = sample.buffer()?.map_readable().ok()?;
    let bgra = copy_pixels(&map, width as usize, height as usize)?;
    Some(VideoFrame {
        width,
        height,
        bgra,
    })
}

// The appsink offers no video meta, so videoconvert writes rows without padding.
fn copy_pixels(data: &[u8], width: usize, height: usize) -> Option<Vec<u8>> {
    data.get(..width * height * BYTES_PER_PIXEL)
        .map(<[u8]>::to_vec)
}

#[cfg(test)]
pub(crate) mod tests;
