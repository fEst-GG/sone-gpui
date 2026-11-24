use std::time::Duration;

use gpui_kit::*;

use crate::appearance::DerivedTheme;
use crate::artwork::{lookup_backdrop, TidalImage};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum BannerVariant {
    Blur,
    Dark,
}

pub fn to_low_resolution_url(url: &str) -> String {
    let Some((prefix, file)) = url.rsplit_once('/') else {
        return url.to_string();
    };
    let is_sized = file
        .strip_suffix(".jpg")
        .and_then(|name| name.split_once('x'))
        .is_some_and(|(width, height)| {
            !width.is_empty()
                && !height.is_empty()
                && width.chars().all(|c| c.is_ascii_digit())
                && height.chars().all(|c| c.is_ascii_digit())
        });
    if is_sized {
        format!("{prefix}/160x160.jpg")
    } else {
        url.to_string()
    }
}

fn render_tint_half(base: Rgba, from_alpha: f32, to_alpha: f32) -> Div {
    div().h_full().w(relative(0.5)).bg(linear_gradient(
        90.,
        linear_color_stop(base.alpha(from_alpha), 0.),
        linear_color_stop(base.alpha(to_alpha), 1.),
    ))
}

pub fn render_cover_banner(
    image: Option<SharedString>,
    variant: BannerVariant,
    theme: &DerivedTheme,
    cx: &mut App,
) -> Div {
    let base = theme.bg_base;
    let fade_start = match variant {
        BannerVariant::Blur => 0.5,
        BannerVariant::Dark => 0.22,
    };
    let tint_alphas = match variant {
        BannerVariant::Blur => [0., 0.1, 0.6],
        BannerVariant::Dark => [0.3, 0.7, 0.],
    };
    let wash = base.alpha(0.5);
    let page_edge = theme.bg_surface;
    let banner = div().absolute().inset_0().overflow_hidden();
    let Some(url) = image else {
        return banner;
    };
    let art = match variant {
        BannerVariant::Blur => {
            let Some(backdrop) = lookup_backdrop(&url, cx) else {
                return banner;
            };
            div()
                .absolute()
                .top_0()
                .left_0()
                .w_full()
                .aspect_square()
                .child(img(backdrop).size_full().object_fit(ObjectFit::Fill))
        }
        BannerVariant::Dark => div().absolute().inset_0().child(TidalImage::new(
            Some(url.clone()),
            crate::artwork::ImageKind::Album,
        )),
    };
    banner.child(
        div()
            .absolute()
            .inset_0()
            .child(art)
            .child(div().absolute().inset_0().bg(wash))
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .flex()
                    .child(render_tint_half(base, tint_alphas[0], tint_alphas[1]))
                    .child(render_tint_half(base, tint_alphas[1], tint_alphas[2])),
            )
            .child(div().absolute().inset_0().bg(linear_gradient(
                180.,
                linear_color_stop(page_edge.alpha(0.), fade_start),
                linear_color_stop(page_edge, 1.),
            )))
            .with_animation(
                SharedString::from(format!("banner-fade-{url}")),
                Animation::new(Duration::from_millis(300)),
                |this, delta| this.opacity(delta),
            ),
    )
}

#[cfg(test)]
mod tests {
    use super::to_low_resolution_url;

    #[test]
    fn sized_cover_urls_drop_to_the_smallest_size() {
        assert_eq!(
            to_low_resolution_url("https://resources.tidal.com/images/a/b/640x640.jpg"),
            "https://resources.tidal.com/images/a/b/160x160.jpg"
        );
        assert_eq!(
            to_low_resolution_url("https://x.com/cover.png"),
            "https://x.com/cover.png"
        );
    }
}
