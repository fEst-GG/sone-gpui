use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use tidal_client::tidal_api::TidalTrack;

use super::SuggestedView;
use crate::appearance::DerivedTheme;
use crate::collection::{HeartButton, HeartTarget};
use crate::library::format_display_title;
use crate::menu::TrackTarget;
use crate::now_playing::row::{render_row_text, UNPLAYABLE_OPACITY};
use crate::now_playing::row_parts::{
    open_context_menu, render_circle_button, render_cover, render_more_button,
};
use crate::offline::{render_row_badge, Downloads};
use crate::playback::{ContentPrefs, PlaybackSource};
use crate::toast::{ToastKind, Toaster};

const TITLE_LIMIT: usize = 30;
const TITLE_CUT: usize = 28;

fn format_queued_notice(track: &TidalTrack) -> String {
    let title = format_display_title(track);
    let label = if title.chars().count() > TITLE_LIMIT {
        let head: String = title.chars().take(TITLE_CUT).collect();
        format!("{head}\u{2026}")
    } else {
        title
    };
    format!("Added \"{label}\" to queue")
}

impl SuggestedView {
    pub(super) fn add_to_queue(&mut self, track: &TidalTrack, cx: &mut Context<Self>) {
        let source = track.album.as_ref().map(|album| PlaybackSource {
            kind: "album".into(),
            id: album.id.to_string(),
            name: album.title.clone(),
        });
        let tracks = vec![track.clone()];
        self.player.update(cx, |player, cx| match source {
            Some(source) => player.add_to_queue_from(tracks, source, cx),
            None => player.add_to_queue(tracks, cx),
        });
        Toaster::show(format_queued_notice(track), ToastKind::Success, cx);
    }

    pub(super) fn render_rows(
        &self,
        tracks: &[TidalTrack],
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> Div {
        let current_id = self.player.read(cx).current_track().map(|track| track.id);
        div()
            .debug_selector(|| "suggested-list".to_string())
            .flex()
            .flex_col()
            .gap_0p5()
            .children(tracks.iter().enumerate().map(|(index, track)| {
                self.render_row(index, track, current_id == Some(track.id), theme, cx)
            }))
    }

    fn render_row(
        &self,
        index: usize,
        track: &TidalTrack,
        is_active: bool,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let is_playable = !ContentPrefs::current(cx).blocks(track)
            && Downloads::global(cx).read(cx).is_playable(track.id, cx);
        let hover_background = theme.hl_faint;
        let image_group = SharedString::from(format!("suggested-image-{index}"));
        let queued = track.clone();
        let played = track.clone();
        let menu_track = track.clone();
        let overlay = div()
            .absolute()
            .inset_0()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgba(0x00000066))
            .invisible()
            .group_hover(image_group.clone(), |style| style.visible())
            .child(
                div().ml(px(2.)).child(
                    svg()
                        .path("icons/play-filled.svg")
                        .size(px(14.))
                        .text_color(rgb(0xffffff)),
                ),
            )
            .into_any_element();
        let cover = div()
            .id(("suggested-cover", index))
            .debug_selector(|| format!("suggested-cover-{index}"))
            .group(image_group)
            .when(is_playable, |this| {
                this.cursor_pointer()
                    .on_click(cx.listener(move |this, _, _, cx| {
                        cx.stop_propagation();
                        this.player
                            .update(cx, |player, cx| player.play_track(played.clone(), cx));
                    }))
            })
            .child(render_cover(track, is_playable.then_some(overlay), theme));
        div()
            .id(("suggested-row", index))
            .debug_selector(|| format!("suggested-row-{index}"))
            .flex()
            .items_center()
            .gap_3()
            .px_3()
            .py_2()
            .rounded_md()
            .map(|this| match is_playable {
                true => this
                    .cursor_pointer()
                    .when(is_active, |this| this.bg(theme.hl_med))
                    .when(!is_active, |this| {
                        this.hover(move |style| style.bg(hover_background))
                    })
                    .on_click(cx.listener(move |this, _, _, cx| this.add_to_queue(&queued, cx))),
                false => this.cursor_default().opacity(UNPLAYABLE_OPACITY),
            })
            .on_mouse_down(
                MouseButton::Right,
                move |event: &MouseDownEvent, window, cx| {
                    cx.stop_propagation();
                    open_context_menu(&menu_track, event.position, window, cx);
                },
            )
            .child(cover)
            .child(render_row_text(
                "suggested-row",
                index,
                track,
                is_active,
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
                    .child(HeartButton::for_drawer(
                        ElementId::NamedInteger("suggested-heart".into(), index as u64),
                        HeartTarget::for_track(track),
                    ))
                    .child(self.render_add_button(index, track, is_playable, theme, cx)),
            )
    }

    fn render_add_button(
        &self,
        index: usize,
        track: &TidalTrack,
        is_playable: bool,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let queued = track.clone();
        render_circle_button(
            ElementId::NamedInteger("suggested-add".into(), index as u64),
            format!("suggested-add-{index}"),
            "icons/list-plus.svg",
            15.,
            theme,
        )
        .tooltip(|window, cx| Tooltip::new("Add to queue").build(window, cx))
        .when(is_playable, |this| {
            this.on_click(cx.listener(move |this, _, _, cx| {
                cx.stop_propagation();
                this.add_to_queue(&queued, cx);
            }))
        })
    }
}
