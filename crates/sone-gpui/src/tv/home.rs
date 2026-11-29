use std::rc::Rc;

use gpui_kit::*;
use serde_json::Value;

use super::button::render_load_failure;
use super::card_row::{CardRow, EDGE_PADDING_PX};
use super::focus::FocusRing;
use super::TvRequest;
use crate::appearance::DerivedTheme;
use crate::pages::api;
use crate::pages::json::JsonExt;
use crate::pages::loading::{request, LoadState, PageError};
use crate::pages::HomeFeedCache;
use crate::playback::Player;

const SHORTCUT_SECTION: &str = "SHORTCUT_LIST";

pub struct TvHome {
    player: Entity<Player>,
    ring: FocusRing,
    scroll: ScrollHandle,
    slug: String,
    state: LoadState<()>,
    rows: Vec<CardRow>,
    _task: Option<Task<()>>,
}

impl EventEmitter<TvRequest> for TvHome {}

impl TvHome {
    pub fn new(player: Entity<Player>, ring: FocusRing, cx: &mut Context<Self>) -> Self {
        let mut home = Self {
            player,
            ring,
            scroll: ScrollHandle::new(),
            slug: HomeFeedCache::current_slug(cx),
            state: LoadState::Loading,
            rows: Vec::new(),
            _task: None,
        };
        let sections = cx
            .try_global::<HomeFeedCache>()
            .and_then(|cache| cache.sections(&home.slug));
        match sections {
            Some(sections) => home.show(&sections, cx),
            None => home.load(cx),
        }
        home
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
        self.show(page.list("sections"), cx);
    }

    fn show(&mut self, sections: &[Value], cx: &mut Context<Self>) {
        self.rows = sections
            .iter()
            .filter_map(|section| {
                let section_type = section.text("sectionType");
                CardRow::new(
                    section.text("title").unwrap_or_default(),
                    section_type,
                    section.list("items").to_vec(),
                    section_type != Some(SHORTCUT_SECTION),
                    cx,
                )
            })
            .collect();
        self.state = LoadState::Ready(());
        cx.notify();
    }
}

impl Render for TvHome {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        let entity = cx.entity().downgrade();
        let body = match &self.state {
            LoadState::Loading => div(),
            LoadState::Failed(error) => {
                render_load_failure(&self.ring, &error.message, &theme, move |cx| {
                    entity.update(cx, |home, cx| home.load(cx)).ok();
                })
            }
            LoadState::Ready(()) => {
                div()
                    .flex()
                    .flex_col()
                    .gap(px(40.))
                    .children(self.rows.iter().enumerate().map(|(row_index, row)| {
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
                        row.render(
                            &self.ring,
                            &format!("tv-home-{row_index}"),
                            &self.scroll,
                            row_index == 0,
                            on_press,
                            &theme,
                        )
                    }))
            }
        };
        div()
            .id("tv-home")
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .py(px(EDGE_PADDING_PX))
            .child(body)
    }
}
