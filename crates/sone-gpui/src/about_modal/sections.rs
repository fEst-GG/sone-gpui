use gpui_kit::*;

use super::AboutModal;
use crate::appearance::{DerivedTheme, TypeRole};

const REPO_URL: &str = "https://github.com/lullabyX/sone";
const RELEASES_URL: &str = "https://github.com/lullabyX/sone/releases";
const ISSUES_URL: &str = "https://github.com/lullabyX/sone/issues";
const LICENSE_URL: &str = "https://github.com/lullabyX/sone/blob/master/LICENSE";
const AUTHOR_URL: &str = "https://github.com/lullabyX";
const PATREON_URL: &str = "https://patreon.com/lullabyX";

fn render_link(
    id: &'static str,
    label: &'static str,
    url: &'static str,
    theme: &DerivedTheme,
) -> Stateful<Div> {
    let accent = theme.accent;
    div()
        .id(id)
        .debug_selector(move || id.to_string())
        .cursor_pointer()
        .hover(move |style| style.text_color(accent))
        .on_click(move |_, _, cx| cx.open_url(url))
        .child(label)
}

fn render_row_link(
    id: &'static str,
    icon: &'static str,
    label: &'static str,
    url: &'static str,
    theme: &DerivedTheme,
) -> Stateful<Div> {
    let primary = theme.text_primary;
    div()
        .id(id)
        .debug_selector(move || id.to_string())
        .flex()
        .items_center()
        .gap(px(6.))
        .text_color(theme.text_secondary)
        .cursor_pointer()
        .hover(move |style| style.text_color(primary))
        .on_click(move |_, _, cx| cx.open_url(url))
        .child(
            svg()
                .path(icon)
                .size(px(14.))
                .text_color(theme.text_secondary),
        )
        .child(label)
}

impl AboutModal {
    pub(super) fn render_close(&self, theme: &DerivedTheme, cx: &mut Context<Self>) -> Div {
        let (muted, primary, hover_bg) = (theme.text_muted, theme.text_primary, theme.bg_inset);
        div()
            .flex()
            .items_center()
            .justify_end()
            .px_3()
            .pt_3()
            .child(
                div()
                    .id("about-close")
                    .debug_selector(|| "about-close".into())
                    .size_8()
                    .flex()
                    .items_center()
                    .justify_center()
                    .rounded_full()
                    .text_color(muted)
                    .cursor_pointer()
                    .hover(move |style| style.bg(hover_bg).text_color(primary))
                    .on_click(cx.listener(|this, _, _, cx| this.close(cx)))
                    .child(svg().path("icons/x.svg").size(px(18.)).text_color(muted)),
            )
    }

    pub(super) fn render_identity(&self, theme: &DerivedTheme) -> Div {
        let muted = theme.text_muted;
        let separator = || div().text_color(muted.opacity(0.6)).child("·");
        div()
            .flex()
            .flex_col()
            .items_center()
            .px_5()
            .pb_4()
            .text_color(muted)
            .child(img("icons/sone-icon.png").size_16().rounded_2xl().mb_3())
            .child(
                div()
                    .text_size(px(20.))
                    .font_weight(TypeRole::TitleMedium.emphasized_weight())
                    .text_color(theme.text_primary)
                    .child("SONE"),
            )
            .child(
                div()
                    .mt_1()
                    .flex()
                    .items_center()
                    .gap_2()
                    .text_size(px(12.))
                    .child(render_link(
                        "about-version",
                        concat!("v", env!("CARGO_PKG_VERSION")),
                        RELEASES_URL,
                        theme,
                    ))
                    .child(separator())
                    .child(render_link("about-license", "GPL-3.0", LICENSE_URL, theme)),
            )
            .child(
                div()
                    .mt_2()
                    .text_size(px(12.))
                    .child("Native Linux client for TIDAL"),
            )
            .child(
                div()
                    .mt_1()
                    .flex()
                    .items_center()
                    .gap(px(4.))
                    .text_size(px(11.))
                    .child("by Hassan Rabbi ·")
                    .child(render_link("about-author", "@lullabyX", AUTHOR_URL, theme)),
            )
    }

    pub(super) fn render_support(&self, theme: &DerivedTheme) -> Div {
        let accent = theme.accent;
        let separator = div()
            .text_size(px(12.))
            .text_color(theme.text_muted.opacity(0.6));
        div()
            .border_t_1()
            .border_color(theme.border_subtle)
            .px_5()
            .py_3()
            .child(
                div()
                    .id("about-patreon")
                    .debug_selector(|| "about-patreon".into())
                    .w_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap_2()
                    .px_4()
                    .py_2()
                    .rounded_md()
                    .bg(accent.opacity(0.1))
                    .text_color(accent)
                    .text_size(px(13.))
                    .font_weight(TypeRole::LabelLarge.weight())
                    .cursor_pointer()
                    .hover(move |style| style.bg(accent.opacity(0.2)))
                    .on_click(|_, _, cx| cx.open_url(PATREON_URL))
                    .child(
                        svg()
                            .path("icons/heart.svg")
                            .size(px(14.))
                            .text_color(accent),
                    )
                    .child("Support development on Patreon"),
            )
            .child(
                div()
                    .mt(px(10.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .gap_4()
                    .text_size(px(12.))
                    .child(render_row_link(
                        "about-github",
                        "icons/github.svg",
                        "GitHub",
                        REPO_URL,
                        theme,
                    ))
                    .child(separator)
                    .child(render_row_link(
                        "about-issues",
                        "icons/circle-dot.svg",
                        "Issues",
                        ISSUES_URL,
                        theme,
                    )),
            )
    }

    pub(super) fn render_disclaimer(&self, theme: &DerivedTheme) -> Div {
        let line = |text: &'static str| {
            div()
                .text_size(px(10.))
                .text_color(theme.text_muted.opacity(0.7))
                .text_center()
                .child(text)
        };
        div()
            .border_t_1()
            .border_color(theme.border_subtle)
            .px_5()
            .py_3()
            .flex()
            .flex_col()
            .gap_1()
            .child(line(
                "Unofficial streaming client. Requires a valid TIDAL subscription.",
            ))
            .child(line("All trademarks belong to their respective owners."))
    }
}
