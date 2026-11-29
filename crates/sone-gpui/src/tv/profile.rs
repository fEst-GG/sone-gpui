use std::rc::Rc;

use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use serde_json::Value;

use super::button::render_load_failure;
use super::card_row::{CardRow, EDGE_PADDING_PX};
use super::focus::FocusRing;
use super::page::{render_empty_line, render_page_title};
use super::TvRequest;
use crate::appearance::DerivedTheme;
use crate::pages::api;
use crate::pages::feed::resolve_user_id;
use crate::pages::json::JsonExt;
use crate::pages::loading::{request, LoadState, PageError};
use crate::pages::profile::{build_playlist_card_item, format_meta_line, parse_playlists};
use crate::pages::CurrentUser;
use crate::playback::Player;

const PLAYLISTS_TITLE: &str = "Public playlists";

struct ProfileContent {
    name: SharedString,
    meta_line: SharedString,
    playlists: Option<CardRow>,
}

pub struct TvProfile {
    player: Entity<Player>,
    ring: FocusRing,
    scroll: ScrollHandle,
    state: LoadState<ProfileContent>,
    _task: Option<Task<()>>,
}

impl EventEmitter<TvRequest> for TvProfile {}

impl TvProfile {
    pub fn new(player: Entity<Player>, ring: FocusRing, cx: &mut Context<Self>) -> Self {
        let mut profile = Self {
            player,
            ring,
            scroll: ScrollHandle::new(),
            state: LoadState::Loading,
            _task: None,
        };
        profile.load(cx);
        profile
    }

    fn load(&mut self, cx: &mut Context<Self>) {
        self.state = LoadState::Loading;
        let user_id = cx.try_global::<CurrentUser>().and_then(|user| user.0);
        self._task = Some(request(
            cx,
            move |client| async move {
                api::fetch_profile(client.clone(), resolve_user_id(&client, user_id).await?).await
            },
            |this, result, cx| this.apply(result, cx),
        ));
        cx.notify();
    }

    pub(super) fn apply(&mut self, result: Result<Value, PageError>, cx: &mut Context<Self>) {
        self.state = LoadState::from_result(result.map(|profile| {
            let name = profile.text("name").unwrap_or_default().to_string();
            let items = parse_playlists(&profile)
                .iter()
                .map(|playlist| build_playlist_card_item(playlist, &name))
                .collect();
            ProfileContent {
                meta_line: format_meta_line(profile.text("handle"), profile.count("fanCount"))
                    .into(),
                playlists: CardRow::new(PLAYLISTS_TITLE, None, items, true, cx),
                name: name.into(),
            }
        }));
        if let LoadState::Failed(error) = &self.state {
            log::warn!("[tv] profile failed to load: {}", error.message);
        }
        cx.notify();
    }
}

impl Render for TvProfile {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        let entity = cx.entity().downgrade();
        let body = match &self.state {
            LoadState::Loading => div(),
            LoadState::Failed(error) => {
                render_load_failure(&self.ring, &error.message, &theme, move |cx| {
                    entity.update(cx, |profile, cx| profile.load(cx)).ok();
                })
            }
            LoadState::Ready(content) => {
                let playlists = content.playlists.as_ref().map(|row| {
                    let on_press = Rc::new(move |index, cx: &mut App| {
                        entity
                            .update(cx, |profile, cx| {
                                if let LoadState::Ready(ProfileContent {
                                    playlists: Some(row),
                                    ..
                                }) = &profile.state
                                {
                                    row.activate(index, &profile.player, cx);
                                }
                            })
                            .ok();
                    });
                    row.render(
                        &self.ring,
                        "tv-profile-playlists",
                        &self.scroll,
                        true,
                        on_press,
                        &theme,
                    )
                });
                div()
                    .flex()
                    .flex_col()
                    .gap(px(32.))
                    .child(render_page_title(content.name.clone()))
                    .child(
                        div()
                            .px(px(EDGE_PADDING_PX))
                            .text_size(px(20.))
                            .text_color(theme.text_muted)
                            .child(content.meta_line.clone()),
                    )
                    .when(playlists.is_none(), |this| {
                        this.child(render_empty_line(&theme))
                    })
                    .children(playlists)
            }
        };
        div()
            .id("tv-profile")
            .size_full()
            .overflow_y_scroll()
            .track_scroll(&self.scroll)
            .py(px(EDGE_PADDING_PX))
            .child(body)
    }
}
