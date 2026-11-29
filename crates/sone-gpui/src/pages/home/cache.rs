use std::collections::HashMap;

use gpui_kit::*;
use serde_json::Value;

use crate::pages::json::JsonExt;

const DEFAULT_SLUG: &str = "static";

#[derive(Clone, PartialEq)]
pub struct HomeTab {
    pub name: String,
    pub slug: String,
}

#[derive(Default)]
pub struct HomeFeedCache {
    pub(super) tabs: Vec<HomeTab>,
    pub(super) feeds: HashMap<String, Feed>,
    pub(super) last_slug: Option<String>,
}

impl Global for HomeFeedCache {}

#[derive(Default)]
pub(super) struct Feed {
    pub(super) sections: Vec<Box<str>>,
    pub(super) cursor: Option<String>,
    pub(super) has_paginated: bool,
}

impl HomeFeedCache {
    pub fn current_slug(cx: &App) -> String {
        let cache = cx.try_global::<Self>();
        cache
            .and_then(|cache| cache.last_slug.clone())
            .or_else(|| cache.and_then(|cache| cache.tabs.first().map(|tab| tab.slug.clone())))
            .unwrap_or_else(|| DEFAULT_SLUG.to_string())
    }

    pub fn tabs(&self) -> &[HomeTab] {
        &self.tabs
    }

    pub fn cursor(&self, slug: &str) -> Option<&str> {
        self.feeds.get(slug)?.cursor.as_deref()
    }

    pub fn sections(&self, slug: &str) -> Option<Vec<Value>> {
        let feed = self.feeds.get(slug)?;
        Some(
            feed.sections
                .iter()
                .filter_map(|section| serde_json::from_str(section).ok())
                .collect(),
        )
    }

    pub fn insert_page(&mut self, slug: &str, page: &Value) -> bool {
        let is_first_load = self.tabs.is_empty();
        let tabs = parse_tabs(page);
        if !tabs.is_empty() {
            self.tabs = tabs;
        }
        self.feeds.entry(slug.to_string()).or_insert_with(|| Feed {
            sections: serialize_sections(page).collect(),
            cursor: page.text("cursor").map(str::to_string),
            has_paginated: false,
        });
        is_first_load
    }
}

pub(super) fn serialize_sections(page: &Value) -> impl Iterator<Item = Box<str>> + '_ {
    page.list("sections")
        .iter()
        .map(|section| section.to_string().into())
}

pub fn parse_tabs(value: &Value) -> Vec<HomeTab> {
    value
        .list("tabs")
        .iter()
        .map(|tab| HomeTab {
            name: tab.text("name").unwrap_or_default().to_string(),
            slug: tab.text("tabType").unwrap_or_default().to_lowercase(),
        })
        .collect()
}
