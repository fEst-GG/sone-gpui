use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use serde_json::Value;

use super::api;
use super::item;
use super::json::JsonExt;
use super::loading::{request, Client, CurrentUser, LoadState, PageError};
use super::page::{page_container, page_root, render_empty, render_error};
use super::play::{play_media, MediaTarget};
use crate::appearance::{render_tracked_text, DerivedTheme, TypeRole};
use crate::artwork::{ImageKind, TidalImage};
use crate::library::track_list::render_ai_badge;
use crate::navigation::{AppView, FeedUnseen, MixInfo, ViewSelected};
use crate::playback::Player;

mod model;

use self::model::{
    current_month_index, feed_subtitle, group_by_period, parse_feed, FeedEntry, FeedGroup,
};

async fn resolve_user_id(client: &Client, user_id: Option<u64>) -> Result<u64, PageError> {
    match user_id {
        Some(user_id) => Ok(user_id),
        None => api::session_user_id(client.clone())
            .await
            .ok_or_else(|| PageError::from("Not signed in".to_string())),
    }
}

pub struct FeedView {
    player: Entity<Player>,
    state: LoadState<Vec<FeedGroup>>,
    seen_result: Option<Result<(), PageError>>,
    _tasks: Vec<Task<()>>,
}

impl EventEmitter<ViewSelected> for FeedView {}

impl FeedView {
    pub fn new(player: Entity<Player>, cx: &mut Context<Self>) -> Self {
        let user_id = cx.try_global::<CurrentUser>().and_then(|user| user.0);
        let feed_task = request(
            cx,
            move |client| async move {
                api::feed(client.clone(), resolve_user_id(&client, user_id).await?).await
            },
            |this, result, cx| this.apply(result, cx),
        );
        let seen_task = request(
            cx,
            move |client| async move {
                api::mark_feed_seen(client.clone(), resolve_user_id(&client, user_id).await?).await
            },
            |this, result, cx| {
                if let Err(error) = &result {
                    log::warn!("[feed] marking the feed seen failed: {}", error.message);
                }
                if result.is_ok() {
                    FeedUnseen::global(cx).update(cx, |feed_unseen, cx| feed_unseen.mark_seen(cx));
                }
                this.seen_result = Some(result.map(|_| ()));
                cx.notify();
            },
        );
        Self {
            player,
            state: LoadState::Loading,
            seen_result: None,
            _tasks: vec![feed_task, seen_task],
        }
    }

    #[cfg(test)]
    pub fn has_finished_marking_seen(&self) -> bool {
        self.seen_result.is_some()
    }

    fn apply(&mut self, result: Result<Value, PageError>, cx: &mut Context<Self>) {
        self.state = LoadState::from_result(
            result.map(|feed| group_by_period(parse_feed(&feed), current_month_index())),
        );
        cx.notify();
    }

    fn open(&mut self, entry: &FeedEntry, cx: &mut Context<Self>) {
        let title = item::title(&entry.item);
        let view = match entry.kind.as_str() {
            "mix" => Some(AppView::Mix {
                mix_id: item::id_text(&entry.item),
                info: Some(MixInfo {
                    title,
                    image: item::image(&entry.item, 160).map(|url| url.to_string()),
                    subtitle: Some(feed_subtitle(entry)).filter(|text| !text.is_empty()),
                    mix_type: entry.item.text("mixType").map(str::to_string),
                    ..Default::default()
                }),
            }),
            "album" => entry
                .item
                .count("id")
                .map(|album_id| AppView::Album { album_id, title }),
            _ => None,
        };
        if let Some(view) = view {
            cx.emit(ViewSelected(view));
        }
    }

    fn play(&mut self, entry: &FeedEntry, cx: &mut Context<Self>) {
        let name = item::title(&entry.item);
        let target = match entry.kind.as_str() {
            "mix" => MediaTarget::Mix(item::id_text(&entry.item)),
            "album" => match entry.item.count("id") {
                Some(id) => MediaTarget::Album(id),
                None => return,
            },
            _ => return,
        };
        play_media(target, name, self.player.clone(), cx);
    }

    fn render_row(
        &self,
        key: usize,
        entry: &FeedEntry,
        theme: &DerivedTheme,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let is_inert = entry.kind == "unknown";
        let group = SharedString::from(format!("feed-row-{key}"));
        let hover_bg = theme.bg_surface_hover;
        let open_entry = entry.clone();
        let play_entry = entry.clone();
        let subtitle = feed_subtitle(entry);
        div()
            .id(("feed-row", key))
            .group(group.clone())
            .flex()
            .items_center()
            .gap_4()
            .px_2()
            .py_2()
            .rounded_md()
            .when(!is_inert, |this| {
                this.cursor_pointer()
                    .hover(move |style| style.bg(hover_bg))
                    .on_click(cx.listener(move |this, _, _, cx| this.open(&open_entry, cx)))
            })
            .child(
                div()
                    .relative()
                    .size(px(56.))
                    .flex_shrink_0()
                    .rounded_md()
                    .overflow_hidden()
                    .bg(theme.bg_surface_hover)
                    .shadow_sm()
                    .child(
                        TidalImage::new(item::image(&entry.item, 160), ImageKind::Album)
                            .rounded(px(6.)),
                    )
                    .when(!is_inert, |this| {
                        this.child(
                            div()
                                .id(("feed-play", key))
                                .absolute()
                                .inset_0()
                                .flex()
                                .items_center()
                                .justify_center()
                                .bg(rgba(0x0000004d))
                                .invisible()
                                .group_hover(group, |style| style.visible())
                                .child(
                                    svg()
                                        .path("icons/play-filled.svg")
                                        .size(px(20.))
                                        .text_color(rgb(0xffffff)),
                                )
                                .on_click(cx.listener(move |this, _, _, cx| {
                                    cx.stop_propagation();
                                    this.play(&play_entry, cx);
                                })),
                        )
                    }),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .min_w_0()
                            .child(
                                div()
                                    .min_w_0()
                                    .text_size(px(14.))
                                    .line_height(px(20.))
                                    .font_weight(TypeRole::TitleSmall.emphasized_weight())
                                    .text_color(theme.text_primary)
                                    .truncate()
                                    .child(item::title(&entry.item)),
                            )
                            .when(entry.item.flag("ai") == Some(true), |this| {
                                this.child(render_ai_badge(theme))
                            }),
                    )
                    .when(!subtitle.is_empty(), |this| {
                        this.child(
                            div()
                                .text_size(px(14.))
                                .line_height(px(20.))
                                .text_color(theme.text_secondary)
                                .truncate()
                                .child(subtitle),
                        )
                    }),
            )
            .into_any_element()
    }
}

impl Render for FeedView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        let groups = match &self.state {
            LoadState::Loading => Vec::new(),
            LoadState::Failed(_) => Vec::new(),
            LoadState::Ready(groups) => groups.clone(),
        };
        let mut key = 0;
        let mut sections = Vec::new();
        for group in &groups {
            let rows: Vec<AnyElement> = group
                .entries
                .iter()
                .map(|entry| {
                    key += 1;
                    self.render_row(key, entry, &theme, cx)
                })
                .collect();
            sections.push(
                div()
                    .child(
                        div()
                            .mb_3()
                            .text_size(px(14.))
                            .font_weight(TypeRole::LabelLarge.emphasized_weight())
                            .text_color(theme.text_secondary)
                            .child(group.label),
                    )
                    .child(div().flex().flex_col().gap_1().children(rows))
                    .into_any_element(),
            );
        }
        let body = match &self.state {
            LoadState::Failed(error) => {
                render_error(&theme, "Failed to load content", &error.message).into_any_element()
            }
            LoadState::Ready(groups) if groups.is_empty() => {
                render_empty(&theme, "Nothing here yet").into_any_element()
            }
            _ => div()
                .flex()
                .flex_col()
                .gap_8()
                .children(sections)
                .into_any_element(),
        };
        page_root(&theme).child(
            page_container().px_8().py_10().child(
                div()
                    .child(
                        div()
                            .mb_10()
                            .font_weight(TypeRole::HeadlineLarge.emphasized_weight())
                            .text_color(theme.text_primary)
                            .child(render_tracked_text("Feed", 32., -0.025)),
                    )
                    .child(body),
            ),
        )
    }
}
