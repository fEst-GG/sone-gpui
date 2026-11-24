use gpui_kit::component::input::{Input, Textarea};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use super::{PlaylistDialog, PlaylistDraft, MAX_DESCRIPTION_LENGTH};
use crate::appearance::{DerivedTheme, TypeRole};
use crate::menu::dialogs::frame::{
    render_backdrop, render_error, render_field, render_footer, render_save, render_title,
};

impl PlaylistDialog {
    fn render_access(&self, theme: &DerivedTheme, cx: &mut Context<Self>) -> Div {
        let is_public = self.is_public;
        div()
            .flex()
            .items_center()
            .justify_between()
            .py_1()
            .child(
                div()
                    .min_w_0()
                    .child(
                        div()
                            .text_size(px(13.))
                            .font_weight(TypeRole::TitleSmall.emphasized_weight())
                            .text_color(theme.text_primary)
                            .child("Make it public"),
                    )
                    .child(div().text_size(px(11.)).text_color(theme.text_muted).child(
                        "Your playlist will be visible on your Profile and accessible by anyone.",
                    )),
            )
            .child(
                div()
                    .id("dialog-public")
                    .debug_selector(|| format!("dialog-public-{is_public}"))
                    .w(px(32.))
                    .h(px(18.))
                    .flex_shrink_0()
                    .rounded_full()
                    .cursor_pointer()
                    .bg(if is_public {
                        theme.accent
                    } else {
                        theme.border_subtle
                    })
                    .child(
                        div()
                            .size(px(14.))
                            .mt(px(2.))
                            .ml(px(if is_public { 16. } else { 2. }))
                            .rounded_full()
                            .bg(theme.text_primary),
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        if !this.is_saving {
                            this.is_public = !this.is_public;
                            cx.notify();
                        }
                    })),
            )
    }
}

impl Render for PlaylistDialog {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        let title = match self.draft {
            PlaylistDraft::New { .. } => "Create playlist",
            PlaylistDraft::Existing(_) => "Edit playlist",
        };
        let is_title_focused = self.title.read(cx).focus_handle(cx).is_focused(window);
        let is_description_focused = self
            .description
            .read(cx)
            .focus_handle(cx)
            .is_focused(window);
        let is_enabled = !self.title_text(cx).is_empty() && !self.is_saving;
        let length = self.description_text.chars().count();
        let panel = div()
            .id("playlist-dialog")
            .debug_selector(|| "playlist-dialog".into())
            .child(render_title(title, &theme, cx))
            .child(
                div()
                    .px_6()
                    .pb_2()
                    .flex()
                    .flex_col()
                    .gap_4()
                    .child(
                        render_field(is_title_focused, &theme)
                            .px_4()
                            .py(px(10.))
                            .text_size(px(15.))
                            .child(
                                Input::new(&self.title)
                                    .appearance(false)
                                    .bordered(false)
                                    .focus_bordered(false)
                                    .disabled(self.is_saving),
                            ),
                    )
                    .child(
                        div()
                            .child(
                                render_field(is_description_focused, &theme)
                                    .px_4()
                                    .py_2()
                                    .text_size(px(14.))
                                    .child(
                                        Textarea::new(&self.description)
                                            .appearance(false)
                                            .bordered(false)
                                            .disabled(self.is_saving),
                                    ),
                            )
                            .child(
                                div()
                                    .mt_1()
                                    .flex()
                                    .justify_end()
                                    .text_size(px(12.))
                                    .text_color(theme.text_faint)
                                    .child(format!("{length}/{MAX_DESCRIPTION_LENGTH} characters")),
                            ),
                    )
                    .child(self.render_access(&theme, cx))
                    .children(render_error(self.error, &theme)),
            )
            .child(render_footer(
                render_save(is_enabled, self.is_saving, &theme).when(is_enabled, |this| {
                    this.on_click(cx.listener(|this, _, _, cx| this.save(cx)))
                }),
            ));
        render_backdrop(panel, &theme, cx)
    }
}
