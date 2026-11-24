mod rows;
#[cfg(test)]
mod tests;
mod view;

use std::path::PathBuf;
use std::time::Duration;

use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::*;

use super::search_history;
use super::suggestions::{parse_suggestions, DirectHit, Suggestions, TextSuggestion};
use crate::backend::AppState;
use crate::navigation::{AppView, PlaylistSummary, ViewSelected};
use crate::pages::measure::MeasuredBounds;
use crate::pages::play::play_single;
use crate::pages::{api, loading::request};
use crate::playback::Player;

const DEBOUNCE: Duration = Duration::from_millis(300);
const SUGGESTION_LIMIT: u32 = 10;
const HISTORY_ROWS: usize = 5;

#[derive(Debug, Clone, PartialEq)]
pub enum Row {
    History(String),
    Text(TextSuggestion),
    Hit(usize),
    ViewAll,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Up,
    Down,
}

pub struct SearchBar {
    input: Entity<InputState>,
    player: Entity<Player>,
    is_open: bool,
    suggestions: Suggestions,
    is_searching: bool,
    history: Vec<String>,
    history_path: PathBuf,
    highlighted_index: Option<usize>,
    dropdown_scroll: ScrollHandle,
    field_bounds: MeasuredBounds,
    pending_query: Option<String>,
    query: String,
    input_text: String,
    _debounce: Option<Task<()>>,
    _request: Option<Task<()>>,
    _subscription: Subscription,
}

impl EventEmitter<ViewSelected> for SearchBar {}

pub fn next_highlight(current: Option<usize>, count: usize, step: Step) -> Option<usize> {
    if count == 0 {
        return None;
    }
    match (step, current) {
        (Step::Down, None) => Some(0),
        (Step::Down, Some(index)) if index + 1 < count => Some(index + 1),
        (Step::Down, Some(_)) => None,
        (Step::Up, None) => Some(count - 1),
        (Step::Up, Some(0)) => None,
        (Step::Up, Some(index)) => Some(index - 1),
    }
}

impl SearchBar {
    pub fn new(player: Entity<Player>, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input = cx.new(|cx| InputState::new(window, cx).placeholder("Search"));
        let subscription =
            cx.subscribe_in(
                &input,
                window,
                |this, input, event, window, cx| match event {
                    InputEvent::Change => {
                        let text = input.read(cx).value().to_string();
                        this.handle_change(text, cx);
                    }
                    InputEvent::PressEnter { .. } => this.submit(window, cx),
                    InputEvent::Focus => {
                        this.is_open = true;
                        cx.notify();
                    }
                    InputEvent::Blur => {}
                },
            );
        let history_path =
            search_history::resolve_history_path(&AppState::global(cx).settings_path);
        Self {
            input,
            player,
            is_open: false,
            suggestions: Suggestions::default(),
            is_searching: false,
            history: search_history::load(&history_path),
            history_path,
            highlighted_index: None,
            dropdown_scroll: ScrollHandle::new(),
            field_bounds: MeasuredBounds::default(),
            pending_query: None,
            query: String::new(),
            input_text: String::new(),
            _debounce: None,
            _request: None,
            _subscription: subscription,
        }
    }

    pub fn set_query(&mut self, query: &str, cx: &mut Context<Self>) {
        if self.query != query {
            self.pending_query = Some(query.to_string());
            cx.notify();
        }
    }

    pub fn focus_input(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.input.update(cx, |input, cx| input.focus(window, cx));
        self.is_open = true;
        cx.notify();
    }

    fn trimmed_query(&self) -> &str {
        self.query.trim()
    }

    pub fn rows(&self) -> Vec<Row> {
        let query = self.trimmed_query();
        let mut rows = Vec::new();
        if !self.is_open {
            return rows;
        }
        if query.is_empty() {
            let history = search_history::filter_matching(&self.history, query);
            rows.extend(history.into_iter().take(HISTORY_ROWS).map(Row::History));
            return rows;
        }
        rows.extend(self.suggestions.text.iter().cloned().map(Row::Text));
        rows.extend((0..self.suggestions.hits.len()).map(Row::Hit));
        if !self.suggestions.hits.is_empty() {
            rows.push(Row::ViewAll);
        }
        rows
    }

    fn handle_change(&mut self, text: String, cx: &mut Context<Self>) {
        if text == self.input_text {
            return;
        }
        self.input_text = text.clone();
        self.query = text;
        self.is_open = true;
        self.highlighted_index = None;
        self._debounce = None;
        let query = self.query.trim().to_string();
        if query.is_empty() {
            self.suggestions = Suggestions::default();
            self.is_searching = false;
            self._request = None;
            cx.notify();
            return;
        }
        self.is_searching = true;
        self._debounce = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(DEBOUNCE).await;
            this.update(cx, |this, cx| this.fetch_suggestions(query, cx))
                .ok();
        }));
        cx.notify();
    }

    fn fetch_suggestions(&mut self, query: String, cx: &mut Context<Self>) {
        let trimmed_query = query.clone();
        self._request = Some(request(
            cx,
            move |client| api::fetch_suggestions(client, trimmed_query, SUGGESTION_LIMIT),
            move |this, result, cx| {
                if this.query.trim() != query {
                    return;
                }
                this.suggestions = result
                    .map(|response| parse_suggestions(&response))
                    .unwrap_or_default();
                this.is_searching = false;
                this.highlighted_index = None;
                cx.notify();
            },
        ));
    }

    fn child_index(&self, row_index: usize) -> usize {
        let rows = self.rows();
        let has_header = rows.iter().any(|row| matches!(row, Row::History(_)));
        let text_count = rows
            .iter()
            .filter(|row| matches!(row, Row::Text(_)))
            .count();
        let has_divider = text_count > 0 && rows.iter().any(|row| matches!(row, Row::Hit(_)));
        row_index + usize::from(has_header) + usize::from(has_divider && row_index >= text_count)
    }

    pub fn move_highlight(&mut self, step: Step, cx: &mut Context<Self>) {
        let count = self.rows().len();
        self.highlighted_index = next_highlight(self.highlighted_index, count, step);
        if let Some(index) = self.highlighted_index {
            self.dropdown_scroll.scroll_to_item(self.child_index(index));
        }
        cx.notify();
    }

    fn remember(&mut self, query: &str) {
        self.history = search_history::with_query(&self.history, query);
        search_history::save(&self.history_path, &self.history);
    }

    fn forget(&mut self, query: &str, cx: &mut Context<Self>) {
        self.history = search_history::filter_out_query(&self.history, query);
        search_history::save(&self.history_path, &self.history);
        cx.notify();
    }

    pub fn close(&mut self, cx: &mut Context<Self>) {
        self.is_open = false;
        self.highlighted_index = None;
        cx.notify();
    }

    fn search_for(&mut self, query: &str, cx: &mut Context<Self>) {
        let query = query.trim().to_string();
        if query.is_empty() {
            return;
        }
        self.pending_query = Some(query.clone());
        self.query = query.clone();
        self.suggestions = Suggestions::default();
        self.remember(&query);
        self.close(cx);
        cx.emit(ViewSelected(AppView::Search { query, tab: None }));
    }

    fn submit(&mut self, _window: &mut Window, cx: &mut Context<Self>) {
        match self
            .highlighted_index
            .and_then(|index| self.rows().get(index).cloned())
        {
            Some(row) => self.activate(row, cx),
            None => {
                let query = self.query.clone();
                self.search_for(&query, cx);
            }
        }
    }

    pub fn activate(&mut self, row: Row, cx: &mut Context<Self>) {
        match row {
            Row::History(query) => self.search_for(&query, cx),
            Row::Text(suggestion) => self.search_for(&suggestion.query, cx),
            Row::ViewAll => {
                let query = self.query.clone();
                self.search_for(&query, cx);
            }
            Row::Hit(index) => {
                let Some(hit) = self.suggestions.hits.get(index).cloned() else {
                    return;
                };
                self.close(cx);
                let view = match hit {
                    DirectHit::Artist { id, name, .. } => Some(AppView::Artist {
                        artist_id: id,
                        name,
                    }),
                    DirectHit::Album { id, title, .. } => Some(AppView::Album {
                        album_id: id,
                        title,
                    }),
                    DirectHit::Track {
                        track,
                        album_id,
                        album_title,
                    } => match album_id {
                        Some(album_id) => Some(AppView::Album {
                            album_id,
                            title: album_title,
                        }),
                        None => {
                            play_single(&self.player, *track, cx);
                            None
                        }
                    },
                    DirectHit::Playlist {
                        uuid, title, image, ..
                    } => Some(AppView::Playlist {
                        playlist: PlaylistSummary {
                            uuid,
                            title,
                            image,
                            ..Default::default()
                        },
                        is_user_playlist: false,
                    }),
                };
                if let Some(view) = view {
                    cx.emit(ViewSelected(view));
                }
            }
        }
    }

    fn play_hit(&mut self, index: usize, cx: &mut Context<Self>) {
        if let Some(DirectHit::Track { track, .. }) = self.suggestions.hits.get(index).cloned() {
            play_single(&self.player, *track, cx);
        }
    }

    fn clear(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.query.clear();
        self.suggestions = Suggestions::default();
        self.is_searching = false;
        self.is_open = false;
        self.pending_query = Some(String::new());
        self.input.update(cx, |input, cx| input.focus(window, cx));
        cx.notify();
    }
}
