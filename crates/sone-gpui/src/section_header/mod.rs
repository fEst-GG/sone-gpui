mod arrows;
mod view_all;

use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

pub use self::arrows::ScrollArrows;
pub use self::view_all::{ViewAll, ViewAllStyle};
use crate::appearance::{DerivedTheme, TypeRole};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum HeaderSize {
    Large,
    Small,
}

#[derive(IntoElement)]
pub struct SectionHeader {
    title: Title,
    title_line_height: Option<Pixels>,
    size: HeaderSize,
    arrows: Option<ScrollArrows>,
    view_all: Option<ViewAll>,
}

enum Title {
    Text(SharedString),
    Element(AnyElement),
}

impl SectionHeader {
    pub fn new(title: impl Into<SharedString>) -> Self {
        Self {
            title: Title::Text(title.into()),
            title_line_height: None,
            size: HeaderSize::Large,
            arrows: None,
            view_all: None,
        }
    }

    pub fn title_element(mut self, title: impl IntoElement) -> Self {
        self.title = Title::Element(title.into_any_element());
        self
    }

    pub fn title_line_height(mut self, line_height: Pixels) -> Self {
        self.title_line_height = Some(line_height);
        self
    }

    pub fn size(mut self, size: HeaderSize) -> Self {
        self.size = size;
        self
    }

    pub fn arrows(mut self, arrows: ScrollArrows) -> Self {
        self.arrows = Some(arrows);
        self
    }

    pub fn view_all(mut self, view_all: ViewAll) -> Self {
        self.view_all = Some(view_all);
        self
    }
}

pub fn render_section_title(
    text: impl Into<SharedString>,
    size: HeaderSize,
    theme: &DerivedTheme,
) -> Div {
    let (text_size, role) = match size {
        HeaderSize::Large => (22., TypeRole::TitleLarge),
        HeaderSize::Small => (16., TypeRole::TitleMedium),
    };
    div()
        .min_w_0()
        .text_size(px(text_size))
        .font_weight(role.emphasized_weight())
        .text_color(theme.text_primary)
        .truncate()
        .child(text.into())
}

impl RenderOnce for SectionHeader {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        let Self {
            title,
            title_line_height,
            size,
            arrows,
            view_all,
        } = self;
        let has_arrows = arrows.is_some();
        let is_view_all_leading = view_all.as_ref().is_some_and(ViewAll::is_before_arrows);
        let view_all = view_all.map(|view_all| view_all.render(has_arrows, &theme));
        let (leading, trailing) = if is_view_all_leading {
            (view_all, None)
        } else {
            (None, view_all)
        };
        let has_actions = has_arrows || leading.is_some() || trailing.is_some();
        div()
            .flex()
            .items_center()
            .justify_between()
            .gap_4()
            .map(|this| match size {
                HeaderSize::Large => this.mb_4(),
                HeaderSize::Small => this.mb_3(),
            })
            .child(match title {
                Title::Text(text) => render_section_title(text, size, &theme)
                    .when_some(title_line_height, |this, height| this.line_height(height))
                    .into_any_element(),
                Title::Element(element) => element,
            })
            .when(has_actions, |this| {
                this.child(
                    div()
                        .flex()
                        .items_center()
                        .flex_shrink_0()
                        .gap_2()
                        .children(leading)
                        .children(arrows.map(|arrows| arrows.render(&theme)))
                        .children(trailing),
                )
            })
    }
}
