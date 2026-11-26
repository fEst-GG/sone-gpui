use std::rc::Rc;

use crate::appearance::new_tooltip;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use crate::appearance::{DerivedTheme, TypeRole};
use crate::collection::HeartTarget;
use crate::menu::{open_on_click, MenuTarget};
use crate::playback::Player;

pub fn render_source_buttons<V: 'static>(
    prefix: &'static str,
    (kind, source_id): (&str, &str),
    player: &Entity<Player>,
    theme: &DerivedTheme,
    cx: &mut Context<V>,
    on_play: impl Fn(&mut V, &mut Context<V>) + 'static,
    on_shuffle: impl Fn(&mut V, &mut Context<V>) + 'static,
) -> Div {
    let player_state = player.read(cx);
    let is_this_source = player_state
        .source()
        .is_some_and(|source| source.is_from(kind, source_id));
    let (icon, label) = match (is_this_source, player_state.is_playing()) {
        (true, true) => ("icons/pause-filled.svg", "Pause"),
        (true, false) => ("icons/play-filled.svg", "Resume"),
        (false, _) => ("icons/play-filled.svg", "Play"),
    };
    let player = player.clone();
    let button_hover = theme.bg_button.alpha(0.6);
    let accent_hover = theme.accent_hover;
    div()
        .flex()
        .items_center()
        .gap_3()
        .child(
            div()
                .id(SharedString::from(format!("{prefix}-play")))
                .debug_selector(move || format!("{prefix}-play"))
                .flex()
                .items_center()
                .gap_2()
                .px_6()
                .py(px(10.))
                .rounded_full()
                .bg(theme.accent)
                .shadow_lg()
                .cursor_pointer()
                .text_size(px(14.))
                .font_weight(TypeRole::LabelLarge.emphasized_weight())
                .text_color(theme.on_accent)
                .hover(move |style| style.bg(accent_hover))
                .child(svg().path(icon).size(px(18.)).text_color(theme.on_accent))
                .child(label)
                .on_click(cx.listener(move |this, _, _, cx| {
                    if is_this_source {
                        player.update(cx, |player, cx| player.toggle_play(cx));
                    } else {
                        on_play(this, cx);
                    }
                })),
        )
        .child(
            div()
                .id(SharedString::from(format!("{prefix}-shuffle")))
                .debug_selector(move || format!("{prefix}-shuffle"))
                .flex()
                .items_center()
                .gap_2()
                .px_6()
                .py(px(10.))
                .rounded_full()
                .bg(theme.bg_button.alpha(0.4))
                .hover(move |style| style.bg(button_hover))
                .cursor_pointer()
                .text_size(px(14.))
                .font_weight(TypeRole::LabelLarge.emphasized_weight())
                .text_color(theme.text_primary)
                .child(
                    svg()
                        .path("icons/shuffle.svg")
                        .size(px(18.))
                        .text_color(theme.text_primary),
                )
                .child("Shuffle")
                .on_click(cx.listener(move |this, _, _, cx| on_shuffle(this, cx))),
        )
}

type ClickHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

pub struct ActionButton {
    icon: &'static str,
    label: &'static str,
    tooltip: Option<SharedString>,
    selector: Option<String>,
    is_active: bool,
    on_click: Option<ClickHandler>,
}

impl ActionButton {
    pub fn new(icon: &'static str, label: &'static str) -> Self {
        Self {
            icon,
            label,
            tooltip: None,
            selector: None,
            is_active: false,
            on_click: None,
        }
    }

    pub fn with_active(mut self, is_active: bool) -> Self {
        self.is_active = is_active;
        self
    }

    pub fn tooltip(mut self, tooltip: impl Into<SharedString>) -> Self {
        self.tooltip = Some(tooltip.into());
        self
    }

    pub fn selector(mut self, selector: impl Into<String>) -> Self {
        self.selector = Some(selector.into());
        self
    }

    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }

    pub fn more(target: MenuTarget) -> Self {
        Self::new("icons/ellipsis.svg", "More")
            .tooltip("More options")
            .on_click(open_on_click(target))
    }

    pub fn add_to_library(target: HeartTarget, cx: &App) -> Self {
        let is_added = target.is_favorite(cx);
        let (icon, label) = if is_added {
            ("icons/heart-filled.svg", "Added")
        } else {
            ("icons/heart.svg", "Add")
        };
        Self::new(icon, label)
            .with_active(is_added)
            .on_click(move |_, _, cx| target.toggle(cx))
    }

    pub fn share(url: String) -> Self {
        Self::new("icons/share.svg", "Share")
            .on_click(move |_, _, cx| copy_share_link(url.clone(), cx))
    }

    pub fn build(self, theme: &DerivedTheme) -> Stateful<Div> {
        let hover_text = theme.text_primary;
        let color = if self.is_active {
            theme.accent
        } else {
            theme.text_muted
        };
        let label = self.label;
        let group = SharedString::from(format!("action-{label}"));
        let selector = self.selector.unwrap_or_else(|| label.to_string());
        div()
            .id(label)
            .debug_selector(|| selector)
            .group(group.clone())
            .flex()
            .flex_col()
            .items_center()
            .gap(px(6.))
            .cursor_pointer()
            .text_color(color)
            .when(!self.is_active, |this| {
                this.hover(move |style| style.text_color(hover_text))
            })
            .child(
                svg()
                    .path(self.icon)
                    .size(px(22.))
                    .text_color(color)
                    .when(!self.is_active, |this| {
                        this.group_hover(group, move |style| style.text_color(hover_text))
                    }),
            )
            .child(
                div()
                    .text_size(px(11.))
                    .line_height(px(16.5))
                    .font_weight(TypeRole::LabelSmall.weight())
                    .child(label),
            )
            .when_some(self.tooltip, |this, tooltip| {
                this.tooltip(move |window, cx| new_tooltip(tooltip.clone()).build(window, cx))
            })
            .when_some(self.on_click, |this, handler| {
                this.on_click(move |event, window, cx| handler(event, window, cx))
            })
    }
}

pub fn render_action_buttons(actions: Vec<ActionButton>, theme: &DerivedTheme) -> Div {
    div()
        .flex()
        .items_end()
        .gap_6()
        .children(actions.into_iter().map(|action| action.build(theme)))
}

pub fn copy_share_link(url: String, cx: &mut App) {
    cx.write_to_clipboard(ClipboardItem::new_string(url));
}
