use std::rc::Rc;

use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use crate::appearance::{DerivedTheme, TypeRole};
use crate::artwork::{ImageKind, TidalImage};
use crate::library::track_list::{render_ai_badge, render_explicit_badge};

mod content;

use self::content::LOVED_GRADIENT;
pub use self::content::{CardContent, CardShape};

type Handler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct MediaCard {
    id: ElementId,
    content: CardContent,
    width: Option<f32>,
    selector: Option<String>,
    on_click: Option<Handler>,
    on_play: Option<Handler>,
}

impl MediaCard {
    pub fn new(id: impl Into<ElementId>, content: CardContent) -> Self {
        Self {
            id: id.into(),
            content,
            width: None,
            selector: None,
            on_click: None,
            on_play: None,
        }
    }

    pub fn selector(mut self, selector: String) -> Self {
        self.selector = Some(selector);
        self
    }

    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    pub fn on_click(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_click = Some(Rc::new(handler));
        self
    }

    pub fn on_play(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_play = Some(Rc::new(handler));
        self
    }
}

fn round_button(id: &'static str, icon: &'static str, color: Rgba) -> Stateful<Div> {
    div()
        .id(id)
        .size(px(32.))
        .rounded_full()
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .bg(rgba(0x00000080))
        .hover(|style| style.bg(rgba(0x000000b3)))
        .child(svg().path(icon).size(px(16.)).text_color(color))
}

impl RenderOnce for MediaCard {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        let content = self.content;
        let group = SharedString::from(format!("card-{:?}", self.id));
        let shape = content.shape;
        let is_artist = content.is_artist;
        let on_click = self.on_click;
        let selector = self.selector;
        let on_play = self.on_play;
        let zoom_margin = match shape {
            CardShape::Square => (0.025, 0.025),
            CardShape::Video => (0.025, 0.0140625),
            CardShape::Promo => (0.025, 0.018182),
        };
        let image_group = group.clone();
        let image: AnyElement = if content.is_loved_tracks {
            div()
                .size_full()
                .flex()
                .items_center()
                .justify_center()
                .bg(linear_gradient(
                    135.,
                    linear_color_stop(rgb(LOVED_GRADIENT[0]), 0.),
                    linear_color_stop(rgb(LOVED_GRADIENT[1]), 0.5),
                ))
                .child(
                    svg()
                        .path("icons/heart-filled.svg")
                        .size(px(40.))
                        .text_color(rgb(0xffffff)),
                )
                .into_any_element()
        } else {
            div()
                .w_full()
                .h_full()
                .group_hover(image_group, move |style| {
                    style
                        .w(relative(1. + 2. * zoom_margin.0))
                        .h(relative(1. + 2. * zoom_margin.1))
                        .ml(relative(-zoom_margin.0))
                        .mt(relative(-zoom_margin.1))
                })
                .child({
                    let image = TidalImage::new(
                        content.image.clone(),
                        if is_artist {
                            ImageKind::Artist
                        } else if content.is_folder {
                            ImageKind::Folder
                        } else {
                            ImageKind::Album
                        },
                    );
                    if is_artist {
                        image.circle()
                    } else {
                        image.rounded(px(6.))
                    }
                })
                .into_any_element()
        };
        let overlay_group = group.clone();
        let play_group = group.clone();
        let actions_group = group.clone();
        let has_actions = content.has_play_button && !is_artist;
        let is_favorite = content.is_favorite;
        let play_handler = on_play.clone().or_else(|| on_click.clone());
        div()
            .id(self.id)
            .debug_selector(move || selector.clone().unwrap_or_default())
            .group(group.clone())
            .when_some(self.width, |this, width| this.w(px(width)).flex_shrink_0())
            .when(self.width.is_none(), |this| this.w_full().min_w_0())
            .p_3()
            .rounded_lg()
            .bg(theme.bg_elevated)
            .hover(move |style| style.bg(theme.bg_surface_hover))
            .when(!content.is_restricted, |this| this.cursor_pointer())
            .when(content.is_restricted, |this| this.opacity(0.5))
            .when_some(on_click, |this, handler| {
                this.on_click(move |event, window, cx| handler(event, window, cx))
            })
            .child(
                div()
                    .relative()
                    .w_full()
                    .mb_3()
                    .overflow_hidden()
                    .border_1()
                    .border_color(theme.card_edge)
                    .bg(theme.bg_surface_hover)
                    .when(is_artist, |this| this.rounded_full())
                    .when(!is_artist, |this| this.rounded_md())
                    .map(|this| {
                        this.child(
                            div()
                                .w_full()
                                .aspect_ratio(shape.aspect_ratio())
                                .child(image),
                        )
                    })
                    .when(content.has_play_button, |this| {
                        this.child(
                            div()
                                .absolute()
                                .inset_0()
                                .invisible()
                                .group_hover(overlay_group, |style| style.visible())
                                .bg(rgba(0x00000033))
                                .when(is_artist, |this| this.rounded_full())
                                .when(!is_artist, |this| this.rounded_md()),
                        )
                        .child(
                            if is_artist {
                                div()
                                    .id("card-play")
                                    .absolute()
                                    .top_1_2()
                                    .left_1_2()
                                    .ml(px(-24.))
                                    .mt(px(-24.))
                                    .size(px(48.))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .invisible()
                                    .group_hover(play_group, |style| style.visible())
                                    .child(
                                        svg()
                                            .path("icons/play-filled.svg")
                                            .size(px(28.))
                                            .text_color(rgb(0xffffff)),
                                    )
                            } else {
                                div()
                                    .id("card-play")
                                    .absolute()
                                    .bottom_2()
                                    .left_2()
                                    .size(px(40.))
                                    .rounded_full()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .bg(theme.accent)
                                    .shadow_xl()
                                    .invisible()
                                    .group_hover(play_group, |style| style.visible())
                                    .hover(move |style| style.bg(theme.accent_hover))
                                    .child(
                                        svg()
                                            .path("icons/play-filled.svg")
                                            .size(px(20.))
                                            .text_color(theme.on_accent),
                                    )
                            }
                            .when_some(
                                play_handler,
                                |this, handler| {
                                    this.on_click(move |event, window, cx| {
                                        cx.stop_propagation();
                                        handler(event, window, cx);
                                    })
                                },
                            ),
                        )
                    })
                    .when(has_actions, |this| {
                        this.child(
                            div()
                                .absolute()
                                .bottom_2()
                                .right_2()
                                .flex()
                                .items_center()
                                .gap_1()
                                .invisible()
                                .group_hover(actions_group, |style| style.visible())
                                .child(round_button(
                                    "card-more",
                                    "icons/ellipsis.svg",
                                    rgb(0xffffff),
                                ))
                                .child(match is_favorite {
                                    Some(true) => round_button(
                                        "card-favorite",
                                        "icons/heart-filled.svg",
                                        theme.accent,
                                    ),
                                    _ => round_button(
                                        "card-favorite",
                                        "icons/heart.svg",
                                        rgb(0xffffff),
                                    ),
                                }),
                        )
                    }),
            )
            .when_some(content.eyebrow.clone(), |this, eyebrow| {
                this.child(
                    div()
                        .mb(px(2.))
                        .text_size(px(11.))
                        .font_weight(TypeRole::LabelSmall.emphasized_weight())
                        .text_color(theme.accent)
                        .truncate()
                        .child(eyebrow.to_uppercase()),
                )
            })
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .min_w_0()
                    .mb_1()
                    .when(is_artist, |this| this.justify_center())
                    .child(
                        div()
                            .min_w_0()
                            .text_size(px(14.))
                            .line_height(px(20.))
                            .font_weight(TypeRole::TitleSmall.emphasized_weight())
                            .text_color(theme.text_primary)
                            .truncate()
                            .child(content.title),
                    )
                    .when(content.is_explicit, |this| {
                        this.child(render_explicit_badge(&theme))
                    })
                    .when(content.is_ai, |this| this.child(render_ai_badge(&theme))),
            )
            .when(!content.subtitle.is_empty(), |this| {
                this.child(
                    div()
                        .text_size(px(12.))
                        .line_height(px(16.))
                        .font_weight(TypeRole::BodySmall.weight())
                        .text_color(theme.text_muted)
                        .line_clamp(2)
                        .when(is_artist, |this| this.text_center())
                        .child(content.subtitle),
                )
            })
    }
}
