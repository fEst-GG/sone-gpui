use std::sync::Arc;

use gpui_kit::*;

use crate::appearance::DerivedTheme;
use crate::artwork::{lookup_player_backdrop, to_tidal_image_url};

const COVER_SCALE: f32 = 1.1;
const DARK_SCRIM_ALPHA: f32 = 0.6;
const LIGHT_SCRIM_ALPHA: f32 = 0.45;

#[derive(Default)]
pub struct BackdropLayer {
    image: Option<Arc<Image>>,
}

impl BackdropLayer {
    pub fn update(
        &mut self,
        cover_id: Option<&str>,
        longest_side: f32,
        is_dark: bool,
        cx: &mut App,
    ) {
        let Some(url) = cover_id.and_then(|id| to_tidal_image_url(id, 320)) else {
            return;
        };
        if let Some(image) = lookup_player_backdrop(&url, longest_side, is_dark, cx) {
            self.image = Some(image);
        }
    }

    pub fn reset(&mut self) {
        self.image = None;
    }
}

pub fn render_background(layer: &BackdropLayer, theme: &DerivedTheme) -> impl IntoElement {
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
            let margin = (COVER_SCALE - 1.) / 2.;
            div()
                .absolute()
                .top(relative(-margin))
                .left(relative(-margin))
                .w(relative(COVER_SCALE))
                .h(relative(COVER_SCALE))
                .child(img(image.clone()).size_full().object_fit(ObjectFit::Cover))
        }))
        .child(div().absolute().inset_0().bg(scrim))
}
