use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use tidal_client::tidal_api::TidalTrack;

use super::{format_release_date, Bio, CreditsView};
use crate::appearance::{render_tracked_line, DerivedTheme, TypeRole};
use crate::library::{format_artist_names, format_display_title};
use crate::navigation::{AppView, ViewSelected};
use crate::now_playing::requests::Credit;
use crate::pages::artist::bio::render_bio;
use crate::pages::loading::LoadState;
use crate::pages::page::render_skeleton_bar;

const SKELETON_CREDITS: usize = 4;

impl CreditsView {
    pub(super) fn render_details(
        &self,
        track: &TidalTrack,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> Div {
        let release_date = format_release_date(track);
        let album_title = track
            .album
            .as_ref()
            .map(|album| album.title.clone())
            .filter(|title| !title.is_empty());
        let label = track.copyright.clone().filter(|label| !label.is_empty());
        div()
            .debug_selector(|| "credits-list".to_string())
            .flex()
            .flex_col()
            .child(render_credit_row(
                "Title",
                &format_display_title(track),
                true,
                theme,
            ))
            .child(render_credit_row(
                "Artists",
                &format_artist_names(track),
                false,
                theme,
            ))
            .children(album_title.map(|title| render_credit_row("Album", &title, false, theme)))
            .children(release_date.map(|date| render_credit_row("Released", &date, false, theme)))
            .children(label.map(|label| render_credit_row("Label", &label, false, theme)))
            .children(self.render_roles(theme))
            .child(self.render_bio(theme, cx))
    }

    fn render_roles(&self, theme: &DerivedTheme) -> Vec<Div> {
        match &self.credits {
            LoadState::Loading => (0..SKELETON_CREDITS)
                .map(|_| render_skeleton_credit(theme))
                .collect(),
            LoadState::Ready(credits) => credits
                .iter()
                .map(|Credit { role, names }| render_credit_row(role, names, false, theme))
                .collect(),
            LoadState::Failed(_) => Vec::new(),
        }
    }

    fn render_bio(&self, theme: &DerivedTheme, cx: &mut Context<Self>) -> Div {
        match &self.bio {
            Bio::Missing => div(),
            Bio::Loading => div()
                .debug_selector(|| "credits-bio-skeleton".to_string())
                .flex()
                .flex_col()
                .gap(px(10.))
                .pt_6()
                .mt_2()
                .child(render_skeleton_bar(px(48.).into(), 20., theme.hl_med))
                .child(render_skeleton_bar(relative(1.), 16., theme.hl_med))
                .child(render_skeleton_bar(relative(1.), 16., theme.hl_med))
                .child(render_skeleton_bar(relative(0.8333), 16., theme.hl_med))
                .child(render_skeleton_bar(relative(0.75), 16., theme.hl_med)),
            Bio::Ready(paragraphs) => {
                let view = cx.entity();
                div()
                    .debug_selector(|| "credits-bio".to_string())
                    .flex()
                    .flex_col()
                    .pt_6()
                    .mt_2()
                    .child(
                        div()
                            .mb_3()
                            .text_size(px(16.))
                            .line_height(px(24.))
                            .font_weight(TypeRole::TitleMedium.emphasized_weight())
                            .text_color(theme.text_primary)
                            .child("Bio"),
                    )
                    .child(render_bio(
                        paragraphs,
                        "credits-bio-link",
                        theme,
                        move |artist_id, name, _, cx| {
                            view.update(cx, |_, cx| {
                                cx.emit(ViewSelected(AppView::Artist { artist_id, name }))
                            });
                        },
                    ))
            }
        }
    }
}

fn render_credit_row(label: &str, value: &str, is_first: bool, theme: &DerivedTheme) -> Div {
    let selector = format!("credit-row-{label}");
    div()
        .debug_selector(|| selector)
        .flex()
        .flex_col()
        .gap_1()
        .py_4()
        .when(!is_first, |this| {
            this.border_t_1().border_color(theme.border_subtle)
        })
        .child(
            div()
                .h(px(16.5))
                .line_height(px(16.5))
                .font_weight(TypeRole::LabelSmall.emphasized_weight())
                .text_color(theme.text_faint)
                .flex()
                .child(render_tracked_line(&label.to_uppercase(), 11., 0.1)),
        )
        .child(
            div()
                .text_size(px(15.))
                .line_height(px(24.375))
                .font_weight(TypeRole::LabelMedium.weight())
                .text_color(theme.text_primary)
                .child(value.to_string()),
        )
}

fn render_skeleton_credit(theme: &DerivedTheme) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(6.))
        .py_4()
        .border_t_1()
        .border_color(theme.border_subtle)
        .child(render_skeleton_bar(px(80.).into(), 12., theme.hl_med))
        .child(render_skeleton_bar(px(192.).into(), 18., theme.hl_med))
}
