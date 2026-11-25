use std::time::Duration;

use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use tidal_client::tidal_api::TidalTrack;

use crate::appearance::DerivedTheme;

const FILTER_DELAY: Duration = Duration::from_millis(300);
pub(crate) const FILTER_HEIGHT: f32 = 37.;
const INPUT_PADDING: f32 = 10.;

pub(crate) struct FilterChanged;

pub(crate) fn render_placeholder(text: &'static str, theme: &DerivedTheme) -> Div {
    div()
        .debug_selector(|| "input-placeholder".into())
        .absolute()
        .inset_0()
        .pl(px(INPUT_PADDING))
        .flex()
        .items_center()
        .overflow_hidden()
        .whitespace_nowrap()
        .text_color(theme.text_disabled)
        .child(text)
}

pub(crate) struct FilterInput {
    placeholder: &'static str,
    input: Option<Entity<InputState>>,
    query: String,
    _debounce: Option<Task<()>>,
    _subscription: Option<Subscription>,
}

impl EventEmitter<FilterChanged> for FilterInput {}

impl FilterInput {
    pub fn new(placeholder: &'static str) -> Self {
        Self {
            placeholder,
            input: None,
            query: String::new(),
            _debounce: None,
            _subscription: None,
        }
    }

    pub fn query(&self) -> &str {
        &self.query
    }

    pub fn text(&self, cx: &App) -> SharedString {
        self.input
            .as_ref()
            .map(|input| input.read(cx).value())
            .unwrap_or_default()
    }

    fn open_input(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Entity<InputState> {
        if let Some(input) = &self.input {
            return input.clone();
        }
        let input = cx.new(|cx| InputState::new(window, cx));
        self._subscription = Some(cx.subscribe(&input, |this, _, event, cx| {
            if matches!(event, InputEvent::Change) {
                this.schedule_change(cx);
            }
            cx.notify();
        }));
        self.input = Some(input.clone());
        input
    }

    fn schedule_change(&mut self, cx: &mut Context<Self>) {
        self._debounce = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(FILTER_DELAY).await;
            this.update(cx, |this, cx| {
                this.query = this.text(cx).trim().to_lowercase();
                cx.emit(FilterChanged);
            })
            .ok();
        }));
    }
}

impl Render for FilterInput {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        let input = self.open_input(window, cx);
        let is_focused = input.read(cx).focus_handle(cx).is_focused(window);
        let is_empty = input.read(cx).value().is_empty();
        div()
            .h(px(FILTER_HEIGHT))
            .pl(px(13.))
            .pr(px(12.))
            .flex()
            .items_center()
            .rounded_md()
            .border_1()
            .border_color(if is_focused {
                theme.border_subtle
            } else {
                rgba(0x00000000)
            })
            .bg(theme.bg_surface_hover.alpha(0.6))
            .child(
                svg()
                    .path("icons/search.svg")
                    .size(px(16.))
                    .flex_shrink_0()
                    .text_color(theme.text_disabled),
            )
            .child(
                div()
                    .debug_selector(|| "filter-input".into())
                    .ml(px(-4.))
                    .flex_1()
                    .min_w_0()
                    .text_size(px(13.))
                    .text_color(theme.text_primary)
                    .relative()
                    .child(
                        Input::new(&input)
                            .appearance(false)
                            .bordered(false)
                            .focus_bordered(false),
                    )
                    .when(is_empty, |this| {
                        this.child(render_placeholder(self.placeholder, &theme))
                    }),
            )
    }
}

pub(crate) fn is_match(track: &TidalTrack, query: &str) -> bool {
    let contains = |text: &str| text.to_lowercase().contains(query);
    contains(&track.title)
        || track.artist.as_ref().is_some_and(|a| contains(&a.name))
        || track
            .artists
            .iter()
            .flatten()
            .any(|artist| contains(&artist.name))
        || track.album.as_ref().is_some_and(|a| contains(&a.title))
}

#[cfg(test)]
mod tests {
    use super::is_match;
    use tidal_client::tidal_api::TidalTrack;

    #[test]
    fn the_filter_looks_at_title_artists_and_album() {
        let tracks: Vec<TidalTrack> = [
            (1, "beta", "Zoe", "One"),
            (2, "Alpha", "adam", "two"),
            (3, "Вера", "Ян", "Три"),
        ]
        .into_iter()
        .map(|(id, title, artist, album)| {
            serde_json::from_value(serde_json::json!({
                "id": id,
                "title": title,
                "duration": 1,
                "artist": { "id": 1, "name": artist },
                "album": { "id": 1, "title": album },
            }))
            .unwrap()
        })
        .collect();
        let matches = |query: &str| -> Vec<u64> {
            tracks
                .iter()
                .filter(|track| is_match(track, query))
                .map(|track| track.id)
                .collect()
        };
        assert_eq!(matches("вер"), [3]);
        assert_eq!(matches("adam"), [2]);
        assert_eq!(matches("one"), [1]);
    }
}
