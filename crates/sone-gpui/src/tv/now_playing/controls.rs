use gpui_kit::*;

use crate::appearance::DerivedTheme;
use crate::playback::{Player, Repeat};
use crate::tv::button::{render_button, ButtonStyle};
use crate::tv::focus::{Direction, FocusRing, FocusTarget};
use crate::tv::keys::MediaCommand;
use crate::tv::media::run_media;

const BAR_HEIGHT_PX: f32 = 8.;

pub fn render_bar(
    ring: &FocusRing,
    id: &'static str,
    fraction: f32,
    theme: &DerivedTheme,
) -> FocusTarget {
    let fill = div()
        .h_full()
        .w(relative(fraction.clamp(0., 1.)))
        .rounded_full()
        .bg(theme.accent);
    let track = div()
        .h(px(BAR_HEIGHT_PX))
        .w_full()
        .rounded_full()
        .bg(theme.slider_track)
        .child(fill);
    FocusTarget::new(ring, id, div().w_full().py_2().child(track)).rounded(px(6.))
}

pub fn add_arrow_steps(
    bar: FocusTarget,
    player: &Entity<Player>,
    command: fn(f32) -> MediaCommand,
    step_size: f32,
) -> FocusTarget {
    let player = player.clone();
    bar.on_arrow(move |direction, window, cx| {
        let step = match direction {
            Direction::Left => -step_size,
            Direction::Right => step_size,
            Direction::Up | Direction::Down => return false,
        };
        run_media(command(step), &player, window, cx);
        true
    })
}

fn select_style(is_on: bool) -> ButtonStyle {
    match is_on {
        true => ButtonStyle::Active,
        false => ButtonStyle::Plain,
    }
}

pub fn render_transport(
    ring: &FocusRing,
    player: &Entity<Player>,
    page_scroll: &ScrollHandle,
    theme: &DerivedTheme,
    cx: &App,
) -> Div {
    let state = player.read(cx);
    let play_icon = match state.is_playing() {
        true => "icons/pause.svg",
        false => "icons/play.svg",
    };
    let repeat = state.repeat();
    let repeat_icon = match repeat {
        Repeat::One => "icons/repeat-1.svg",
        Repeat::All | Repeat::Off => "icons/repeat.svg",
    };
    let buttons = [
        (
            "tv-shuffle",
            "icons/shuffle.svg",
            select_style(state.is_shuffled()),
            Player::toggle_shuffle as fn(&mut Player, &mut Context<Player>),
        ),
        (
            "tv-previous",
            "icons/skip-back.svg",
            ButtonStyle::Plain,
            Player::play_previous,
        ),
        (
            "tv-play",
            play_icon,
            ButtonStyle::Primary,
            Player::toggle_play,
        ),
        (
            "tv-next",
            "icons/skip-forward.svg",
            ButtonStyle::Plain,
            Player::play_next,
        ),
        (
            "tv-repeat",
            repeat_icon,
            select_style(repeat != Repeat::Off),
            Player::cycle_repeat,
        ),
    ];
    div()
        .flex()
        .items_center()
        .gap_4()
        .children(buttons.map(|(id, icon, style, action)| {
            let player = player.clone();
            render_button(ring, id, Some(icon), None, style, theme)
                .group("tv-transport")
                .scroller(page_scroll)
                .with_default(id == "tv-play")
                .on_press(move |_, cx| player.update(cx, action))
        }))
}

pub fn render_toggle(
    ring: &FocusRing,
    id: &'static str,
    icon: &'static str,
    is_on: bool,
    theme: &DerivedTheme,
) -> FocusTarget {
    render_button(ring, id, Some(icon), None, select_style(is_on), theme).group("tv-actions")
}
