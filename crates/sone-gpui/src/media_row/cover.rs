use std::rc::Rc;

use gpui_kit::*;

pub type PlayHandler = Rc<dyn Fn(&mut Window, &mut App)>;

pub struct CoverPlay {
    pub id: ElementId,
    pub group: SharedString,
    pub icon_size: f32,
    pub scrim: Rgba,
    pub on_play: PlayHandler,
}

pub fn render_cover(cover: Div, selector: Option<String>, play: Option<CoverPlay>) -> AnyElement {
    let Some(play) = play else {
        return match selector {
            Some(selector) => cover.debug_selector(move || selector).into_any_element(),
            None => cover.into_any_element(),
        };
    };
    let CoverPlay {
        id,
        group,
        icon_size,
        scrim,
        on_play,
    } = play;
    let overlay_selector = selector.as_ref().map(|selector| format!("{selector}-play"));
    let overlay = div()
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .bg(scrim)
        .invisible()
        .group_hover(group, |style| style.visible())
        .child(
            svg()
                .path("icons/play-filled.svg")
                .size(px(icon_size))
                .text_color(rgb(0xffffff)),
        );
    let overlay = match overlay_selector {
        Some(selector) => overlay.debug_selector(move || selector).into_any_element(),
        None => overlay.into_any_element(),
    };
    let cover = cover.id(id).relative().on_click(move |_, window, cx| {
        cx.stop_propagation();
        on_play(window, cx);
    });
    match selector {
        Some(selector) => cover.debug_selector(move || selector),
        None => cover,
    }
    .child(overlay)
    .into_any_element()
}
