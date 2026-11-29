use gpui_kit::component::input::InputState;
use gpui_kit::*;

use super::{AppearanceTab, Target};
use crate::appearance::{derive_theme, DerivedTheme};
use crate::settings_sheet::controls::TextField;
use crate::signal_path::MONO;

impl AppearanceTab {
    pub(super) fn render_color_row(
        &mut self,
        target: Target,
        input: &Entity<InputState>,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> Div {
        let (label, id, swatch_id, color, bounds) = match target {
            Target::Accent => (
                "Accent",
                "theme-accent-input",
                "theme-accent-swatch",
                &self.accent,
                self.accent_swatch.clone(),
            ),
            Target::Background => (
                "Background",
                "theme-background-input",
                "theme-background-swatch",
                &self.background,
                self.background_swatch.clone(),
            ),
        };
        let fill = derive_theme(color, color).bg_base;
        let popover = self
            .picker
            .as_ref()
            .filter(|open| open.target == target)
            .map(|open| {
                deferred(
                    div()
                        .absolute()
                        .top(px(34. + 8.))
                        .left_0()
                        .child(open.view.clone())
                        .on_mouse_down_out(cx.listener(
                            move |this, event: &MouseDownEvent, _, cx| {
                                this.close_picker_outside(target, &event.position, cx)
                            },
                        )),
                )
                .with_priority(1)
            });
        div()
            .flex()
            .items_center()
            .gap(px(11.))
            .child(
                div()
                    .w(px(92.))
                    .flex_shrink_0()
                    .text_size(px(12.5))
                    .text_color(theme.text_secondary)
                    .child(label),
            )
            .child(
                div()
                    .relative()
                    .child(
                        div()
                            .id(swatch_id)
                            .debug_selector(move || swatch_id.to_string())
                            .size(px(34.))
                            .flex_shrink_0()
                            .rounded(px(9.))
                            .border_1()
                            .border_color(theme.border_subtle)
                            .bg(fill)
                            .cursor_pointer()
                            .child(bounds.probe())
                            .on_click(cx.listener(move |this, _, window, cx| {
                                this.toggle_picker(target, window, cx)
                            })),
                    )
                    .children(popover),
            )
            .child(
                div()
                    .w(px(112.))
                    .font_family(MONO)
                    .child(TextField::new(id, input).text_size(12.5)),
            )
    }
}
