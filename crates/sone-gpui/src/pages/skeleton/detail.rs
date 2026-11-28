use gpui_kit::*;

use super::render_bar;
use crate::appearance::DerivedTheme;
use crate::pages::page::{
    animate_pulse, page_side_padding, render_page_container, render_page_root,
};

const TRACK_ROW_COUNT: usize = 8;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum DetailKind {
    Album,
    Playlist,
    Mix,
}

fn render_header(kind: DetailKind, theme: &DerivedTheme, cx: &App) -> Div {
    let bar = |width: Length, height: f32| render_bar(theme, width, height, px(999.));
    let title = render_bar(theme, relative(0.55), 36., px(8.));
    let mut text = div()
        .flex()
        .flex_col()
        .flex_1()
        .min_w_0()
        .gap_2()
        .pb_2()
        .child(bar(px(64.).into(), 12.))
        .child(title);
    text = match kind {
        DetailKind::Album => text.child(
            div()
                .mt_2()
                .flex()
                .items_center()
                .gap_2()
                .child(bar(px(24.).into(), 24.))
                .child(bar(px(128.).into(), 14.)),
        ),
        _ => text.child(div().mt_2().child(bar(px(112.).into(), 14.))),
    };
    if kind == DetailKind::Playlist {
        text = text.child(bar(relative(0.6).into(), 14.));
    }
    text = text.child(bar(px(160.).into(), 12.));
    if kind == DetailKind::Album {
        text = text.child(
            div()
                .flex()
                .items_center()
                .gap_2()
                .child(bar(px(40.).into(), 12.))
                .child(render_bar(theme, px(64.), 16., px(4.))),
        );
    }
    div()
        .px(page_side_padding(cx))
        .pt_8()
        .pb_8()
        .flex()
        .items_end()
        .gap(px(28.))
        .child(animate_pulse(
            div()
                .size(px(232.))
                .flex_shrink_0()
                .rounded_lg()
                .bg(theme.hl_med),
        ))
        .child(text)
}

fn render_controls(theme: &DerivedTheme, cx: &App) -> Div {
    div()
        .debug_selector(|| "skeleton-detail-controls".into())
        .px(page_side_padding(cx))
        .py_5()
        .flex()
        .items_center()
        .justify_between()
        .child(
            div()
                .flex()
                .items_center()
                .gap_3()
                .child(render_bar(theme, px(96.), 40., px(999.)))
                .child(render_bar(theme, px(112.), 40., px(999.))),
        )
        .child(div().flex().items_end().gap_6().children((0..3).map(|_| {
            div()
                .flex()
                .flex_col()
                .items_center()
                .gap(px(6.))
                .child(render_bar(theme, px(22.), 22., px(4.)))
                .child(render_bar(theme, px(36.), 10., px(999.)))
        })))
}

fn render_rows(theme: &DerivedTheme, cx: &App) -> Div {
    let bar = |width: Length, height: f32| render_bar(theme, width, height, px(4.));
    div()
        .px(page_side_padding(cx))
        .pb_8()
        .child(
            div()
                .flex()
                .items_center()
                .gap_4()
                .px_3()
                .py_2()
                .mb_2()
                .child(bar(px(24.).into(), 12.))
                .child(bar(relative(0.3).into(), 12.))
                .child(div().flex_1())
                .child(bar(relative(0.15).into(), 12.))
                .child(bar(px(40.).into(), 12.)),
        )
        .children((0..TRACK_ROW_COUNT).map(|index| {
            div()
                .debug_selector(move || format!("skeleton-detail-row-{index}"))
                .flex()
                .items_center()
                .gap_4()
                .px_3()
                .py(px(10.))
                .child(bar(px(20.).into(), 16.))
                .child(bar(px(40.).into(), 40.))
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .gap(px(6.))
                        .child(bar(relative(0.45).into(), 14.))
                        .child(bar(relative(0.25).into(), 12.)),
                )
                .child(bar(relative(0.18).into(), 12.))
                .child(bar(px(40.).into(), 12.))
        }))
}

pub fn render_detail_skeleton(kind: DetailKind, theme: &DerivedTheme, cx: &App) -> Div {
    let filter = (kind == DetailKind::Playlist).then(|| {
        div()
            .debug_selector(|| "skeleton-detail-filter".into())
            .px(page_side_padding(cx))
            .pb_4()
            .child(render_bar(theme, relative(1.), 36., px(6.)))
    });
    render_page_root(theme).child(
        render_page_container()
            .child(render_header(kind, theme, cx))
            .child(render_controls(theme, cx))
            .children(filter)
            .child(render_rows(theme, cx)),
    )
}
