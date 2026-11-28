use std::sync::Arc;

use gst::prelude::*;
use gstreamer as gst;
use gstreamer_app as gst_app;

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

pub(crate) fn is_video_pad(pad: &gst::Pad) -> bool {
    pad.current_caps()
        .and_then(|caps| {
            caps.structure(0)
                .map(|structure| structure.name().as_str().starts_with("video/"))
        })
        .unwrap_or(false)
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
    let elements = [&queue, &convert, appsink.upcast_ref()];
    bin.add_many(elements)
        .map_err(|e| format!("Failed to add the video branch: {e}"))?;
    let result = link_branch(elements, pad);
    if result.is_err() {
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
mod tests;
