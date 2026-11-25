use std::time::Duration;

use gpui_kit::*;
use tidal_client::tidal_api::TidalTrack;

use crate::appearance::DerivedTheme;
use crate::artwork::{to_tidal_image_url, ImageKind, TidalImage};
use crate::library::track_cover_id;
use crate::menu::{AnchorButton, MenuAnchor, MenuHost, MenuTarget, TrackTarget};

const COVER_SIZE: f32 = 40.;

pub fn render_cover(track: &TidalTrack, overlay: Option<AnyElement>, theme: &DerivedTheme) -> Div {
    let url = track_cover_id(track).and_then(|id| to_tidal_image_url(id, 80));
    div()
        .relative()
        .size(px(COVER_SIZE))
        .flex_shrink_0()
        .rounded(px(4.))
        .overflow_hidden()
        .bg(theme.bg_surface_hover)
        .child(TidalImage::new(url, ImageKind::Album).rounded(px(4.)))
        .children(overlay)
}

pub fn render_playing_bars(theme: &DerivedTheme) -> AnyElement {
    div()
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .bg(rgba(0x00000066))
        .child(
            div()
                .flex()
                .items_end()
                .gap(px(2.))
                .h(px(14.))
                .children((0..3u64).map(|bar| {
                    div()
                        .w(px(2.))
                        .h_full()
                        .rounded_full()
                        .bg(theme.accent)
                        .with_animation(
                            ElementId::NamedInteger("drawer-playing-bar".into(), bar),
                            Animation::new(Duration::from_millis(1000)).repeat(),
                            move |this, delta| {
                                let phase = (delta + bar as f32 * 0.2) % 1.;
                                let scale = 0.3 + 0.7 * (1. - (2. * phase - 1.).abs());
                                this.h(px(14. * scale))
                            },
                        )
                })),
        )
        .into_any_element()
}

pub fn render_circle_button(
    id: ElementId,
    selector: String,
    icon: &'static str,
    size: f32,
    theme: &DerivedTheme,
) -> Stateful<Div> {
    let (hover_background, hover_text) = (theme.border_subtle, theme.text_primary);
    let group = SharedString::from(format!("{id:?}"));
    div()
        .id(id)
        .debug_selector(|| selector)
        .group(group.clone())
        .size(px(28.))
        .flex_shrink_0()
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .hover(move |style| style.bg(hover_background))
        .child(
            svg()
                .path(icon)
                .size(px(size))
                .text_color(theme.text_disabled)
                .group_hover(group, move |style| style.text_color(hover_text)),
        )
}

pub fn render_more_button(
    index: usize,
    target: TrackTarget,
    theme: &DerivedTheme,
) -> Stateful<Div> {
    let button = AnchorButton {
        id: ElementId::NamedInteger("drawer-more".into(), index as u64),
        icon: "icons/ellipsis.svg",
        icon_size: 15.,
        padding: 6.5,
        tooltip: Some("More options"),
        color: theme.text_disabled,
    };
    let hover_background = theme.border_subtle;
    button
        .render(theme, move |bounds, window, cx| {
            let target = MenuTarget::Track(Box::new(target.clone()));
            MenuHost::open(target, MenuAnchor::Button(bounds), window, cx);
        })
        .flex_shrink_0()
        .hover(move |style| style.bg(hover_background))
}

pub fn open_context_menu(
    track: &TidalTrack,
    position: Point<Pixels>,
    window: &mut Window,
    cx: &mut App,
) {
    let target = MenuTarget::Track(Box::new(TrackTarget {
        track: track.clone(),
        playlist: None,
    }));
    MenuHost::open(target, MenuAnchor::Cursor(position), window, cx);
}
