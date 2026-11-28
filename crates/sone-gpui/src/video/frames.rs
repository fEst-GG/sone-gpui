use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use gpui_kit::RenderImage;
use sone_audio::video::{VideoFrame, VideoSink};
use tokio::sync::mpsc::UnboundedSender;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum FrameSignal {
    Frame,
    End,
}

pub(super) struct FrameSlot {
    latest_frame: Mutex<Option<Arc<RenderImage>>>,
    is_signaled: AtomicBool,
    signals: UnboundedSender<FrameSignal>,
}

impl FrameSlot {
    pub(super) fn new(signals: UnboundedSender<FrameSignal>) -> Self {
        Self {
            latest_frame: Mutex::default(),
            is_signaled: AtomicBool::new(false),
            signals,
        }
    }

    pub(super) fn take(&self) -> Option<Arc<RenderImage>> {
        self.is_signaled.store(false, Ordering::Release);
        self.latest_frame
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take()
    }
}

impl VideoSink for FrameSlot {
    fn on_frame(&self, frame: VideoFrame) {
        let Some(image) = to_render_image(frame) else {
            return;
        };
        *self
            .latest_frame
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(image);
        if !self.is_signaled.swap(true, Ordering::AcqRel) {
            let _ = self.signals.send(FrameSignal::Frame);
        }
    }

    fn on_end_of_stream(&self) {
        let _ = self.signals.send(FrameSignal::End);
    }
}

pub(super) fn to_render_image(frame: VideoFrame) -> Option<Arc<RenderImage>> {
    let buffer = image::RgbaImage::from_raw(frame.width, frame.height, frame.bgra)?;
    Some(Arc::new(RenderImage::new([image::Frame::new(buffer)])))
}
