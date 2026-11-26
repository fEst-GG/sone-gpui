mod shortcuts;
mod skeleton;
mod tabs;

use std::collections::HashMap;

use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use serde_json::Value;

use super::item;
use super::json::JsonExt;
use super::loading::{request, LoadState, PageError};
use super::page::{render_page_container, render_page_root};
use super::sections::{build_sections, SectionView};
use super::{api, PageScroll};
use crate::appearance::DerivedTheme;
use crate::empty_state::EmptyState;
use crate::navigation::ViewSelected;
use crate::playback::Player;

const LOAD_MORE_DISTANCE: f32 = 200.;
const DEFAULT_SLUG: &str = "static";

#[derive(Clone, PartialEq)]
pub struct HomeTab {
    pub name: String,
    pub slug: String,
}

#[derive(Default)]
pub struct HomeFeedCache {
    tabs: Vec<HomeTab>,
    feeds: HashMap<String, Feed>,
    last_slug: Option<String>,
}

impl Global for HomeFeedCache {}

#[derive(Default)]
struct Feed {
    sections: Vec<Box<str>>,
    cursor: Option<String>,
    has_paginated: bool,
}

pub struct Home {
    player: Entity<Player>,
    scroll: PageScroll,
    active_slug: String,
    state: LoadState<()>,
    is_loading_more: bool,
    failed_cursor: Option<String>,
    sections: Vec<SectionView>,
    shortcut_items: Vec<Value>,
    has_shortcuts: bool,
    _tasks: Vec<Task<()>>,
    _subscriptions: Vec<Subscription>,
}

impl EventEmitter<ViewSelected> for Home {}

fn serialize_sections(page: &Value) -> impl Iterator<Item = Box<str>> + '_ {
    page.list("sections")
        .iter()
        .map(|section| section.to_string().into())
}

fn parse_sections(sections: &[Box<str>]) -> Vec<Value> {
    sections
        .iter()
        .filter_map(|section| serde_json::from_str(section).ok())
        .collect()
}

fn parse_tabs(value: &Value) -> Vec<HomeTab> {
    value
        .list("tabs")
        .iter()
        .map(|tab| HomeTab {
            name: tab.text("name").unwrap_or_default().to_string(),
            slug: tab.text("tabType").unwrap_or_default().to_lowercase(),
        })
        .collect()
}

impl Home {
    pub fn new(player: Entity<Player>, scroll: PageScroll, cx: &mut Context<Self>) -> Self {
        let cache = cx.try_global::<HomeFeedCache>();
        let active_slug = cache
            .and_then(|cache| cache.last_slug.clone())
            .or_else(|| cache.and_then(|cache| cache.tabs.first().map(|tab| tab.slug.clone())))
            .unwrap_or_else(|| DEFAULT_SLUG.to_string());
        let mut home = Self {
            player,
            scroll,
            active_slug: active_slug.clone(),
            state: LoadState::Loading,
            is_loading_more: false,
            failed_cursor: None,
            sections: Vec::new(),
            shortcut_items: Vec::new(),
            has_shortcuts: false,
            _tasks: Vec::new(),
            _subscriptions: Vec::new(),
        };
        if cx.try_global::<HomeFeedCache>().is_none() {
            cx.set_global(HomeFeedCache::default());
        }
        if cx
            .global::<HomeFeedCache>()
            .feeds
            .contains_key(&active_slug)
        {
            home.state = LoadState::Ready(());
            home.rebuild_sections(cx);
        } else {
            home.load_tab(&active_slug, cx);
        }
        home
    }

    fn tabs<'a>(&self, cx: &'a Context<Self>) -> &'a [HomeTab] {
        &cx.global::<HomeFeedCache>().tabs
    }

    fn load_tab(&mut self, slug: &str, cx: &mut Context<Self>) {
        let slug = slug.to_string();
        let request_slug = slug.clone();
        let task = request(
            cx,
            move |client| api::fetch_home_page(client, request_slug),
            move |this, result, cx| this.apply_tab(slug, result, cx),
        );
        self._tasks.push(task);
    }

    fn apply_tab(
        &mut self,
        slug: String,
        result: Result<Value, PageError>,
        cx: &mut Context<Self>,
    ) {
        let is_active = slug == self.active_slug;
        match result {
            Ok(page) => {
                let tabs = parse_tabs(&page);
                let is_first_load = cx.global::<HomeFeedCache>().tabs.is_empty();
                let cache = cx.global_mut::<HomeFeedCache>();
                if !tabs.is_empty() {
                    cache.tabs = tabs;
                }
                cache.feeds.entry(slug.clone()).or_insert_with(|| Feed {
                    sections: serialize_sections(&page).collect(),
                    cursor: page.text("cursor").map(str::to_string),
                    has_paginated: false,
                });
                if is_active {
                    self.state = LoadState::Ready(());
                    self.rebuild_sections(cx);
                }
                if is_first_load {
                    self.prefetch_other_tabs(cx);
                }
            }
            Err(error) => {
                log::warn!("[home] {slug} failed to load: {}", error.message);
                if is_active {
                    self.state = LoadState::Failed(error);
                }
            }
        }
        cx.notify();
    }

    fn prefetch_other_tabs(&mut self, cx: &mut Context<Self>) {
        let unloaded_slugs: Vec<String> = cx
            .global::<HomeFeedCache>()
            .tabs
            .iter()
            .map(|tab| tab.slug.clone())
            .filter(|slug| *slug != self.active_slug)
            .filter(|slug| !cx.global::<HomeFeedCache>().feeds.contains_key(slug))
            .collect();
        for slug in unloaded_slugs {
            self.load_tab(&slug, cx);
        }
    }

    pub fn select_tab(&mut self, slug: &str, cx: &mut Context<Self>) {
        if slug == self.active_slug {
            return;
        }
        self.active_slug = slug.to_string();
        cx.global_mut::<HomeFeedCache>().last_slug = Some(slug.to_string());
        self.failed_cursor = None;
        if cx.global::<HomeFeedCache>().feeds.contains_key(slug) {
            self.state = LoadState::Ready(());
            self.rebuild_sections(cx);
        } else {
            self.state = LoadState::Loading;
            self.rebuild_sections(cx);
            self.load_tab(slug, cx);
        }
        cx.notify();
    }

    fn retry(&mut self, cx: &mut Context<Self>) {
        self.state = LoadState::Loading;
        let slug = self.active_slug.clone();
        self.load_tab(&slug, cx);
        cx.notify();
    }

    fn load_more(&mut self, cx: &mut Context<Self>) {
        let slug = self.active_slug.clone();
        let Some(cursor) = cx
            .global::<HomeFeedCache>()
            .feeds
            .get(&slug)
            .and_then(|feed| feed.cursor.clone())
        else {
            return;
        };
        if self.is_loading_more || self.failed_cursor.as_ref() == Some(&cursor) {
            return;
        }
        self.is_loading_more = true;
        let request_slug = slug.clone();
        let request_cursor = cursor.clone();
        let task = request(
            cx,
            move |client| api::fetch_more_home_sections(client, request_slug, request_cursor),
            move |this, result, cx| {
                this.is_loading_more = false;
                match result {
                    Ok(page) => {
                        let cache = cx.global_mut::<HomeFeedCache>();
                        if let Some(feed) = cache.feeds.get_mut(&slug) {
                            feed.sections.extend(serialize_sections(&page));
                            feed.cursor = page.text("cursor").map(str::to_string);
                            feed.has_paginated = true;
                        }
                        this.rebuild_sections(cx);
                    }
                    Err(error) => {
                        log::warn!("[home] more sections failed: {}", error.message);
                        this.failed_cursor = Some(cursor);
                    }
                }
                cx.notify();
            },
        );
        self._tasks.push(task);
        cx.notify();
    }

    fn rebuild_sections(&mut self, cx: &mut Context<Self>) {
        self.sections.clear();
        self._subscriptions.clear();
        let Some(feed) = cx.global::<HomeFeedCache>().feeds.get(&self.active_slug) else {
            return;
        };
        let sections = parse_sections(&feed.sections);
        let shortcut = sections
            .iter()
            .find(|section| section.text("sectionType") == Some("SHORTCUT_LIST"));
        self.has_shortcuts = shortcut.is_some();
        self.shortcut_items = shortcut
            .map(|section| {
                section
                    .list("items")
                    .iter()
                    .filter(|item| !item::is_my_tracks(item))
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();
        let prefix = format!("home-{}", self.active_slug);
        let player = self.player.clone();
        let (sections, subscriptions) =
            build_sections(&prefix, &sections, Some("SHORTCUT_LIST"), &player, cx);
        self.sections = sections;
        self._subscriptions = subscriptions;
    }
}

impl Render for Home {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        let tabs: Vec<HomeTab> = self.tabs(cx).to_vec();
        let has_content = !self.sections.is_empty() || self.has_shortcuts;
        let root = render_page_root(&theme);
        let body = match &self.state {
            LoadState::Loading => skeleton::render_loading(&theme, &tabs, &self.active_slug, cx),
            LoadState::Failed(error) if !has_content => {
                self.render_failure(Some(error.message.clone().into()), &tabs, cx)
            }
            LoadState::Ready(()) if !has_content => self.render_failure(None, &tabs, cx),
            _ => {
                if self.scroll.is_near_bottom(LOAD_MORE_DISTANCE) && !self.is_loading_more {
                    cx.defer_in(window, |this, _, cx| this.load_more(cx));
                }
                self.render_content(&tabs, &theme, cx)
            }
        };
        let is_failed = matches!(self.state, LoadState::Failed(_)) && !has_content;
        root.when(is_failed, |this| this.h_full().flex().flex_col())
            .child(
                render_page_container()
                    .px_6()
                    .py_8()
                    .when(is_failed, |this| this.flex_1().flex().flex_col())
                    .child(body),
            )
    }
}

impl Home {
    fn render_failure(
        &self,
        message: Option<SharedString>,
        tabs: &[HomeTab],
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let message_is_error = message.is_some();
        let content = match message {
            Some(message) => tabs::render_retry(&message, cx).into_any_element(),
            None => EmptyState::new("Nothing to show here yet").into_any_element(),
        };
        let is_failed = message_is_error;
        div()
            .when(is_failed, |this| this.flex_1().flex().flex_col())
            .child(tabs::render_tabs(tabs, &self.active_slug, 32., cx))
            .child(if is_failed {
                div().flex_1().child(content).into_any_element()
            } else {
                content
            })
            .into_any_element()
    }

    fn render_content(
        &self,
        tabs: &[HomeTab],
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let sections = self.sections.iter().map(SectionView::element);
        div()
            .child(tabs::render_tabs(
                tabs,
                &self.active_slug,
                if self.has_shortcuts { 40. } else { 32. },
                cx,
            ))
            .when(self.has_shortcuts, |this| {
                this.child(shortcuts::render_shortcuts(
                    &self.shortcut_items,
                    &self.player,
                    theme,
                    cx,
                ))
            })
            .children(sections)
            .when(self.is_loading_more, |this| {
                this.child(skeleton::render_section_skeletons(theme, 2))
            })
            .into_any_element()
    }
}

#[cfg(test)]
mod tests;
