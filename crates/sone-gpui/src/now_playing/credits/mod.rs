mod rows;

use gpui_kit::*;
use tidal_client::tidal_api::TidalTrack;

use super::requests::{fetch_artist_bio, fetch_credits, Credit};
use super::scroll_area::{render_empty_state, render_scroll_area};
use crate::appearance::{DerivedTheme, ScrollGutter};
use crate::backend::AppState;
use crate::navigation::ViewSelected;
use crate::pages::artist::bio::{parse_bio, BioParagraph};
use crate::pages::loading::LoadState;
use crate::playback::Player;
use crate::smooth_scroll::SmoothScroll;

enum Bio {
    Loading,
    Ready(Vec<BioParagraph>),
    Missing,
}

pub struct CreditsView {
    player: Entity<Player>,
    track_id: Option<u64>,
    artist_id: Option<u64>,
    credits: LoadState<Vec<Credit>>,
    bio: Bio,
    scroll_handle: ScrollHandle,
    smooth_scroll: SmoothScroll,
    gutter: ScrollGutter,
    credits_request: Option<Task<()>>,
    bio_request: Option<Task<()>>,
    _player_observation: Subscription,
}

impl EventEmitter<ViewSelected> for CreditsView {}

impl CreditsView {
    pub fn new(player: Entity<Player>, cx: &mut Context<Self>) -> Self {
        let scroll_handle = ScrollHandle::new();
        let mut view = Self {
            track_id: None,
            artist_id: None,
            credits: LoadState::Loading,
            bio: Bio::Missing,
            smooth_scroll: SmoothScroll::new(&scroll_handle),
            gutter: ScrollGutter::default(),
            scroll_handle,
            credits_request: None,
            bio_request: None,
            _player_observation: cx.observe(&player, |this, _, cx| {
                this.follow_track(cx);
                cx.notify();
            }),
            player,
        };
        view.follow_track(cx);
        view
    }

    fn follow_track(&mut self, cx: &mut Context<Self>) {
        let track = self.player.read(cx).current_track().cloned();
        let Some(track) = track else {
            return;
        };
        if self.track_id != Some(track.id) {
            self.track_id = Some(track.id);
            self.gutter.unpin();
            self.load_credits(track.id, cx);
        }
        let artist_id = track.artist.as_ref().map(|artist| artist.id);
        if self.artist_id != artist_id {
            self.artist_id = artist_id;
            self.load_bio(artist_id, cx);
        }
    }

    fn load_credits(&mut self, track_id: u64, cx: &mut Context<Self>) {
        self.credits = LoadState::Loading;
        let state = AppState::global(cx);
        let request = state.spawn(fetch_credits(state.tidal_client.clone(), track_id));
        self.credits_request = Some(cx.spawn(async move |this, cx| {
            let result = request.await.map_err(Into::into).and_then(|result| result);
            this.update(cx, |this, cx| {
                if this.track_id == Some(track_id) {
                    this.credits = LoadState::from_result(result);
                    cx.notify();
                }
            })
            .ok();
        }));
    }

    fn load_bio(&mut self, artist_id: Option<u64>, cx: &mut Context<Self>) {
        self.bio_request = None;
        let Some(artist_id) = artist_id else {
            self.bio = Bio::Missing;
            return;
        };
        self.bio = Bio::Loading;
        let state = AppState::global(cx);
        let request = state.spawn(fetch_artist_bio(state.tidal_client.clone(), artist_id));
        self.bio_request = Some(cx.spawn(async move |this, cx| {
            let text = request.await.ok().and_then(Result::ok);
            this.update(cx, |this, cx| {
                if this.artist_id == Some(artist_id) {
                    let paragraphs = text.map(|text| parse_bio(&text)).unwrap_or_default();
                    this.bio = match paragraphs.is_empty() {
                        true => Bio::Missing,
                        false => Bio::Ready(paragraphs),
                    };
                    cx.notify();
                }
            })
            .ok();
        }));
    }

    fn has_nothing_to_show(&self) -> bool {
        let has_no_credits = match &self.credits {
            LoadState::Loading => false,
            LoadState::Ready(credits) => credits.is_empty(),
            LoadState::Failed(_) => true,
        };
        has_no_credits && matches!(self.bio, Bio::Missing)
    }
}

impl Render for CreditsView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        let track = self.player.read(cx).current_track().cloned();
        let content = match track {
            Some(track) if !self.has_nothing_to_show() => {
                self.render_details(&track, &theme, cx).into_any_element()
            }
            _ => render_empty_state(
                "icons/users.svg",
                "No credits available for this track",
                &theme,
            )
            .into_any_element(),
        };
        render_scroll_area(
            "credits-scroll",
            &self.scroll_handle,
            &self.smooth_scroll,
            &self.gutter,
            content,
            &theme,
        )
    }
}

pub(super) fn format_release_date(track: &TidalTrack) -> Option<String> {
    let date = track.album.as_ref()?.release_date.as_deref()?;
    let mut parts = date.get(..10)?.split('-');
    let year: u32 = parts.next()?.parse().ok()?;
    let month: u32 = parts.next()?.parse().ok()?;
    let day: u32 = parts.next()?.parse().ok()?;
    Some(format!("{month}/{day}/{year}"))
}

#[cfg(test)]
mod tests {
    use super::format_release_date;

    #[test]
    fn a_release_date_reads_month_day_year() {
        let track = |date: &str| {
            serde_json::from_value(serde_json::json!({
                "id": 1, "title": "t", "duration": 1,
                "album": { "id": 2, "title": "a", "releaseDate": date }
            }))
            .unwrap()
        };
        assert_eq!(
            format_release_date(&track("2020-05-01")).as_deref(),
            Some("5/1/2020")
        );
        assert_eq!(
            format_release_date(&track("2019-12-31T00:00:00.000+0000")).as_deref(),
            Some("12/31/2019")
        );
        assert_eq!(format_release_date(&track("soon")), None);
    }
}
