use gpui_kit::*;

use crate::appearance::{DerivedTheme, TypeRole, SCROLLBAR_WIDTH};
use crate::library::track_list::COLUMN_HEADER_HEIGHT;
use crate::library::track_rows::{render_track_header, TrackColumns};
use crate::pages::measure::MeasuredSize;
use crate::pages::page::{page_side_padding, render_list_gradient, render_page_container};
use crate::redraw::notify_after_draw;
use crate::window_layout::{AdaptiveLayout, LayoutClass};

pub const STICKY_ROW_HEIGHT: f32 = 64.;
const COVER_SIZE: f32 = 40.;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum ControlSet {
    Play,
    Essential,
    All,
}

impl ControlSet {
    pub fn resolve(cx: &App) -> Self {
        let class = AdaptiveLayout::try_global(cx).map(|layout| layout.read(cx).class());
        match class {
            Some(LayoutClass::Mobile | LayoutClass::Tiny) => Self::Play,
            Some(LayoutClass::Narrow | LayoutClass::Rail) => Self::Essential,
            Some(LayoutClass::Wide) | None => Self::All,
        }
    }
}

pub fn page_sticky_height(cx: &App) -> f32 {
    match AdaptiveLayout::uses_mobile_shell(cx) {
        true => STICKY_ROW_HEIGHT,
        false => STICKY_ROW_HEIGHT + COLUMN_HEADER_HEIGHT,
    }
}

pub fn is_scrolled_under(scroll_handle: &ScrollHandle, content_top: f32) -> bool {
    -f32::from(scroll_handle.offset().y) >= content_top - STICKY_ROW_HEIGHT
}

pub fn is_column_header_pinned(
    scroll_handle: &ScrollHandle,
    header_height: f32,
    tracks_size: &MeasuredSize,
    cx: &App,
) -> bool {
    let Some(tracks_size) = tracks_size.get() else {
        return false;
    };
    let tracks_end = header_height + f32::from(tracks_size.height);
    !AdaptiveLayout::uses_mobile_shell(cx)
        && !is_scrolled_under(scroll_handle, tracks_end - COLUMN_HEADER_HEIGHT)
}

// The list clamps its offset while it lays out, after the page decided from the old offset, so a
// list that shrinks under a collapsed header needs one more render to expand it.
pub fn render_collapse_probe(
    scroll_handle: &ScrollHandle,
    pinned_top: f32,
    is_shown_collapsed: bool,
    rendered_offset: Pixels,
) -> impl IntoElement {
    let scroll_handle = scroll_handle.clone();
    canvas(
        move |_, window, cx| {
            let is_stale = is_scrolled_under(&scroll_handle, pinned_top) != is_shown_collapsed
                || scroll_handle.offset().y != rendered_offset;
            if is_stale {
                notify_after_draw(window, cx);
            }
        },
        |_, _, _, _| {},
    )
    .absolute()
    .size_full()
}

enum Summary {
    Titled {
        cover: Option<AnyElement>,
        title: SharedString,
        controls: AnyElement,
    },
    Plain(AnyElement),
}

#[derive(IntoElement)]
pub struct StickyHeader {
    theme: DerivedTheme,
    summary: Summary,
    rows: Vec<AnyElement>,
    scroll_offset: Pixels,
    content_height: Pixels,
    is_in_scrolled_page: bool,
    side_padding: Option<Pixels>,
}

impl StickyHeader {
    pub fn new(
        cover: impl Into<Option<AnyElement>>,
        title: impl Into<SharedString>,
        controls: AnyElement,
        theme: &DerivedTheme,
    ) -> Self {
        Self::from_summary(
            Summary::Titled {
                cover: cover.into(),
                title: title.into(),
                controls,
            },
            theme,
        )
    }

    pub fn plain(content: AnyElement, theme: &DerivedTheme) -> Self {
        Self::from_summary(Summary::Plain(content), theme)
    }

    fn from_summary(summary: Summary, theme: &DerivedTheme) -> Self {
        Self {
            theme: *theme,
            summary,
            rows: Vec::new(),
            scroll_offset: px(0.),
            content_height: px(0.),
            is_in_scrolled_page: false,
            side_padding: None,
        }
    }

    pub fn backdrop(mut self, scroll_offset: Pixels, content_height: Pixels) -> Self {
        self.scroll_offset = scroll_offset;
        self.content_height = content_height;
        self
    }

    pub fn with_scrolled_page(mut self, scroll_handle: &ScrollHandle) -> Self {
        self.scroll_offset = scroll_handle.offset().y;
        self.content_height = scroll_handle.bounds().size.height + scroll_handle.max_offset().y;
        self.is_in_scrolled_page = true;
        self
    }

    pub fn with_side_padding(mut self, padding: Pixels) -> Self {
        self.side_padding = Some(padding);
        self
    }

    pub fn column_header(self, columns: TrackColumns, theme: &DerivedTheme, cx: &App) -> Self {
        let padding = self.side_padding.unwrap_or_else(|| page_side_padding(cx));
        self.row(
            COLUMN_HEADER_HEIGHT,
            render_page_container()
                .px(padding)
                .child(render_track_header(columns, theme, cx)),
        )
    }

    pub fn row(mut self, height: f32, row: impl IntoElement) -> Self {
        self.rows
            .push(div().h(px(height)).child(row).into_any_element());
        self
    }
}

impl RenderOnce for StickyHeader {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = self.theme;
        let summary = render_page_container()
            .h(px(STICKY_ROW_HEIGHT))
            .px(self.side_padding.unwrap_or_else(|| page_side_padding(cx)))
            .flex()
            .items_center()
            .gap_4();
        let summary = match self.summary {
            Summary::Titled {
                cover,
                title,
                controls,
            } => summary
                .children(cover.map(|cover| {
                    div()
                        .size(px(COVER_SIZE))
                        .flex_shrink_0()
                        .rounded_md()
                        .overflow_hidden()
                        .child(cover)
                }))
                .child(
                    div()
                        .debug_selector(|| "sticky-title".into())
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_size(px(16.))
                        .font_weight(TypeRole::TitleMedium.emphasized_weight())
                        .text_color(theme.text_primary)
                        .child(title),
                )
                .child(div().flex_shrink_0().child(controls)),
            Summary::Plain(content) => summary.child(content),
        };
        let bar = div()
            .id("sticky-header")
            .debug_selector(|| "sticky-header".into())
            .absolute()
            .left_0()
            .overflow_hidden()
            .block_mouse_except_scroll()
            .shadow_md();
        let bar = match self.is_in_scrolled_page {
            true => bar.top(-self.scroll_offset).right_0(),
            false => bar.top_0().right(px(SCROLLBAR_WIDTH)),
        };
        bar.child(render_list_gradient(
            &theme,
            self.scroll_offset,
            self.content_height,
        ))
        .child(summary)
        .children(self.rows)
    }
}
