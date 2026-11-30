use std::sync::{Arc, OnceLock};
use std::time::Duration;

use gpui_kit::component::VirtualListScrollHandle;
use gpui_kit::*;

use super::blobs::{Blob, BLOBS};
use super::header::HEADER_HEIGHT;
use crate::appearance::DerivedTheme;
use crate::artwork::encode_rgba_png;

const FRAME_INTERVAL: Duration = Duration::from_millis(66);

pub struct Banner {
    elapsed: Duration,
    _frame_task: Task<()>,
}

impl Banner {
    pub fn new(
        scroll_handle: VirtualListScrollHandle,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let frame_task = cx.spawn_in(window, async move |this, cx| {
            let mut last_frame = cx.background_executor().now();
            loop {
                cx.background_executor().timer(FRAME_INTERVAL).await;
                let now = cx.background_executor().now();
                let step = now - last_frame;
                last_frame = now;
                let is_alive = this
                    .update_in(cx, |this, window, cx| {
                        let is_in_view = -scroll_handle.offset().y < px(HEADER_HEIGHT);
                        if is_in_view && window.is_window_active() {
                            this.elapsed += step;
                            cx.notify();
                        }
                    })
                    .is_ok();
                if !is_alive {
                    break;
                }
            }
        });
        Self {
            elapsed: Duration::ZERO,
            _frame_task: frame_task,
        }
    }
}

const TEXTURE_SIZE: usize = 128;
// Sampling an enlarged texture at its edge blends in the neighbor it has in gpui's atlas.
const CLIPPED_EDGE: f32 = 1. / (TEXTURE_SIZE as f32 - 2.);
const PROFILE: [(f32, f32); 6] = [
    (0., 1.),
    (0.46, 0.98),
    (0.6, 0.84),
    (0.73, 0.5),
    (0.86, 0.16),
    (1., 0.),
];

fn compute_profile_alpha(radius: f32) -> f32 {
    let next = PROFILE
        .iter()
        .position(|(stop, _)| *stop >= radius)
        .unwrap_or(PROFILE.len() - 1)
        .max(1);
    let ((from, from_alpha), (to, to_alpha)) = (PROFILE[next - 1], PROFILE[next]);
    let progress = ((radius - from) / (to - from)).clamp(0., 1.);
    from_alpha + (to_alpha - from_alpha) * progress
}

fn bake_texture(color: u32) -> Arc<Image> {
    let [red, green, blue] = [(color >> 16) as u8, (color >> 8) as u8, color as u8];
    let mut rgba = Vec::with_capacity(TEXTURE_SIZE * TEXTURE_SIZE * 4);
    for row in 0..TEXTURE_SIZE {
        for column in 0..TEXTURE_SIZE {
            let x = (column as f32 + 0.5) / TEXTURE_SIZE as f32 * 2. - 1.;
            let y = (row as f32 + 0.5) / TEXTURE_SIZE as f32 * 2. - 1.;
            let alpha = compute_profile_alpha((x * x + y * y).sqrt());
            rgba.extend([red, green, blue, (alpha * 255.).round() as u8]);
        }
    }
    let png = encode_rgba_png(&rgba, TEXTURE_SIZE as u32, TEXTURE_SIZE as u32);
    Arc::new(Image::from_bytes(ImageFormat::Png, png))
}

fn blob_textures() -> &'static [Arc<Image>; 3] {
    static TEXTURES: OnceLock<[Arc<Image>; 3]> = OnceLock::new();
    TEXTURES.get_or_init(|| std::array::from_fn(|index| bake_texture(BLOBS[index].color)))
}

fn render_blob(blob: &Blob, texture: &Arc<Image>, time_secs: f32) -> Div {
    let state = blob.state_at(time_secs);
    let center = [
        blob.origin[0] + blob.size[0] / 2. + state.offset[0] * blob.size[0],
        blob.origin[1] + blob.size[1] / 2. + state.offset[1] * blob.size[1],
    ];
    let half = [
        blob.size[0] / 2. * state.scale,
        blob.size[1] / 2. * state.scale,
    ];
    div()
        .absolute()
        .left(relative(center[0] - half[0]))
        .top(relative(center[1] - half[1]))
        .w(relative(half[0] * 2.))
        .h(relative(half[1] * 2.))
        .opacity(state.opacity)
        .overflow_hidden()
        .child(
            img(texture.clone())
                .absolute()
                .left(relative(-CLIPPED_EDGE))
                .top(relative(-CLIPPED_EDGE))
                .w(relative(1. + 2. * CLIPPED_EDGE))
                .h(relative(1. + 2. * CLIPPED_EDGE))
                .object_fit(ObjectFit::Fill),
        )
}

fn render_right_tint(base: Rgba) -> Div {
    let half = |from: f32, to: f32| {
        div().h_full().w(relative(0.5)).bg(linear_gradient(
            90.,
            linear_color_stop(base.alpha(from), 0.),
            linear_color_stop(base.alpha(to), 1.),
        ))
    };
    div()
        .absolute()
        .inset_0()
        .flex()
        .child(half(0., 0.2))
        .child(half(0.2, 0.6))
}

impl Render for Banner {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        let time_secs = self.elapsed.as_secs_f32();
        let textures = blob_textures();
        div()
            .absolute()
            .inset_0()
            .overflow_hidden()
            .children(
                BLOBS
                    .iter()
                    .zip(textures)
                    .map(|(blob, texture)| render_blob(blob, texture, time_secs)),
            )
            .child(div().absolute().inset_0().bg(theme.bg_base.alpha(0.6)))
            .child(render_right_tint(theme.bg_base))
            .child(div().absolute().inset_0().bg(linear_gradient(
                180.,
                linear_color_stop(theme.bg_surface.alpha(0.), 0.7),
                linear_color_stop(theme.bg_surface, 1.),
            )))
    }
}
