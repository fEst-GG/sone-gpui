use std::rc::Rc;

use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use tidal_client::tidal_api::TidalTrack;

use super::row_parts::{
    open_context_menu, render_circle_button, render_cover, render_more_button, render_playing_bars,
};
use crate::appearance::{DerivedTheme, TypeRole};
use crate::collection::{HeartButton, HeartTarget};
use crate::library::{
    collect_track_artist_refs, format_display_title, render_ai_badge, render_explicit_badge,
};
use crate::menu::TrackTarget;
use crate::navigation::{AppView, ViewSelected};
use crate::offline::{render_row_badge, Downloads};
use crate::pages::links::render_artist_links;
use crate::playback::is_unavailable_now;
use crate::toast::{ToastKind, Toaster};

pub const UNPLAYABLE_OPACITY: f32 = 0.4;
const UNAVAILABLE_OPACITY: f32 = 0.5;

pub type RowAction<V> = Rc<dyn Fn(&mut V, &mut Window, &mut Context<V>)>;

pub struct RowState {
    pub is_active: bool,
    pub is_playing: bool,
    pub is_dimmed: bool,
}

pub struct DrawerRow<'a, V> {
    pub id: &'static str,
    pub index: usize,
    pub track: &'a TidalTrack,
    pub state: RowState,
    pub on_click: RowAction<V>,
    pub on_remove: Option<RowAction<V>>,
}

pub fn render_row_text<V: EventEmitter<ViewSelected> + 'static>(
    id: &'static str,
    index: usize,
    track: &TidalTrack,
    is_active: bool,
    theme: &DerivedTheme,
    cx: &mut Context<V>,
) -> Div {
    let hover_text = theme.text_primary;
    let artists = collect_track_artist_refs(track);
    let album = track.album.as_ref().filter(|album| !album.title.is_empty());
    let album_view = album.map(|album| AppView::Album {
        album_id: album.id,
        title: album.title.clone(),
    });
    div()
        .flex_1()
        .min_w_0()
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(6.))
                .min_w_0()
                .child(
                    div()
                        .min_w_0()
                        .text_size(px(13.))
                        .line_height(px(19.5))
                        .font_weight(TypeRole::LabelMedium.weight())
                        .text_color(if is_active {
                            theme.accent
                        } else {
                            theme.text_primary
                        })
                        .truncate()
                        .child(format_display_title(track)),
                )
                .when(track.explicit == Some(true), |this| {
                    this.child(render_explicit_badge(theme))
                })
                .when(track.ai == Some(true), |this| {
                    this.child(render_ai_badge(theme))
                }),
        )
        .child(
            div()
                .flex()
                .min_w_0()
                .text_size(px(11.))
                .line_height(px(16.5))
                .font_weight(TypeRole::BodySmall.weight())
                .text_color(theme.text_muted)
                .child(render_artist_links(
                    ElementId::NamedInteger(format!("{id}-artist").into(), index as u64),
                    &artists,
                    "Unknown Artist",
                    theme,
                    cx,
                ))
                .when_some(album.zip(album_view), |this, (album, view)| {
                    this.child(div().flex_shrink_0().mx_1().child("\u{b7}"))
                        .child(
                            div()
                                .id(ElementId::NamedInteger(
                                    format!("{id}-album").into(),
                                    index as u64,
                                ))
                                .debug_selector(|| format!("{id}-album-{index}"))
                                .min_w_0()
                                .truncate()
                                .cursor_pointer()
                                .hover(move |style| style.text_color(hover_text).underline())
                                .on_click(cx.listener(move |_, _, _, cx| {
                                    cx.stop_propagation();
                                    cx.emit(ViewSelected(view.clone()));
                                }))
                                .child(album.title.clone()),
                        )
                }),
        )
}

pub fn render_drawer_row<V: EventEmitter<ViewSelected> + 'static>(
    row: DrawerRow<V>,
    theme: &DerivedTheme,
    cx: &mut Context<V>,
) -> Stateful<Div> {
    let DrawerRow {
        id,
        index,
        track,
        state,
        on_click,
        on_remove,
    } = row;
    let is_unavailable = is_unavailable_now(track) && !state.is_active;
    let is_playable = Downloads::global(cx).read(cx).is_playable(track.id, cx);
    let hover_background = theme.hl_faint;
    let context_track = track.clone();
    let heart = HeartButton::for_drawer(
        ElementId::NamedInteger("drawer-heart".into(), index as u64),
        HeartTarget::for_track(track),
    );
    let cover_overlay = (state.is_active && state.is_playing && !is_unavailable)
        .then(|| render_playing_bars(theme));
    div()
        .id(ElementId::NamedInteger(id.into(), index as u64))
        .debug_selector(|| format!("{id}-{index}"))
        .flex()
        .items_center()
        .gap_3()
        .px_3()
        .py_2()
        .rounded_md()
        .when(state.is_active && !is_unavailable, |this| {
            this.bg(theme.hl_med)
        })
        .map(|this| match (is_unavailable, is_playable) {
            (true, _) => this
                .cursor_default()
                .opacity(UNAVAILABLE_OPACITY)
                .on_click(|_, _, cx| {
                    Toaster::show("Track unavailable", ToastKind::Info, cx);
                }),
            (false, false) => this.cursor_default().opacity(UNPLAYABLE_OPACITY),
            (false, true) => this
                .cursor_pointer()
                .when(!state.is_active, |this| {
                    this.hover(move |style| style.bg(hover_background))
                })
                .when(state.is_dimmed, |this| this.opacity(UNAVAILABLE_OPACITY))
                .on_click(cx.listener(move |this, _, window, cx| on_click(this, window, cx))),
        })
        .on_mouse_down(
            MouseButton::Right,
            move |event: &MouseDownEvent, window, cx| {
                cx.stop_propagation();
                open_context_menu(&context_track, event.position, window, cx);
            },
        )
        .child(render_cover(track, cover_overlay, theme))
        .child(render_row_text(
            id,
            index,
            track,
            state.is_active,
            theme,
            cx,
        ))
        .children(render_row_badge(track.id, theme, cx))
        .child(
            div()
                .flex()
                .items_center()
                .gap_0p5()
                .flex_shrink_0()
                .child(render_more_button(
                    index,
                    TrackTarget {
                        track: track.clone(),
                        playlist: None,
                    },
                    theme,
                ))
                .child(heart)
                .when_some(on_remove, |this, on_remove| {
                    this.child(
                        render_circle_button(
                            ElementId::NamedInteger("drawer-remove".into(), index as u64),
                            format!("{id}-remove-{index}"),
                            "icons/x.svg",
                            14.,
                            theme,
                        )
                        .tooltip(|window, cx| Tooltip::new("Remove").build(window, cx))
                        .on_click(cx.listener(
                            move |this, _, window, cx| {
                                cx.stop_propagation();
                                on_remove(this, window, cx);
                            },
                        )),
                    )
                }),
        )
}
