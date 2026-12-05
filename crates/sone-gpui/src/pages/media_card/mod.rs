use std::rc::Rc;

use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

use crate::appearance::{render_loved_icon, DerivedTheme, TypeRole};
use crate::artwork::{ImageKind, TidalImage};
use crate::collection::{HeartButton, HeartTarget};
use crate::icon_button::{IconButton, IconTone};
use crate::library::track_list::{render_ai_badge, render_explicit_badge};
use crate::menu::{new_more_button, open_on_right_click, MediaTarget, MenuTarget};
use crate::playback::{ContentPrefs, BLOCKED_OPACITY};
use crate::playlist_drop::{accept_drops, make_draggable, PlaylistDrag};

mod content;

pub use self::content::{CardContent, CardShape};

type OnClick = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct MediaCard {
    id: ElementId,
    content: CardContent,
    width: Option<f32>,
    selector: Option<String>,
    menu: Option<MenuTarget>,
    has_more_button: bool,
    accepts_drops: bool,
    on_click: Option<OnClick>,
    on_play: Option<OnClick>,
    removal: Option<(SharedString, OnClick)>,
    has_track_heart: bool,
}

impl MediaCard {
    pub fn new(id: impl Into<ElementId>, content: CardContent) -> Self {
        Self {
            id: id.into(),
            content,
            width: None,
            selector: None,
            menu: None,
            has_more_button: false,
            accepts_drops: false,
            on_click: None,
            on_play: None,
            removal: None,
            has_track_heart: false,
        }
    }

    pub fn menu(mut self, target: MenuTarget) -> Self {
        self.menu = Some(target);
        self
    }

    pub fn more_button(mut self) -> Self {
        self.has_more_button = true;
        self
    }

    pub fn with_drops(mut self) -> Self {
        self.accepts_drops = true;
        self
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

    pub fn track_heart(mut self) -> Self {
        self.has_track_heart = true;
        self
    }

    pub fn on_remove(
        mut self,
        label: impl Into<SharedString>,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.removal = Some((label.into(), Rc::new(handler)));
        self
    }
}

fn render_more_button(target: MenuTarget) -> IconButton {
    new_more_button("card-more", target)
        .tone(IconTone::Image)
        .size(32.)
}

const ZOOM_INSET: f32 = 0.025;

impl RenderOnce for MediaCard {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        let content = self.content;
        let is_hovered = window.use_keyed_state((self.id.clone(), "hover"), cx, |_, _| false);
        let zoom_inset = if *is_hovered.read(cx) { ZOOM_INSET } else { 0. };
        let group = SharedString::from(format!("card-{:?}", self.id));
        let card_id = self.id.clone();
        let shape = content.shape;
        let is_artist = content.is_artist;
        let is_restricted = content.is_ai && !ContentPrefs::current(cx).allow_ai;
        let on_click = self.on_click;
        let selector = self.selector;
        let image_selector = selector
            .as_ref()
            .map(|selector| format!("{selector}-image"))
            .unwrap_or_default();
        let on_play = self.on_play;
        let menu = self.menu;
        let has_actions_area = content.has_play_button && !is_artist;
        let heart = match &menu {
            Some(MenuTarget::Media(target)) if has_actions_area => target.heart_target(),
            Some(MenuTarget::Track(target)) if has_actions_area && self.has_track_heart => {
                Some(HeartTarget::for_track(&target.track))
            }
            _ => None,
        };
        let removal = self.removal;
        let remove_selector = selector
            .as_ref()
            .map(|selector| format!("{selector}-remove"));
        let image: AnyElement = if content.is_loved_tracks {
            render_loved_icon(40., Corners::all(px(6.))).into_any_element()
        } else {
            div()
                .debug_selector(move || image_selector)
                .absolute()
                .top(relative(-zoom_inset))
                .bottom(relative(-zoom_inset))
                .left(relative(-zoom_inset))
                .right(relative(-zoom_inset))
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
                    )
                    .zoom(1. + 2. * zoom_inset, 1. + 2. * ZOOM_INSET);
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
        let more_target = menu
            .clone()
            .filter(|_| has_actions_area && self.has_more_button);
        let has_actions = more_target.is_some() || heart.is_some();
        let play_handler = on_play.clone().or_else(|| on_click.clone());
        div()
            .id(self.id)
            .debug_selector(move || selector.clone().unwrap_or_default())
            .group(group.clone())
            .on_hover(move |is_pointer_over, _, cx| {
                is_hovered.update(cx, |is_hovered, cx| {
                    *is_hovered = *is_pointer_over;
                    cx.notify();
                })
            })
            .when_some(self.width, |this, width| this.w(px(width)).flex_shrink_0())
            .when(self.width.is_none(), |this| this.w_full().min_w_0())
            .p_3()
            .rounded_lg()
            .bg(theme.bg_elevated)
            .hover(move |style| style.bg(theme.bg_surface_hover))
            .cursor_pointer()
            .when(is_restricted, |this| this.opacity(BLOCKED_OPACITY))
            .when_some(on_click, |this, handler| {
                this.on_click(move |event, window, cx| handler(event, window, cx))
            })
            .when_some(menu.clone(), |this, target| {
                this.on_mouse_down(MouseButton::Right, open_on_right_click(target))
            })
            .map(|this| match &menu {
                Some(MenuTarget::Media(MediaTarget::Album { album_id, title })) => {
                    make_draggable(this, PlaylistDrag::for_album(*album_id, title))
                }
                Some(MenuTarget::Media(MediaTarget::Playlist {
                    playlist,
                    is_user_playlist: true,
                })) if self.accepts_drops => accept_drops(this, playlist, &theme),
                _ => this,
            })
            .child(
                div()
                    .relative()
                    .w_full()
                    .mb_3()
                    .child(
                        div()
                            .relative()
                            .w_full()
                            .overflow_hidden()
                            .bg(theme.bg_surface_hover)
                            .when(is_artist, |this| this.rounded_full())
                            .when(!is_artist, |this| this.rounded_md())
                            .map(|this| {
                                this.child(
                                    div()
                                        .relative()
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
                                            .debug_selector(|| "card-play".to_string())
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
                                            .debug_selector(|| "card-play".to_string())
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
                                                if !is_restricted {
                                                    handler(event, window, cx);
                                                }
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
                                        .when_some(more_target, |this, target| {
                                            this.child(render_more_button(target))
                                        })
                                        .when_some(heart, |this, heart| {
                                            this.child(HeartButton::for_card(
                                                (card_id.clone(), "heart"),
                                                heart,
                                            ))
                                        }),
                                )
                            }),
                    )
                    .child(
                        div()
                            .absolute()
                            .top(px(-1.))
                            .left(px(-1.))
                            .right(px(-1.))
                            .bottom(px(-1.))
                            .border_1()
                            .border_color(theme.card_edge)
                            .when(is_artist, |this| this.rounded_full())
                            .when(!is_artist, |this| this.rounded_md()),
                    )
                    .when_some(removal, |this, (label, handler)| {
                        this.child(
                            div().absolute().top(px(4.)).right(px(4.)).child(
                                IconButton::new((card_id.clone(), "remove"), "icons/x.svg")
                                    .tone(IconTone::Image)
                                    .size(28.)
                                    .tooltip(label)
                                    .selector(remove_selector.unwrap_or_default())
                                    .reveal_on_hover(group.clone())
                                    .on_click(move |event, window, cx| {
                                        cx.stop_propagation();
                                        handler(event, window, cx);
                                    }),
                            ),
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
                            .line_height(px(21.))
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
                        .line_height(px(18.))
                        .font_weight(TypeRole::BodySmall.weight())
                        .text_color(theme.text_muted)
                        .text_ellipsis()
                        .line_clamp(2)
                        .when(is_artist, |this| this.text_center())
                        .child(content.subtitle),
                )
            })
    }
}
