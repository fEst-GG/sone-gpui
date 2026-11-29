use std::rc::Rc;
use std::time::Duration;

use gpui_kit::*;
use serde_json::Value;

use super::button::render_load_failure;
use super::card_row::{CardRow, EDGE_PADDING_PX};
use super::focus::{FocusRing, TextEdit};
use super::keyboard::{apply_edit, render_keyboard, FIRST_KEY_ID};
use super::page::{render_empty_line, render_page_title};
use super::TvRequest;
use crate::appearance::DerivedTheme;
use crate::navigation::AppView;
use crate::pages::api;
use crate::pages::json::JsonExt;
use crate::pages::loading::{request, PageError};
use crate::playback::Player;

const SEARCH_DEBOUNCE: Duration = Duration::from_millis(400);
const RESULT_LIMIT: u32 = 50;
const RESULT_PREFIX: &str = "tv-search-";
const RESULT_SECTIONS: [(&str, &str, &str); 5] = [
    ("tracks", "Tracks", "TRACK_LIST"),
    ("artists", "Artists", "ARTIST_LIST"),
    ("albums", "Albums", "ALBUM_LIST"),
    ("playlists", "Playlists", "PLAYLIST_LIST"),
    ("videos", "Videos", "VIDEO_LIST"),
];

enum SearchState {
    Idle,
    Ready(Vec<CardRow>),
    Failed(PageError),
}

pub struct TvSearch {
    player: Entity<Player>,
    ring: FocusRing,
    scroll: ScrollHandle,
    query: String,
    searched_query: String,
    state: SearchState,
    _task: Option<Task<()>>,
}

impl EventEmitter<TvRequest> for TvSearch {}

impl TvSearch {
    pub fn new(
        query: String,
        player: Entity<Player>,
        ring: FocusRing,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut search = Self {
            player,
            ring,
            scroll: ScrollHandle::new(),
            query,
            searched_query: String::new(),
            state: SearchState::Idle,
            _task: None,
        };
        search.schedule_search(Duration::ZERO, cx);
        search
    }

    #[cfg(test)]
    pub(super) fn query(&self) -> &str {
        &self.query
    }

    pub(super) fn edit(&mut self, edit: TextEdit, cx: &mut Context<Self>) -> bool {
        if !apply_edit(&mut self.query, edit) {
            return false;
        }
        self.schedule_search(SEARCH_DEBOUNCE, cx);
        cx.notify();
        true
    }

    fn schedule_search(&mut self, debounce: Duration, cx: &mut Context<Self>) {
        let query = self.query.trim().to_string();
        if query == self.searched_query {
            return;
        }
        self.searched_query = query.clone();
        if query.is_empty() {
            self.state = SearchState::Idle;
            self._task = None;
            return;
        }
        self._task = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(debounce).await;
            let Ok(search) = this.update(cx, |_, cx| {
                request(
                    cx,
                    move |client| api::fetch_search_results(client, query, RESULT_LIMIT),
                    |this, result, cx| this.apply(result, cx),
                )
            }) else {
                return;
            };
            search.await;
        }));
    }

    fn retry(&mut self, cx: &mut Context<Self>) {
        self.searched_query.clear();
        self.schedule_search(Duration::ZERO, cx);
    }

    fn apply(&mut self, result: Result<Value, PageError>, cx: &mut Context<Self>) {
        self.state = match result {
            Ok(results) => SearchState::Ready(
                RESULT_SECTIONS
                    .iter()
                    .filter_map(|(key, title, section_type)| {
                        let items = results.list(key).to_vec();
                        CardRow::new(title, Some(section_type), items, true, cx)
                    })
                    .collect(),
            ),
            Err(error) => {
                log::warn!("[tv] search failed: {}", error.message);
                SearchState::Failed(error)
            }
        };
        let is_on_old_result = self
            .ring
            .current()
            .is_some_and(|id| id.starts_with(RESULT_PREFIX));
        if is_on_old_result {
            let focus = match &self.state {
                SearchState::Ready(rows) if !rows.is_empty() => format!("{RESULT_PREFIX}0-0"),
                _ => FIRST_KEY_ID.to_string(),
            };
            self.ring.focus(Some(focus.into()));
        }
        cx.notify();
    }

    fn render_state(&self, theme: &DerivedTheme, cx: &mut Context<Self>) -> Vec<Div> {
        let entity = cx.entity().downgrade();
        match &self.state {
            SearchState::Idle => Vec::new(),
            SearchState::Failed(error) => vec![render_load_failure(
                &self.ring,
                &error.message,
                theme,
                move |cx| {
                    entity.update(cx, |search, cx| search.retry(cx)).ok();
                },
            )],
            SearchState::Ready(rows) if rows.is_empty() => vec![render_empty_line(theme)],
            SearchState::Ready(rows) => rows
                .iter()
                .enumerate()
                .map(|(row_index, row)| {
                    let entity = entity.clone();
                    let on_press = Rc::new(move |index, cx: &mut App| {
                        entity
                            .update(cx, |search, cx| {
                                if let SearchState::Ready(rows) = &search.state {
                                    if let Some(row) = rows.get(row_index) {
                                        row.activate(index, &search.player, cx);
                                    }
                                }
                            })
                            .ok();
                    });
                    let prefix = format!("{RESULT_PREFIX}{row_index}");
                    row.render(&self.ring, &prefix, &self.scroll, false, on_press, cx)
                })
                .collect(),
        }
    }
}

impl Render for TvSearch {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        let entity = cx.entity().downgrade();
        let on_edit = Rc::new(move |edit, cx: &mut App| {
            entity
                .update(cx, |search, cx| search.edit(edit, cx))
                .unwrap_or(false)
        });
        let keyboard = render_keyboard(&self.ring, &self.scroll, on_edit, &theme);
        let is_blank = self.query.trim().is_empty();
        let field_text: SharedString = match is_blank {
            true => AppView::Search {
                query: String::new(),
                tab: None,
            }
            .title(),
            false => self.query.clone().into(),
        };
        let field_color = if is_blank {
            theme.text_muted
        } else {
            theme.text_primary
        };
        let state_rows = self.render_state(&theme, cx);
        div()
            .id("tv-search")
            .debug_selector(|| "tv-search".into())
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .py(px(EDGE_PADDING_PX))
            .flex()
            .flex_col()
            .gap(px(32.))
            .child(render_page_title(field_text).text_color(field_color))
            .child(div().px(px(EDGE_PADDING_PX)).child(keyboard))
            .children(state_rows)
    }
}
