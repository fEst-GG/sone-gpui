mod cover;
mod style;

use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

pub use self::cover::{render_cover, CoverPlay, PlayHandler};
pub use self::style::RowStyle;
use crate::appearance::{new_tooltip, DerivedTheme, TypeRole};
use crate::playback::BLOCKED_OPACITY;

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

    pub fn with_collapsed(mut self, is_collapsed: bool) -> Self {
        self.content.is_collapsed = is_collapsed;
        self
    }
}

impl RowContent {
    fn style_frame(&mut self, base: Stateful<Div>, theme: &DerivedTheme) -> Stateful<Div> {
        let hover_bg = self.style.hover_background(theme);
        let base = base.group(self.group.clone());
        let base = match self.style {
            RowStyle::Tile => base
                .flex()
                .items_center()
                .min_w_0()
                .h(px(56.))
                .rounded(px(4.))
                .overflow_hidden()
                .bg(theme.bg_inset.alpha(0.4))
                .shadow_sm(),
            RowStyle::List => base.flex().items_center().gap_3().p_2().rounded_md(),
            RowStyle::Sidebar => base
                .w_full()
                .flex()
                .items_center()
                .gap(px(10.))
                .px(px(6.))
                .py_2()
                .rounded_md(),
            RowStyle::Compact => base
                .w_full()
                .h(px(32.))
                .flex()
                .items_center()
                .gap(px(10.))
                .px(px(6.))
                .rounded_md(),
        };
        let base = match (self.is_inert, self.is_active, self.style) {
            (true, _, _) => base.cursor_default(),
            (false, true, _) => base.cursor_pointer().bg(theme.hl_med),
            (false, false, RowStyle::Tile) => base
                .cursor_pointer()
                .hover(move |style| style.bg(hover_bg).shadow_md()),
            (false, false, _) => base.cursor_pointer().hover(move |style| style.bg(hover_bg)),
        };
        let base = match self.selector.take() {
            Some(selector) => base.debug_selector(move || selector),
            None => base,
        };
        base.when(self.is_blocked, |this| this.opacity(BLOCKED_OPACITY))
            .when(self.is_collapsed, |this| this.justify_center())
            .when_some(self.tooltip_text.take(), |this, text| {
                this.tooltip(move |window, cx| new_tooltip(text.clone()).build(window, cx))
            })
    }

    fn render_cover(&mut self, theme: &DerivedTheme) -> AnyElement {
        let metrics = self.style.metrics();
        let size = px(metrics.cover_size);
        let frame = div().size(size).flex_shrink_0();
        let frame = match self.style {
            RowStyle::Tile => frame,
            RowStyle::List => frame
                .rounded(px(4.))
                .overflow_hidden()
                .bg(theme.bg_surface_hover),
            RowStyle::Sidebar | RowStyle::Compact => frame.rounded(px(4.)).overflow_hidden(),
        }
        .children(self.cover.take());
        let on_play = self.on_play.take().filter(|_| !self.is_collapsed);
        let play = on_play.map(|on_play| CoverPlay {
            id: format!("{}-cover", self.group).into(),
            group: self.group.clone(),
            icon_size: metrics.icon_size,
            on_play,
        });
        render_cover(frame, self.cover_selector.clone(), play)
    }

    fn render_labels(&mut self, theme: &DerivedTheme) -> Div {
        let metrics = self.style.metrics();
        let weight = match self.style {
            RowStyle::Tile => TypeRole::TitleSmall.emphasized_weight(),
            _ => TypeRole::TitleSmall.weight(),
        };
        let title = div()
            .min_w_0()
            .text_size(px(metrics.title_size))
            .when_some(metrics.title_line_height, |this, height| {
                this.line_height(px(height))
            })
            .font_weight(weight)
            .text_color(theme.text_primary)
            .truncate()
            .child(self.title.clone());
        let title_line = div()
            .flex()
            .items_center()
            .gap(px(6.))
            .min_w_0()
            .child(title)
            .children(std::mem::take(&mut self.badges));
        let labels = div().flex_1().min_w_0();
        let Some(subtitle) = self.subtitle.take() else {
            return match self.style {
                RowStyle::Tile => labels.flex().items_center().px_3().child(title_line),
                _ => labels.child(title_line),
            };
        };
        let line = div()
            .text_size(px(metrics.subtitle_size))
            .line_height(px(metrics.subtitle_line_height))
            .font_weight(TypeRole::BodySmall.weight())
            .text_color(self.style.subtitle_color(theme));
        let line = match self.marker.take() {
            Some(marker) => line
                .flex()
                .items_center()
                .gap(px(4.))
                .child(marker)
                .child(div().min_w_0().truncate().child(subtitle)),
            None => line.truncate().child(subtitle),
        };
        let line = match self.style {
            RowStyle::Sidebar => line.mt(px(2.)),
            _ => line,
        };
        labels.child(title_line).child(line)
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
