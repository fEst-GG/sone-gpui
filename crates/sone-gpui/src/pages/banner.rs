use std::time::Duration;

use gpui_kit::*;

use crate::animation::{Curve, Motion, TimingExt};
use crate::appearance::DerivedTheme;
use crate::artwork::{lookup_backdrop, render_image, TidalImage};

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
    window: &mut Window,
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
            let Some(backdrop) = lookup_backdrop(&url, window, cx) else {
                return banner;
            };
            div()
                .absolute()
                .top_0()
                .left_0()
                .w_full()
                .aspect_square()
                .child(
                    render_image(&backdrop)
                        .size_full()
                        .object_fit(ObjectFit::Fill),
                )
        }
        BannerVariant::Dark => div()
            .debug_selector(|| "banner-art".to_string())
            .absolute()
            .top(relative(0.5))
            .mt(relative(-0.5))
            .left_0()
            .w_full()
            .aspect_square()
            .child(TidalImage::new(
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
            .with_timing(
                SharedString::from(format!("banner-fade-{url}")),
                Motion::read(cx).timing(Duration::from_millis(300), Curve::Linear),
                |this, delta| this.opacity(delta),
            ),
    )
}

#[cfg(test)]
mod tests {
    use gpui_kit::{
        div, px, AppContext, Context, InteractiveElement, IntoElement, ParentElement, Render,
        Styled, TestAppContext, Window,
    };

    use super::{render_cover_banner, to_low_resolution_url, BannerVariant};
    use crate::appearance::DerivedTheme;
    use crate::pages::test_support::{open_page, open_player, read_bounds};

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

    struct BannerHarness;

    impl Render for BannerHarness {
        fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            let theme = *DerivedTheme::global(cx);
            div()
                .debug_selector(|| "banner-box".to_string())
                .w(px(600.))
                .h(px(300.))
                .relative()
                .child(render_cover_banner(
                    Some("https://example.com/cover.jpg".into()),
                    BannerVariant::Dark,
                    &theme,
                    window,
                    cx,
                ))
        }
    }

    #[gpui_kit::test]
    fn dark_banner_art_is_centered_vertically_in_the_banner(cx: &mut TestAppContext) {
        open_player(cx);
        let harness = cx.new(|_| BannerHarness);
        let cx = open_page(cx, harness.into());

        let art = read_bounds(cx, "banner-art");
        let banner = read_bounds(cx, "banner-box");

        assert_eq!(f32::from(art.size.width), 600.);
        assert_eq!(f32::from(art.size.height), 600.);
        assert_eq!(art.center().y, banner.center().y);
    }
}
