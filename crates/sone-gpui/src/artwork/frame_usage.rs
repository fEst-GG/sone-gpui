use std::collections::{HashMap, HashSet};

use gpui_kit::{ImageId, SharedString, WindowId};

#[derive(Clone, Default)]
pub(super) struct FrameUsage {
    pub(super) keys: HashSet<SharedString>,
    pub(super) images: HashSet<ImageId>,
}

impl FrameUsage {
    pub(super) fn contains(&self, key: &SharedString, id: ImageId) -> bool {
        self.keys.contains(key) || self.images.contains(&id)
    }
}

#[derive(Default)]
pub(super) struct WindowUsage {
    current_frames: HashMap<WindowId, FrameUsage>,
    last_frames: HashMap<WindowId, FrameUsage>,
}

impl WindowUsage {
    pub(super) fn is_drawing(&self, window_id: WindowId) -> bool {
        self.current_frames.contains_key(&window_id)
    }

    pub(super) fn drawing_mut(&mut self, window_id: WindowId) -> &mut FrameUsage {
        self.current_frames.entry(window_id).or_default()
    }

    pub(super) fn finish_frame(
        &mut self,
        window_id: WindowId,
        open_windows: &HashSet<WindowId>,
    ) -> FrameUsage {
        let frame = self.current_frames.remove(&window_id).unwrap_or_default();
        self.last_frames.insert(window_id, frame);
        self.last_frames.retain(|id, _| open_windows.contains(id));
        let mut usage = FrameUsage::default();
        for frame in self
            .last_frames
            .values()
            .chain(self.current_frames.values())
        {
            usage.keys.extend(frame.keys.iter().cloned());
            usage.images.extend(frame.images.iter().copied());
        }
        usage
    }
}
