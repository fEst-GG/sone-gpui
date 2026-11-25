use gpui_kit::*;

use crate::appearance::DerivedTheme;
use crate::pages::item_grid::{render_grid_skeleton, SKELETON_COUNT};
use crate::pages::page::{
    animate_pulse, render_page_container, render_page_root, render_skeleton_bar,
};

pub(super) fn render_skeleton(theme: &DerivedTheme) -> Div {
    render_page_root(theme).child(
        render_page_container()
            .child(
                div()
                    .debug_selector(|| "skeleton-library-header".into())
                    .px_8()
                    .pt_10()
                    .pb_6()
                    .child(div().mb_2().child(render_skeleton_bar(
                        px(256.).into(),
                        32.,
                        theme.bg_surface_hover,
                    )))
                    .child(render_skeleton_bar(
                        px(128.).into(),
                        16.,
                        theme.bg_surface_hover,
                    )),
            )
            .child(
                div()
                    .debug_selector(|| "skeleton-library-filter".into())
                    .px_8()
                    .pb_4()
                    .child(animate_pulse(
                        div()
                            .w_full()
                            .h(px(36.))
                            .rounded_md()
                            .bg(theme.bg_surface_hover.alpha(0.6)),
                    )),
            )
            .child(
                div()
                    .px_8()
                    .pb_8()
                    .child(render_grid_skeleton(1000., SKELETON_COUNT, theme)),
            ),
    )
}
