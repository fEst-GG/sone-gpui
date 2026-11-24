use std::time::{Duration, Instant};

use gpui_kit::component::VirtualListScrollHandle;
use gpui_kit::*;

use super::blobs::BLOBS;
use super::header::HEADER_HEIGHT;
use crate::appearance::DerivedTheme;

const FRAME_INTERVAL: Duration = Duration::from_millis(66);
const CORE_SCALE: f32 = 0.73;
const BLUR_SCALE: f32 = 0.27;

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
            let mut last_frame = Instant::now();
            loop {
                cx.background_executor().timer(FRAME_INTERVAL).await;
                let now = Instant::now();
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

fn list_shadows(
    bounds: Bounds<Pixels>,
    time_secs: f32,
) -> Vec<(Bounds<Pixels>, Pixels, BoxShadow)> {
    let (width, height) = (f32::from(bounds.size.width), f32::from(bounds.size.height));
    BLOBS
        .iter()
        .map(|blob| {
            let state = blob.state_at(time_secs);
            let box_size = [blob.size[0] * width, blob.size[1] * height];
            let center = point(
                bounds.origin.x
                    + px(blob.origin[0] * width + box_size[0] * (0.5 + state.offset[0])),
                bounds.origin.y
                    + px(blob.origin[1] * height + box_size[1] * (0.5 + state.offset[1])),
            );
            let core = size(
                px(box_size[0] * state.scale * CORE_SCALE),
                px(box_size[1] * state.scale * CORE_SCALE),
            );
            let shorter_side = core.width.min(core.height);
            let shadow = BoxShadow {
                color: rgb(blob.color).alpha(state.opacity).into(),
                offset: point(px(0.), px(0.)),
                blur_radius: shorter_side * BLUR_SCALE * 2.,
                spread_radius: px(0.),
                inset: false,
            };
            (Bounds::centered_at(center, core), shorter_side / 2., shadow)
        })
        .collect()
}

impl Render for Banner {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        let time_secs = self.elapsed.as_secs_f32();
        div()
            .absolute()
            .inset_0()
            .overflow_hidden()
            .child(
                canvas(
                    |_, _, _| {},
                    move |bounds, _, window, _| {
                        window.with_content_mask(Some(ContentMask { bounds }), |window| {
                            for (core, radius, shadow) in list_shadows(bounds, time_secs) {
                                window.paint_drop_shadows(core, Corners::all(radius), &[shadow]);
                            }
                        });
                    },
                )
                .absolute()
                .size_full(),
            )
            .child(div().absolute().inset_0().bg(theme.bg_base.alpha(0.6)))
            .child(div().absolute().inset_0().bg(linear_gradient(
                90.,
                linear_color_stop(theme.bg_base.alpha(0.), 0.),
                linear_color_stop(theme.bg_base.alpha(0.6), 1.),
            )))
            .child(div().absolute().inset_0().bg(linear_gradient(
                180.,
                linear_color_stop(theme.bg_surface.alpha(0.), 0.7),
                linear_color_stop(theme.bg_surface, 1.),
            )))
    }
}
