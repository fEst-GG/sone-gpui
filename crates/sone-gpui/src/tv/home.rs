use std::rc::Rc;

use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use serde_json::Value;

use super::button::{render_button, render_load_failure, ButtonStyle};
use super::card_row::{BottomDetector, CardRow, EDGE_PADDING_PX};
use super::focus::FocusRing;
use super::quick_access::QuickAccess;
use super::TvRequest;
use crate::appearance::DerivedTheme;
use crate::pages::api;
use crate::pages::json::JsonExt;
use crate::pages::loading::{request, LoadState, PageError};
use crate::pages::{parse_tabs, HomeFeedCache, HomeTab};
use crate::playback::Player;

const SHORTCUT_SECTION: &str = "SHORTCUT_LIST";

pub struct TvHome {
    player: Entity<Player>,
    ring: FocusRing,
    scroll: ScrollHandle,
    tabs: Vec<HomeTab>,
    slug: String,
    state: LoadState<()>,
    quick_access: Option<QuickAccess>,
    rows: Vec<CardRow>,
    cursor: Option<String>,
    is_loading_more: bool,
    bottom_detector: BottomDetector,
    _task: Option<Task<()>>,
    _more_task: Option<Task<()>>,
}

impl EventEmitter<TvRequest> for TvHome {}

impl TvHome {
    pub fn new(player: Entity<Player>, ring: FocusRing, cx: &mut Context<Self>) -> Self {
        let tabs = cx
            .try_global::<HomeFeedCache>()
            .map(|cache| cache.tabs().to_vec())
            .unwrap_or_default();
        let mut home = Self {
            player,
            ring,
            scroll: ScrollHandle::new(),
            tabs,
            slug: HomeFeedCache::current_slug(cx),
            state: LoadState::Loading,
            quick_access: None,
            rows: Vec::new(),
            cursor: None,
            is_loading_more: false,
            bottom_detector: BottomDetector::default(),
            _task: None,
            _more_task: None,
        };
        home.show_slug(cx);
        home
    }

    fn show_slug(&mut self, cx: &mut Context<Self>) {
        let cache = cx.try_global::<HomeFeedCache>();
        let sections = cache.and_then(|cache| cache.sections(&self.slug));
        let cursor = cache.and_then(|cache| cache.cursor(&self.slug).map(str::to_string));
        match sections {
            Some(sections) => self.show(&sections, cursor, cx),
            None => self.load(cx),
        }
    }

    fn select_tab(&mut self, slug: String, cx: &mut Context<Self>) {
        if slug == self.slug {
            return;
        }
        self.slug = slug;
        self._task = None;
        self._more_task = None;
        self.cursor = None;
        self.is_loading_more = false;
        self.scroll.set_offset(point(px(0.), px(0.)));
        self.show_slug(cx);
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        self.state = LoadState::Loading;
        let slug = self.slug.clone();
        self._task = Some(request(
            cx,
            move |client| api::fetch_home_page(client, slug),
            |this, result, cx| this.apply(result, cx),
        ));
        cx.notify();
    }

    fn apply(&mut self, result: Result<Value, PageError>, cx: &mut Context<Self>) {
        let page = match result {
            Ok(page) => page,
            Err(error) => {
                log::warn!("[tv] home failed to load: {}", error.message);
                self.state = LoadState::Failed(error);
                cx.notify();
                return;
            }
        };
        let tabs = parse_tabs(&page);
        if !tabs.is_empty() {
            self.tabs = tabs;
        }
        let cursor = page.text("cursor").map(str::to_string);
        self.show(page.list("sections"), cursor, cx);
    }

    fn show(&mut self, sections: &[Value], cursor: Option<String>, cx: &mut Context<Self>) {
        self.quick_access = sections
            .iter()
            .find(|section| section.text("sectionType") == Some(SHORTCUT_SECTION))
            .map(|section| {
                QuickAccess::new(
                    section.text("title").unwrap_or_default(),
                    section.list("items"),
                    cx,
                )
            });
        self.rows = build_rows(sections, cx);
        self.cursor = cursor;
        self.bottom_detector.reset();
        self.state = LoadState::Ready(());
        cx.notify();
    }

    fn load_more(&mut self, cx: &mut Context<Self>) {
        let Some(cursor) = self.cursor.clone().filter(|_| !self.is_loading_more) else {
            return;
        };
        self.is_loading_more = true;
        let slug = self.slug.clone();
        self._more_task = Some(request(
            cx,
            move |client| api::fetch_more_home_sections(client, slug, cursor),
            |this, result, cx| {
                this.is_loading_more = false;
                match result {
                    Ok(page) => {
                        this.rows.extend(build_rows(page.list("sections"), cx));
                        this.bottom_detector.reset();
                        this.cursor = page.text("cursor").map(str::to_string);
                    }
                    Err(error) => {
                        log::warn!("[tv] more home sections failed: {}", error.message);
                        this.cursor = None;
                    }
                }
                cx.notify();
            },
        ));
    }

    fn render_tabs(&self, theme: &DerivedTheme, cx: &mut Context<Self>) -> Div {
        let tabs = self.tabs.iter().map(|tab| {
            let style = match tab.slug == self.slug {
                true => ButtonStyle::Active,
                false => ButtonStyle::Plain,
            };
            let entity = cx.entity().downgrade();
            let slug = tab.slug.clone();
            let id = format!("tv-home-tab-{}", tab.slug);
            render_button(
                &self.ring,
                id,
                None,
                Some(tab.name.clone().into()),
                style,
                theme,
            )
            .group("tv-home-tabs")
            .scroller(&self.scroll)
            .on_press(move |_, cx| {
                let slug = slug.clone();
                entity.update(cx, |home, cx| home.select_tab(slug, cx)).ok();
            })
        });
        div().px(px(EDGE_PADDING_PX)).flex().gap_4().children(tabs)
    }

    fn render_feed(&self, theme: &DerivedTheme, cx: &mut Context<Self>) -> Div {
        let entity = cx.entity().downgrade();
        let quick_access = self.quick_access.as_ref().map(|quick_access| {
            let entity = entity.clone();
            let on_press = Rc::new(move |index, cx: &mut App| {
                entity
                    .update(cx, |home, cx| {
                        if let Some(quick_access) = &home.quick_access {
                            quick_access.activate(index, &home.player, cx);
                        }
                    })
                    .ok();
            });
            quick_access.render(&self.ring, &self.scroll, on_press, theme)
        });
        let rows = self.rows.iter().enumerate().map(|(row_index, row)| {
            let entity = entity.clone();
            let on_press = Rc::new(move |index, cx: &mut App| {
                entity
                    .update(cx, |home, cx| {
                        if let Some(row) = home.rows.get(row_index) {
                            row.activate(index, &home.player, cx);
                        }
                    })
                    .ok();
            });
            let is_default = row_index == 0 && self.quick_access.is_none();
            let prefix = format!("tv-home-{row_index}");
            row.render(
                &self.ring,
                &prefix,
                &self.scroll,
                is_default,
                on_press,
                theme,
            )
        });
        div()
            .flex()
            .flex_col()
            .gap(px(40.))
            .children(quick_access)
            .children(rows)
    }
}

fn build_rows(sections: &[Value], cx: &App) -> Vec<CardRow> {
    sections
        .iter()
        .filter(|section| section.text("sectionType") != Some(SHORTCUT_SECTION))
        .filter_map(|section| {
            CardRow::new(
                section.text("title").unwrap_or_default(),
                section.text("sectionType"),
                section.list("items").to_vec(),
                true,
                cx,
            )
        })
        .collect()
}

impl Render for TvHome {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        let can_load_more = matches!(self.state, LoadState::Ready(()))
            && self.cursor.is_some()
            && !self.is_loading_more;
        if can_load_more && self.bottom_detector.is_reached(&self.scroll, cx) {
            cx.defer_in(window, |home, _, cx| home.load_more(cx));
        }
        let entity = cx.entity().downgrade();
        let body = match &self.state {
            LoadState::Loading => div(),
            LoadState::Failed(error) => {
                render_load_failure(&self.ring, &error.message, &theme, move |cx| {
                    entity.update(cx, |home, cx| home.load(cx)).ok();
                })
            }
            LoadState::Ready(()) => self.render_feed(&theme, cx),
        };
        div()
            .id("tv-home")
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .py(px(EDGE_PADDING_PX))
            .flex()
            .flex_col()
            .gap(px(32.))
            .when(self.tabs.len() > 1, |this| {
                this.child(self.render_tabs(&theme, cx))
            })
            .child(body)
    }
}
