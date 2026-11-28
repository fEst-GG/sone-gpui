use std::sync::Arc;

use gpui_kit::*;

#[derive(Default)]
pub struct VideoSurface {
    frame: Option<Arc<RenderImage>>,
    stale_frames: Vec<Arc<RenderImage>>,
}

impl VideoSurface {
    pub(super) fn show(&mut self, image: Arc<RenderImage>, cx: &mut Context<Self>) {
        if let Some(previous) = self.frame.replace(image) {
            // Stale frames last only until the next paint, so a second one was never painted.
            match self.stale_frames.is_empty() {
                true => self.stale_frames.push(previous),
                false => cx.drop_image(previous, None),
            }
        }
        cx.notify();
    }

    pub(super) fn clear(&mut self, cx: &mut Context<Self>) {
        for image in self.stale_frames.drain(..).chain(self.frame.take()) {
            cx.drop_image(image, None);
        }
        cx.notify();
    }

    #[cfg(test)]
    pub(super) fn frame(&self) -> Option<&Arc<RenderImage>> {
        self.frame.as_ref()
    }

    #[cfg(test)]
    pub(super) fn stale_count(&self) -> usize {
        self.stale_frames.len()
    }
}

impl Render for VideoSurface {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let image = self.frame.clone();
        let stale_frames = std::mem::take(&mut self.stale_frames);
        canvas(
            |_, _, _| {},
            move |bounds, (), window, _| {
                if let Some(image) = image {
                    let frame_bounds = ObjectFit::Contain.get_bounds(bounds, image.size(0));
                    let corners = Corners::default();
                    let result =
                        window.paint_image(frame_bounds, frame_bounds, corners, image, 0, false);
                    if let Err(e) = result {
                        log::warn!("[video] a frame could not be painted: {e}");
                    }
                }
                for image in stale_frames {
                    let _ = window.drop_image(image);
                }
            },
        )
        .size_full()
    }
}
