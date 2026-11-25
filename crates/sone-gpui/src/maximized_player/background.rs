use std::sync::Arc;

use gpui_kit::*;

use crate::appearance::DerivedTheme;
use crate::artwork::{lookup_player_backdrop, render_image, to_tidal_image_url};

const COVER_SCALE: f32 = 1.1;
const DARK_SCRIM_ALPHA: f32 = 0.6;
const LIGHT_SCRIM_ALPHA: f32 = 0.45;

#[derive(Default)]
pub struct BackdropLayer {
    image: Option<Arc<RenderImage>>,
}

impl BackdropLayer {
    pub fn update(
        &mut self,
        cover_id: Option<&str>,
        longest_side: f32,
        is_dark: bool,
        window: &mut Window,
        cx: &mut App,
    ) {
        let Some(url) = cover_id.and_then(|id| to_tidal_image_url(id, 320)) else {
            return;
        };
        if let Some(image) = lookup_player_backdrop(&url, longest_side, is_dark, window, cx) {
            self.image = Some(image);
        }
    }

    pub fn reset(&mut self) {
        self.image = None;
    }
}

pub fn render_background(
    layer: &BackdropLayer,
    viewport: Size<Pixels>,
    theme: &DerivedTheme,
) -> impl IntoElement {
    let base = if theme.is_dark {
        rgb(0x000000)
    } else {
        theme.bg_base
    };
    let scrim = if theme.is_dark {
        rgba(0x000000ff).alpha(DARK_SCRIM_ALPHA)
    } else {
        theme.bg_base.alpha(LIGHT_SCRIM_ALPHA)
    };
    div()
        .absolute()
        .inset_0()
        .overflow_hidden()
        .bg(base)
        .children(layer.image.as_ref().map(|image| {
            let side = viewport.width.max(viewport.height) * COVER_SCALE;
            div()
                .debug_selector(|| "maximized-backdrop".to_string())
                .absolute()
                .left((viewport.width - side) / 2.)
                .top((viewport.height - side) / 2.)
                .size(side)
                .child(render_image(image).size_full().object_fit(ObjectFit::Cover))
        }))
        .child(div().absolute().inset_0().bg(scrim))
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use gpui_kit::base::Root;
    use gpui_kit::{
        div, point, px, size, AppContext, Context, IntoElement, ParentElement, Render, RenderImage,
        Styled, TestAppContext, Window,
    };

    use super::{render_background, BackdropLayer, COVER_SCALE};
    use crate::appearance::{apply_theme, DerivedTheme, DEFAULT_THEME};

    struct Harness {
        layer: BackdropLayer,
    }

    impl Render for Harness {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let theme = *DerivedTheme::global(cx);
            div().relative().size_full().child(render_background(
                &self.layer,
                window.viewport_size(),
                &theme,
            ))
        }
    }

    #[gpui_kit::test]
    fn the_backdrop_is_a_square_centered_on_the_window_at_every_aspect_ratio(
        cx: &mut TestAppContext,
    ) {
        cx.update(|cx| {
            gpui_kit::init(cx);
            apply_theme(DEFAULT_THEME, cx);
        });
        let (_, cx) = cx.add_window_view(|window, cx| {
            let harness = cx.new(|_| Harness {
                layer: BackdropLayer {
                    image: Some(Arc::new(RenderImage::new(Vec::new()))),
                },
            });
            Root::new(harness, window, cx)
        });
        for (width, height) in [(1600., 900.), (700., 1200.), (900., 900.)] {
            cx.simulate_resize(size(px(width), px(height)));
            cx.update(|window, cx| window.draw(cx).clear(cx));
            let art = cx.debug_bounds("maximized-backdrop").unwrap();
            let side = width.max(height) * COVER_SCALE;
            assert_eq!(f32::from(art.size.width), side);
            assert_eq!(f32::from(art.size.height), side);
            assert_eq!(art.center(), point(px(width / 2.), px(height / 2.)));
        }
    }
}
