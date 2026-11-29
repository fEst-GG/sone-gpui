use std::rc::Rc;

use gpui_kit::*;
use serde_json::Value;

use super::button::render_load_failure;
use super::card_row::{CardRow, EDGE_PADDING_PX};
use super::focus::FocusRing;
use super::page::render_page_title;
use super::TvRequest;
use crate::appearance::DerivedTheme;
use crate::navigation::{AppView, FeedUnseen};
use crate::pages::api;
use crate::pages::feed::model::{current_month_index, group_by_period, parse_feed, FeedEntry};
use crate::pages::feed::resolve_user_id;
use crate::pages::feed::targets::resolve_entry_view;
use crate::pages::loading::{request, LoadState, PageError};
use crate::pages::CurrentUser;

struct FeedRow {
    entries: Vec<FeedEntry>,
    cards: CardRow,
}

pub struct TvFeed {
    ring: FocusRing,
    scroll: ScrollHandle,
    state: LoadState<Vec<FeedRow>>,
    _task: Option<Task<()>>,
    _seen_task: Task<()>,
}

impl EventEmitter<TvRequest> for TvFeed {}

impl TvFeed {
    pub fn new(ring: FocusRing, cx: &mut Context<Self>) -> Self {
        let user_id = cx.try_global::<CurrentUser>().and_then(|user| user.0);
        let seen_task = request(
            cx,
            move |client| async move {
                api::mark_feed_seen(client.clone(), resolve_user_id(&client, user_id).await?).await
            },
            |_, result, cx| match result {
                Ok(_) => FeedUnseen::global(cx).update(cx, |unseen, cx| unseen.mark_seen(cx)),
                Err(error) => log::warn!("[tv] marking the feed seen failed: {}", error.message),
            },
        );
        let mut feed = Self {
            ring,
            scroll: ScrollHandle::new(),
            state: LoadState::Loading,
            _task: None,
            _seen_task: seen_task,
        };
        feed.load(cx);
        feed
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        self.state = LoadState::Loading;
        let user_id = cx.try_global::<CurrentUser>().and_then(|user| user.0);
        self._task = Some(request(
            cx,
            move |client| async move {
                api::fetch_feed(client.clone(), resolve_user_id(&client, user_id).await?).await
            },
            |this, result, cx| this.apply(result, cx),
        ));
        cx.notify();
    }

    pub(super) fn apply(&mut self, result: Result<Value, PageError>, cx: &mut Context<Self>) {
        self.state = LoadState::from_result(result.map(|feed| {
            group_by_period(parse_feed(&feed), current_month_index())
                .into_iter()
                .filter_map(|group| {
                    let items = group
                        .entries
                        .iter()
                        .map(|entry| entry.item.clone())
                        .collect();
                    let cards = CardRow::new(group.label, None, items, true, cx)?;
                    Some(FeedRow {
                        entries: group.entries,
                        cards,
                    })
                })
                .collect()
        }));
        if let LoadState::Failed(error) = &self.state {
            log::warn!("[tv] feed failed to load: {}", error.message);
        }
        cx.notify();
    }

    fn open(&mut self, row_index: usize, index: usize, cx: &mut Context<Self>) {
        let LoadState::Ready(rows) = &self.state else {
            return;
        };
        let entry = rows.get(row_index).and_then(|row| row.entries.get(index));
        if let Some(view) = entry.and_then(resolve_entry_view) {
            cx.emit(TvRequest::Open(view));
        }
    }
}

impl Render for TvFeed {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        let entity = cx.entity().downgrade();
        let body = match &self.state {
            LoadState::Loading => div(),
            LoadState::Failed(error) => {
                render_load_failure(&self.ring, &error.message, &theme, move |cx| {
                    entity.update(cx, |feed, cx| feed.load(cx)).ok();
                })
            }
            LoadState::Ready(rows) => {
                div()
                    .flex()
                    .flex_col()
                    .gap(px(40.))
                    .children(rows.iter().enumerate().map(|(row_index, row)| {
                        let entity = cx.entity().downgrade();
                        let on_press = Rc::new(move |index, cx: &mut App| {
                            entity
                                .update(cx, |feed, cx| feed.open(row_index, index, cx))
                                .ok();
                        });
                        let prefix = format!("tv-feed-{row_index}");
                        row.cards.render(
                            &self.ring,
                            &prefix,
                            &self.scroll,
                            row_index == 0,
                            on_press,
                            &theme,
                        )
                    }))
            }
        };
        div()
            .id("tv-feed")
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .py(px(EDGE_PADDING_PX))
            .flex()
            .flex_col()
            .gap(px(32.))
            .child(render_page_title(AppView::Feed.title()))
            .child(body)
    }
}
