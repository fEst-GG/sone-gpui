mod search_bar;
mod search_history;

pub use search_history::resolve_history_path;
pub(crate) mod suggestions;
mod user_menu;

use gpui_kit::*;

use crate::appearance::{DerivedTheme, TypeRole};

pub use search_bar::SearchBar;
pub use user_menu::{DisplayName, EntryOpened, LogOutRequested, MenuEntry, UserMenu};

type OnClick = Box<dyn Fn(&ClickEvent, &mut Window, &mut App) + 'static>;

fn render_history_button(
    id: &'static str,
    icon: &'static str,
    on_click: OnClick,
    theme: &DerivedTheme,
) -> impl IntoElement {
    let hover_bg = theme.bg_inset_hover;
    let hover_text = theme.text_primary;
    let group = SharedString::from(id);
    div()
        .id(id)
        .group(group.clone())
        .debug_selector(|| id.to_string())
        .size(px(32.))
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .bg(theme.bg_inset)
        .cursor_pointer()
        .hover(move |style| style.bg(hover_bg))
        .child(
            svg()
                .path(icon)
                .size(px(20.))
                .text_color(theme.text_muted)
                .group_hover(group, move |style| style.text_color(hover_text)),
        )
        .on_click(move |event, window, cx| on_click(event, window, cx))
}

pub fn render_header(
    title: SharedString,
    search_bar: impl IntoElement,
    user_menu: impl IntoElement,
    on_back: OnClick,
    on_forward: OnClick,
    theme: &DerivedTheme,
) -> Div {
    div()
        .h(px(64.))
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_between()
        .px_6()
        .bg(theme.bg_base)
        .child(
            div()
                .flex()
                .flex_1()
                .min_w_0()
                .items_center()
                .gap_4()
                .child(
                    div()
                        .flex()
                        .flex_shrink_0()
                        .items_center()
                        .gap_2()
                        .child(render_history_button(
                            "header-back",
                            "icons/chevron-left.svg",
                            on_back,
                            theme,
                        ))
                        .child(render_history_button(
                            "header-forward",
                            "icons/chevron-right.svg",
                            on_forward,
                            theme,
                        )),
                )
                .child(
                    div()
                        .ml_2()
                        .min_w_0()
                        .text_size(px(18.))
                        .line_height(px(28.))
                        .font_weight(TypeRole::TitleLarge.emphasized_weight())
                        .text_color(theme.text_primary)
                        .truncate()
                        .child(title),
                ),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap_4()
                .child(search_bar)
                .child(user_menu),
        )
}
