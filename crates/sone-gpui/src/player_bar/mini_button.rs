use crate::icon_button::IconButton;

fn tooltip_for(is_open: bool) -> &'static str {
    match is_open {
        true => "Close miniplayer",
        false => "Open miniplayer",
    }
}

pub(super) fn render_mini_player_button(is_open: bool) -> IconButton {
    let state = if is_open { "active" } else { "idle" };
    IconButton::new("mini-player", "icons/picture-in-picture-2.svg")
        .selector(format!("mini-player-{state}"))
        .with_active(is_open)
        .tooltip(tooltip_for(is_open))
}

#[cfg(test)]
mod tests {
    use super::tooltip_for;

    #[test]
    fn the_tooltip_names_the_action_of_the_next_click() {
        assert_eq!(tooltip_for(false), "Open miniplayer");
        assert_eq!(tooltip_for(true), "Close miniplayer");
    }
}
