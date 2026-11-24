use gpui_kit::*;

use crate::appearance::DerivedTheme;
use crate::artwork::TidalImage;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum BannerVariant {
    Blur,
    Dark,
}

pub fn low_resolution_url(url: &str) -> String {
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

pub fn render_cover_banner(
    image: Option<SharedString>,
    variant: BannerVariant,
    theme: &DerivedTheme,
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
    if image.is_none() {
        return banner;
    }
    banner
        .child(
            div()
                .absolute()
                .inset_0()
                .child(TidalImage::new(image, crate::artwork::ImageKind::Album)),
        )
        .child(div().absolute().inset_0().bg(wash))
        .child(div().absolute().inset_0().bg(linear_gradient(
            90.,
            linear_color_stop(base.alpha(tint_alphas[0]), 0.),
            linear_color_stop(base.alpha(tint_alphas[2]), 1.),
        )))
        .child(div().absolute().inset_0().bg(linear_gradient(
            180.,
            linear_color_stop(page_edge.alpha(0.), fade_start),
            linear_color_stop(page_edge, 1.),
        )))
}

#[cfg(test)]
mod tests {
    use super::low_resolution_url;

    #[test]
    fn sized_cover_urls_drop_to_the_smallest_size() {
        assert_eq!(
            low_resolution_url("https://resources.tidal.com/images/a/b/640x640.jpg"),
            "https://resources.tidal.com/images/a/b/160x160.jpg"
        );
        assert_eq!(
            low_resolution_url("https://x.com/cover.png"),
            "https://x.com/cover.png"
        );
    }
}
