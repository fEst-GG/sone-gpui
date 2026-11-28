use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::{render_video_badge, RowPlayback, RowProps, UNPLAYABLE_OPACITY};
use crate::appearance::TypeRole;
use crate::artwork::{to_tidal_image_url, ImageKind, TidalImage};
use crate::collection::{HeartButton, HeartTarget};
use crate::icon_button::IconTone;
use crate::library::track_list::{
    format_display_title, render_add_to_current, render_ai_badge, render_explicit_badge,
};
use crate::media_row::{MediaRow, RowStyle};
use crate::menu::{new_more_button, MenuAnchor, MenuHost, MenuTarget};
use crate::motion::render_bounce_bars;
use crate::navigation::ViewSelected;
use crate::offline::render_row_badge;
use crate::pages::links::render_artist_links;
use crate::video::VideoPlayer;

pub(super) fn render_mobile_row<V: EventEmitter<ViewSelected> + 'static>(
    props: RowProps,
    cx: &mut Context<V>,
    on_play: impl Fn(&mut V, usize, &mut Window, &mut Context<V>) + 'static,
) -> Stateful<Div> {
    let RowProps {
        index,
        playback,
        theme,
        target,
        is_blocked,
        is_playable,
        is_video,
        artists,
        cover_id,
        on_add,
        ..
    } = props;
    let track = &target.track;
    let RowPlayback {
        player,
        is_active,
        is_playing_here,
    } = playback;
    let menu_target = target.clone();
    let video = is_video.then(|| track.clone());
    let cover = div()
        .relative()
        .size_full()
        .child(
            TidalImage::new(
                cover_id
                    .as_deref()
                    .and_then(|id| to_tidal_image_url(id, 160)),
                ImageKind::Album,
            )
            .rounded(px(4.)),
        )
        .when(is_video, |this| {
            this.child(
                div()
                    .absolute()
                    .bottom(px(2.))
                    .right(px(2.))
                    .size(px(16.))
                    .rounded(px(4.))
                    .flex()
                    .items_center()
                    .justify_center()
                    .bg(rgba(0x000000b3))
                    .child(
                        svg()
                            .path("icons/video.svg")
                            .size(px(10.))
                            .text_color(rgb(0xffffff)),
                    ),
            )
        });
    let row = MediaRow::new(
        ("track-row", index),
        RowStyle::Mobile,
        cover.into_any_element(),
        format_display_title(track),
    )
    .selector(format!("track-row-{index}"))
    .cover_selector(format!("track-cover-{index}"))
    .subtitle(
        render_artist_links(
            ElementId::NamedInteger("track-sub".into(), index as u64),
            &artists,
            "Unknown Artist",
            &theme,
            cx,
        )
        .text_size(px(13.))
        .font_weight(TypeRole::BodyMedium.weight())
        .text_color(theme.text_muted),
    );
    let row = match is_video {
        true => row.badge(render_video_badge(&theme)),
        false => row,
    };
    let row = match track.explicit == Some(true) {
        true => row.badge(render_explicit_badge(&theme)),
        false => row,
    };
    let row = match track.ai == Some(true) {
        true => row.badge(render_ai_badge(&theme)),
        false => row,
    };
    let row = match is_playing_here {
        true => row.badge(render_bounce_bars(3., 16., 3., &theme)),
        false => row,
    };
    let row = row.children(render_row_badge(track.id, &theme, cx));
    let row = row
        .with_active(is_active)
        .with_blocked(is_blocked)
        .with_inert(!is_playable);
    let row = match is_playable {
        true => row.on_click(cx.listener(move |this, event: &ClickEvent, window, cx| {
            if let Some(video) = &video {
                VideoPlayer::open_global(video.clone(), cx);
            } else if !is_active {
                on_play(this, index, window, cx);
            } else if event.click_count() == 1 {
                player.update(cx, |player, cx| player.toggle_play(cx));
            }
        })),
        false => row,
    };
    let row = match is_blocked {
        true => row,
        false => row.on_mouse_down(
            MouseButton::Right,
            move |event: &MouseDownEvent, window, cx| {
                cx.stop_propagation();
                let target = MenuTarget::Track(Box::new(menu_target.clone()));
                MenuHost::open(target, MenuAnchor::Cursor(event.position), window, cx);
            },
        ),
    };
    let more = new_more_button(
        ("track-more", index),
        MenuTarget::Track(Box::new(target.clone())),
    )
    .tone(IconTone::Muted)
    .icon_size(18.)
    .size(30.)
    .selector(format!("track-more-{index}"));
    let heart = HeartButton::for_row(("track-heart", index), HeartTarget::for_track(track));
    let add = on_add.map(|on_add| render_add_to_current(index, on_add, &theme));
    let row = row
        .children(add)
        .child(heart)
        .when(!is_blocked, |this| this.child(more));
    div()
        .id(("track-row-frame", index))
        .w_full()
        .when(!is_playable && !is_blocked, |this| {
            this.opacity(UNPLAYABLE_OPACITY)
        })
        .child(row)
}
