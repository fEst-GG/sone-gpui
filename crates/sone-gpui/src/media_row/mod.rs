mod cover;
mod render;
mod style;

use gpui_kit::*;

pub use self::cover::{render_cover, CoverPlay, PlayHandler};
pub use self::style::RowStyle;
use crate::appearance::DerivedTheme;

#[derive(IntoElement)]
pub struct MediaRow {
    base: Stateful<Div>,
    content: RowContent,
    trailing_children: Vec<AnyElement>,
}

struct RowContent {
    group: SharedString,
    style: RowStyle,
    cover: Option<AnyElement>,
    title: SharedString,
    subtitle: Option<AnyElement>,
    marker: Option<AnyElement>,
    badges: Vec<AnyElement>,
    tooltip_text: Option<SharedString>,
    selector: Option<String>,
    cover_selector: Option<String>,
    on_play: Option<PlayHandler>,
    is_active: bool,
    is_blocked: bool,
    is_inert: bool,
    is_collapsed: bool,
    is_cover_round: bool,
}

impl MediaRow {
    pub fn new(
        id: impl Into<ElementId>,
        style: RowStyle,
        cover: AnyElement,
        title: impl Into<SharedString>,
    ) -> Self {
        let id = id.into();
        Self {
            base: div().id(id.clone()),
            trailing_children: Vec::new(),
            content: RowContent {
                group: format!("media-row-{id:?}").into(),
                style,
                cover: Some(cover),
                title: title.into(),
                subtitle: None,
                marker: None,
                badges: Vec::new(),
                tooltip_text: None,
                selector: None,
                cover_selector: None,
                on_play: None,
                is_active: false,
                is_blocked: false,
                is_inert: false,
                is_collapsed: false,
                is_cover_round: false,
            },
        }
    }

    pub fn subtitle(mut self, subtitle: impl IntoElement) -> Self {
        self.content.subtitle = Some(subtitle.into_any_element());
        self
    }

    pub fn marker(mut self, marker: impl IntoElement) -> Self {
        self.content.marker = Some(marker.into_any_element());
        self
    }

    pub fn badge(mut self, badge: impl IntoElement) -> Self {
        self.content.badges.push(badge.into_any_element());
        self
    }

    pub fn tooltip_text(mut self, text: impl Into<SharedString>) -> Self {
        self.content.tooltip_text = Some(text.into());
        self
    }

    pub fn selector(mut self, selector: String) -> Self {
        self.content.selector = Some(selector);
        self
    }

    pub fn cover_selector(mut self, selector: String) -> Self {
        self.content.cover_selector = Some(selector);
        self
    }

    pub fn on_play(mut self, handler: impl Fn(&mut Window, &mut App) + 'static) -> Self {
        self.content.on_play = Some(std::rc::Rc::new(handler));
        self
    }

    pub fn with_active(mut self, is_active: bool) -> Self {
        self.content.is_active = is_active;
        self
    }

    pub fn with_blocked(mut self, is_blocked: bool) -> Self {
        self.content.is_blocked = is_blocked;
        self
    }

    pub fn with_inert(mut self, is_inert: bool) -> Self {
        self.content.is_inert = is_inert;
        self
    }

    pub fn with_round_cover(mut self, is_cover_round: bool) -> Self {
        self.content.is_cover_round = is_cover_round;
        self
    }

    pub fn hover_group(mut self, group: impl Into<SharedString>) -> Self {
        self.content.group = group.into();
        self
    }

    pub fn with_collapsed(mut self, is_collapsed: bool) -> Self {
        self.content.is_collapsed = is_collapsed;
        self
    }
}

impl RenderOnce for MediaRow {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        let Self {
            base,
            mut content,
            trailing_children,
        } = self;
        let is_collapsed = content.is_collapsed;
        let cover = content.render_cover(&theme);
        let labels = (!is_collapsed).then(|| content.render_labels(&theme));
        content
            .style_frame(base, &theme)
            .child(cover)
            .children(labels)
            .children(trailing_children.into_iter().filter(|_| !is_collapsed))
    }
}

impl ParentElement for MediaRow {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.trailing_children.extend(elements);
    }
}

impl InteractiveElement for MediaRow {
    fn interactivity(&mut self) -> &mut Interactivity {
        self.base.interactivity()
    }
}

impl StatefulInteractiveElement for MediaRow {}
