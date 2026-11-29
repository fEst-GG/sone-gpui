use std::rc::Rc;

use gpui_kit::*;
use serde_json::Value;

use super::button::{render_button, render_load_failure, ButtonStyle};
use super::card_row::{CardRow, EDGE_PADDING_PX};
use super::focus::FocusRing;
use super::TvRequest;
use crate::appearance::{DerivedTheme, TypeRole};
use crate::navigation::AppView;
use crate::pages::api;
use crate::pages::explore::{is_nav_link_section, parse_nav_links, NavLink};
use crate::pages::json::JsonExt;
use crate::pages::loading::{request, LoadState, PageError};
use crate::playback::Player;

enum PageRow {
    Cards(CardRow),
    Links {
        title: SharedString,
        links: Vec<NavLink>,
        scroll: ScrollHandle,
    },
}

pub struct TvPage {
    api_path: String,
    title: SharedString,
    player: Entity<Player>,
    ring: FocusRing,
    scroll: ScrollHandle,
    state: LoadState<Vec<PageRow>>,
    _task: Option<Task<()>>,
}

impl EventEmitter<TvRequest> for TvPage {}

impl TvPage {
    pub fn new(
        api_path: String,
        title: SharedString,
        player: Entity<Player>,
        ring: FocusRing,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut page = Self {
            api_path,
            title,
            player,
            ring,
            scroll: ScrollHandle::new(),
            state: LoadState::Loading,
            _task: None,
        };
        page.load(cx);
        page
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        self.state = LoadState::Loading;
        let api_path = self.api_path.clone();
        self._task = Some(request(
            cx,
            move |client| api::fetch_page(client, api_path),
            |this, result, cx| this.apply(result, cx),
        ));
        cx.notify();
    }

    fn apply(&mut self, result: Result<Value, PageError>, cx: &mut Context<Self>) {
        self.state = LoadState::from_result(result.map(|page| build_rows(&page, cx)));
        if let LoadState::Failed(error) = &self.state {
            log::warn!("[tv] {} failed to load: {}", self.api_path, error.message);
        }
        cx.notify();
    }

    fn render_links(
        &self,
        row_index: usize,
        title: &SharedString,
        links: &[NavLink],
        scroll: &ScrollHandle,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> Div {
        let buttons = links.iter().enumerate().map(|(index, link)| {
            let entity = cx.entity().downgrade();
            let view = AppView::ExplorePage {
                api_path: link.api_path.clone(),
                title: link.title.clone(),
            };
            let id = format!("tv-page-{row_index}-{index}");
            render_button(
                &self.ring,
                id,
                None,
                Some(link.title.clone().into()),
                ButtonStyle::Plain,
                theme,
            )
            .group(format!("tv-page-{row_index}"))
            .scroller(scroll)
            .scroller(&self.scroll)
            .with_default(row_index == 0 && index == 0)
            .on_press(move |_, cx| {
                let view = view.clone();
                entity
                    .update(cx, |_, cx| cx.emit(TvRequest::Open(view)))
                    .ok();
            })
        });
        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(render_row_title(title))
            .child(
                div()
                    .id(SharedString::from(format!("tv-page-{row_index}-row")))
                    .overflow_x_scroll()
                    .track_scroll(scroll)
                    .px(px(EDGE_PADDING_PX))
                    .py_2()
                    .flex()
                    .gap_4()
                    .children(buttons),
            )
    }

    fn render_rows(&self, rows: &[PageRow], theme: &DerivedTheme, cx: &mut Context<Self>) -> Div {
        let entity = cx.entity().downgrade();
        let rows = rows.iter().enumerate().map(|(row_index, row)| match row {
            PageRow::Links {
                title,
                links,
                scroll,
            } => self.render_links(row_index, title, links, scroll, theme, cx),
            PageRow::Cards(cards) => {
                let entity = entity.clone();
                let on_press = Rc::new(move |index, cx: &mut App| {
                    entity
                        .update(cx, |page, cx| {
                            let LoadState::Ready(rows) = &page.state else {
                                return;
                            };
                            if let Some(PageRow::Cards(cards)) = rows.get(row_index) {
                                cards.activate(index, &page.player, cx);
                            }
                        })
                        .ok();
                });
                let prefix = format!("tv-page-{row_index}");
                cards.render(
                    &self.ring,
                    &prefix,
                    &self.scroll,
                    row_index == 0,
                    on_press,
                    theme,
                )
            }
        });
        div().flex().flex_col().gap(px(40.)).children(rows)
    }
}

fn build_rows(page: &Value, cx: &App) -> Vec<PageRow> {
    page.list("sections")
        .iter()
        .filter_map(|section| {
            let title = section.text("title").unwrap_or_default();
            if is_nav_link_section(section) {
                let links = parse_nav_links(section.list("items"));
                return (!links.is_empty()).then(|| PageRow::Links {
                    title: title.to_string().into(),
                    links,
                    scroll: ScrollHandle::new(),
                });
            }
            let items = section.list("items").to_vec();
            CardRow::new(title, section.text("sectionType"), items, true, cx).map(PageRow::Cards)
        })
        .collect()
}

pub fn render_page_title(title: SharedString) -> Div {
    div()
        .debug_selector(|| "tv-page-title".into())
        .px(px(EDGE_PADDING_PX))
        .text_size(px(44.))
        .font_weight(TypeRole::DisplaySmall.emphasized_weight())
        .child(title)
}

pub fn render_empty_line(theme: &DerivedTheme) -> Div {
    div()
        .debug_selector(|| "tv-empty".into())
        .px(px(EDGE_PADDING_PX))
        .text_size(px(22.))
        .text_color(theme.text_muted)
        .child("Nothing to show here yet")
}

fn render_row_title(title: &SharedString) -> Div {
    div()
        .px(px(EDGE_PADDING_PX))
        .text_size(px(26.))
        .font_weight(TypeRole::TitleLarge.emphasized_weight())
        .child(title.clone())
}

impl Render for TvPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        let entity = cx.entity().downgrade();
        let body = match &self.state {
            LoadState::Loading => div(),
            LoadState::Failed(error) => {
                render_load_failure(&self.ring, &error.message, &theme, move |cx| {
                    entity.update(cx, |page, cx| page.load(cx)).ok();
                })
            }
            LoadState::Ready(rows) => self.render_rows(rows, &theme, cx),
        };
        div()
            .id("tv-page")
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .py(px(EDGE_PADDING_PX))
            .flex()
            .flex_col()
            .gap(px(32.))
            .child(render_page_title(self.title.clone()))
            .child(body)
    }
}
