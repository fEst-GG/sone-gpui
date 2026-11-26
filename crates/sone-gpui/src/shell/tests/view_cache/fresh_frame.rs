use std::borrow::Cow;
use std::collections::HashSet;
use std::sync::{Arc, Mutex};

use gpui_kit::*;

use crate::collection::test_support::wait_until;

#[derive(Clone, Default)]
pub(super) struct LaidOutTexts(Arc<Mutex<HashSet<String>>>);

impl LaidOutTexts {
    pub(super) fn take(&self) -> HashSet<String> {
        std::mem::take(&mut self.0.lock().unwrap())
    }
}

struct RecordingTextSystem {
    inner: NoopTextSystem,
    texts: LaidOutTexts,
}

impl PlatformTextSystem for RecordingTextSystem {
    fn add_fonts(&self, fonts: Vec<Cow<'static, [u8]>>) -> Result<()> {
        self.inner.add_fonts(fonts)
    }

    fn all_font_names(&self) -> Vec<String> {
        self.inner.all_font_names()
    }

    fn font_id(&self, descriptor: &Font) -> Result<FontId> {
        self.inner.font_id(descriptor)
    }

    fn font_metrics(&self, font_id: FontId) -> FontMetrics {
        self.inner.font_metrics(font_id)
    }

    fn typographic_bounds(&self, font_id: FontId, glyph_id: GlyphId) -> Result<Bounds<f32>> {
        self.inner.typographic_bounds(font_id, glyph_id)
    }

    fn advance(&self, font_id: FontId, glyph_id: GlyphId) -> Result<Size<f32>> {
        self.inner.advance(font_id, glyph_id)
    }

    fn glyph_for_char(&self, font_id: FontId, ch: char) -> Option<GlyphId> {
        self.inner.glyph_for_char(font_id, ch)
    }

    fn glyph_raster_bounds(&self, params: &RenderGlyphParams) -> Result<Bounds<DevicePixels>> {
        self.inner.glyph_raster_bounds(params)
    }

    fn rasterize_glyph(
        &self,
        params: &RenderGlyphParams,
        raster_bounds: Bounds<DevicePixels>,
    ) -> Result<(Size<DevicePixels>, Vec<u8>)> {
        self.inner.rasterize_glyph(params, raster_bounds)
    }

    fn layout_line(&self, text: &str, font_size: Pixels, runs: &[FontRun]) -> LineLayout {
        self.texts.0.lock().unwrap().insert(text.to_string());
        self.inner.layout_line(text, font_size, runs)
    }

    fn recommended_rendering_mode(&self, font_id: FontId, font_size: Pixels) -> TextRenderingMode {
        self.inner.recommended_rendering_mode(font_id, font_size)
    }
}

pub(super) fn run_recorded(
    test: impl Fn(&mut TestAppContext, &LaidOutTexts) + std::panic::RefUnwindSafe,
) {
    run_test(
        1,
        &[],
        0,
        &mut |dispatcher, _| {
            let texts = LaidOutTexts::default();
            let text_system = RecordingTextSystem {
                inner: NoopTextSystem,
                texts: texts.clone(),
            };
            let mut cx =
                TestAppContext::build_with_text_system(dispatcher, None, Arc::new(text_system));
            test(&mut cx, &texts);
            cx.run_until_parked();
            cx.update(|cx| cx.quit());
            cx.run_until_parked();
        },
        None,
    );
}

fn describe_frame(cx: &mut VisualTestContext) -> Vec<String> {
    cx.update(|window, _| {
        let quads = window
            .painted_quads()
            .into_iter()
            .map(|quad| format!("{:?}", Quad { order: 0, ..quad }));
        let underlines = window.painted_underlines().into_iter().map(|underline| {
            format!(
                "{:?}",
                Underline {
                    order: 0,
                    ..underline
                }
            )
        });
        let mut primitives: Vec<String> = quads.chain(underlines).collect();
        primitives.sort_unstable();
        primitives
    })
}

pub(super) fn settle(cx: &mut VisualTestContext) {
    wait_until(cx, |cx| {
        cx.update(|window, cx| window.simulate_next_frame(cx)) == 0
    });
}

fn redraw_everything(cx: &mut VisualTestContext) {
    cx.update(|window, cx| {
        window.refresh();
        window.draw(cx).clear(cx);
    });
}

pub(super) fn assert_fresh(label: &str, texts: &LaidOutTexts, cx: &mut VisualTestContext) {
    settle(cx);
    for _ in 0..2 {
        cx.update(|window, cx| window.draw(cx).clear(cx));
    }
    let shown_frame = describe_frame(cx);
    texts.take();
    redraw_everything(cx);
    let missing_texts = texts.take();
    let fresh_frame = describe_frame(cx);
    redraw_everything(cx);
    let uncached_texts = texts.take();

    let stale_texts: Vec<_> = missing_texts.difference(&uncached_texts).collect();
    assert!(
        stale_texts.is_empty(),
        "{label}: not shown: {stale_texts:?}"
    );
    let stale_primitives: Vec<_> = fresh_frame
        .iter()
        .filter(|primitive| !shown_frame.contains(primitive))
        .collect();
    assert!(
        stale_primitives.is_empty() && shown_frame.len() == fresh_frame.len(),
        "{label}: {} primitives shown, {} fresh, not shown: {stale_primitives:#?}",
        shown_frame.len(),
        fresh_frame.len(),
    );
}
