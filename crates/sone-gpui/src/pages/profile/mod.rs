use gpui_kit::*;
use serde_json::{json, Value};

use super::api;
use super::artist::bio::{parse_bio, BioParagraph};
use super::card_row::{CardRow, RowSpec};
use super::detail::render_go_back;
use super::json::JsonExt;
use super::loading::{request, CurrentUser, LoadState, PageError};
use super::not_found::render_not_found_content;
use super::page::{page_container, page_root, pulse};
use super::profile_art::pick_hero_file;
use crate::appearance::{DerivedTheme, TypeRole};
use crate::navigation::{AppView, ProfilePlaylistSummary, ViewSelected};
use crate::playback::Player;

const HERO_HEIGHT: f32 = 480.;
const SOCIAL_TYPES: [(&str, &str); 5] = [
    ("INSTAGRAM", "instagram"),
    ("TIKTOK", "tiktok"),
    ("FACEBOOK", "facebook"),
    ("TWITTER", "x"),
    ("SNAPCHAT", "snapchat"),
];

pub struct ProfileData {
    pub name: String,
    pub handle: Option<String>,
    pub bio: Vec<BioParagraph>,
    pub fan_count: Option<u64>,
    pub artist_id: Option<u64>,
    pub hero: Option<(SharedString, f32)>,
    pub socials: Vec<(&'static str, &'static str, String)>,
}

pub fn parse_playlists(profile: &Value) -> Vec<ProfilePlaylistSummary> {
    profile
        .list("publicPlaylists")
        .iter()
        .filter_map(|playlist| {
            Some(ProfilePlaylistSummary {
                id: playlist.text("id")?.to_string(),
                title: playlist.text("title").unwrap_or_default().to_string(),
                access_type: playlist.text("accessType").map(str::to_string),
                number_of_tracks: playlist.count("numberOfTracks").map(|count| count as u32),
                cover_url: playlist.text("coverUrl").map(str::to_string),
            })
        })
        .collect()
}

pub fn playlist_card_item(playlist: &ProfilePlaylistSummary, owner: &str) -> Value {
    json!({
        "uuid": playlist.id,
        "title": playlist.title,
        "image": playlist.cover_url,
        "subTitle": owner,
        "numberOfTracks": playlist.number_of_tracks,
        "creator": { "name": owner },
    })
}

pub fn format_fans(count: u64) -> String {
    let noun = if count == 1 { "fan" } else { "fans" };
    let label = super::artist::format_fans(count);
    format!("{} {noun}", label.trim_end_matches(" fans"))
}

pub fn meta_line(handle: Option<&str>, fan_count: Option<u64>) -> String {
    let mut parts = Vec::new();
    if let Some(handle) = handle.filter(|handle| !handle.is_empty()) {
        parts.push(format!("@{handle}"));
    }
    if let Some(count) = fan_count {
        parts.push(format_fans(count));
    }
    parts.join(" \u{b7} ")
}

pub struct ProfileView {
    state: LoadState<ProfileData>,
    playlists_row: Option<Entity<CardRow>>,
    player: Entity<Player>,
    _task: Option<Task<()>>,
    _subscription: Option<Subscription>,
}

impl EventEmitter<ViewSelected> for ProfileView {}

impl ProfileView {
    pub fn new(player: Entity<Player>, cx: &mut Context<Self>) -> Self {
        let user_id = cx.try_global::<CurrentUser>().and_then(|user| user.0);
        let task = request(
            cx,
            move |client| async move {
                let user_id = match user_id {
                    Some(user_id) => user_id,
                    None => api::session_user_id(client.clone())
                        .await
                        .ok_or_else(|| PageError::from("Not signed in".to_string()))?,
                };
                api::profile(client, user_id).await
            },
            |this, result, cx| this.apply(result, cx),
        );
        Self {
            state: LoadState::Loading,
            playlists_row: None,
            player,
            _task: Some(task),
            _subscription: None,
        }
    }

    fn apply(&mut self, result: Result<Value, PageError>, cx: &mut Context<Self>) {
        match result {
            Err(error) => self.state = LoadState::Failed(error),
            Ok(profile) => {
                let name = profile.text("name").unwrap_or_default().to_string();
                let playlists = parse_playlists(&profile);
                let hero = pick_hero_file(profile.list("pictureFiles")).and_then(|file| {
                    let href = file.text("href")?;
                    let aspect = match (file.count("width"), file.count("height")) {
                        (Some(width), Some(height)) if height > 0 => width as f32 / height as f32,
                        _ => 16. / 9.,
                    };
                    Some((SharedString::from(href.to_string()), aspect))
                });
                let links = profile.list("externalLinks");
                let socials = SOCIAL_TYPES
                    .iter()
                    .filter_map(|(link_type, label)| {
                        let href = links
                            .iter()
                            .find(|link| link.text("linkType") == Some(link_type))?
                            .text("href")?;
                        Some((*link_type, *label, href.to_string()))
                    })
                    .collect();
                if !playlists.is_empty() {
                    let spec = RowSpec {
                        title: "Public playlists".to_string(),
                        header: None,
                        section_type: None,
                        items: playlists
                            .iter()
                            .map(|playlist| playlist_card_item(playlist, &name))
                            .collect(),
                        view_all: Some(AppView::ProfilePlaylists {
                            playlists: playlists.clone(),
                            profile_name: name.clone(),
                        }),
                        artist_id: None,
                        is_inset: true,
                        has_play_buttons: false,
                    };
                    let player = self.player.clone();
                    let row = cx.new(|_| CardRow::new("profile-playlists", spec, player));
                    self._subscription =
                        Some(cx.subscribe(&row, |_, _, event: &ViewSelected, cx| {
                            cx.emit(ViewSelected(event.0.clone()))
                        }));
                    self.playlists_row = Some(row);
                }
                self.state = LoadState::Ready(ProfileData {
                    name,
                    handle: profile.text("handle").map(str::to_string),
                    bio: profile.text("bio").map(parse_bio).unwrap_or_default(),
                    fan_count: profile.count("fanCount"),
                    artist_id: profile.count("artistId"),
                    hero,
                    socials,
                });
            }
        }
        cx.notify();
    }
}

fn render_skeleton(theme: &DerivedTheme) -> Div {
    page_root(theme).child(
        div().h(px(HERO_HEIGHT)).flex().items_end().child(
            page_container().px_8().pb_6().child(
                div()
                    .flex()
                    .flex_col()
                    .gap_4()
                    .child(pulse(
                        div()
                            .w(px(360.))
                            .h(px(56.))
                            .rounded(px(4.))
                            .bg(theme.bg_surface_hover),
                    ))
                    .child(pulse(
                        div()
                            .w(px(180.))
                            .h(px(16.))
                            .rounded(px(4.))
                            .bg(theme.bg_surface_hover),
                    )),
            ),
        ),
    )
}

impl Render for ProfileView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        match &self.state {
            LoadState::Loading => render_skeleton(&theme).into_any_element(),
            LoadState::Failed(error) if error.is_not_found() => page_root(&theme)
                .h_full()
                .child(render_not_found_content(
                    &theme,
                    cx.listener(|_, _, _, cx| cx.emit(ViewSelected(AppView::Home))),
                ))
                .into_any_element(),
            LoadState::Failed(error) => {
                let message = error.message.clone();
                page_root(&theme)
                    .h_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .items_center()
                            .gap_4()
                            .px_8()
                            .text_center()
                            .child(
                                svg()
                                    .path("icons/user.svg")
                                    .size(px(48.))
                                    .text_color(theme.text_disabled),
                            )
                            .child(
                                div()
                                    .text_size(px(18.))
                                    .font_weight(TypeRole::TitleMedium.emphasized_weight())
                                    .text_color(theme.text_primary)
                                    .child("Couldn't load profile"),
                            )
                            .child(
                                div()
                                    .max_w(px(448.))
                                    .text_size(px(14.))
                                    .text_color(theme.text_muted)
                                    .child(message),
                            )
                            .child(render_go_back(&theme, cx)),
                    )
                    .into_any_element()
            }
            LoadState::Ready(data) => {
                let hero = self.render_hero(data, &theme, cx);
                page_root(&theme)
                    .child(hero)
                    .child(
                        page_container()
                            .children(self.playlists_row.clone())
                            .children(self.render_socials(data, &theme)),
                    )
                    .into_any_element()
            }
        }
    }
}

mod hero;
#[cfg(test)]
mod tests;
