use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use serde_json::Value;

use super::api;
use super::item;
use super::json::JsonExt;
use super::load_error::render_load_error;
use super::loading::{request, Client, CurrentUser, LoadState, PageError};
use super::page::{render_page_container, render_page_root, render_titled_page};
use super::play::{play_media, MediaTarget};
use crate::appearance::{render_tracked_text, DerivedTheme, TypeRole};
use crate::artwork::{ImageKind, TidalImage};
use crate::empty_state::EmptyState;
use crate::library::track_list::render_ai_badge;
use crate::media_row::{MediaRow, RowStyle};
use crate::menu::MenuHost;
use crate::navigation::{FeedUnseen, ViewSelected};
use crate::playback::Player;
use crate::window_layout::AdaptiveLayout;

mod model;
mod more_button;
mod targets;

use self::model::{
    current_month_index, feed_subtitle, group_by_period, parse_feed, FeedEntry, FeedGroup,
};
use self::more_button::{open_row_menu, render_row_more_button};
use self::targets::{build_entry_menu_target, resolve_entry_view};

async fn resolve_user_id(client: &Client, user_id: Option<u64>) -> Result<u64, PageError> {
    match user_id {
        Some(user_id) => Ok(user_id),
        None => api::fetch_session_user_id(client.clone())
            .await
            .ok_or_else(|| PageError::from("Not signed in".to_string())),
    }
}

pub struct FeedView {
    player: Entity<Player>,
    state: LoadState<Vec<FeedGroup>>,
    seen_result: Option<Result<(), PageError>>,
    menu_row: Option<usize>,
    _tasks: Vec<Task<()>>,
    _menu_host: Subscription,
}

impl EventEmitter<ViewSelected> for FeedView {}

impl FeedView {
    pub fn new(player: Entity<Player>, cx: &mut Context<Self>) -> Self {
        let feed_task = Self::request_feed(cx);
        let user_id = cx.try_global::<CurrentUser>().and_then(|user| user.0);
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
            menu_row: None,
            _tasks: vec![feed_task, seen_task],
            _menu_host: cx.observe(&MenuHost::global(cx), |this, host, cx| {
                if !host.read(cx).is_open() {
                    this.menu_row = None;
                }
                cx.notify();
            }),
        }
    }

    fn request_feed(cx: &mut Context<Self>) -> Task<()> {
        let user_id = cx.try_global::<CurrentUser>().and_then(|user| user.0);
        request(
            cx,
            move |client| async move {
                api::fetch_feed(client.clone(), resolve_user_id(&client, user_id).await?).await
            },
            |this, result, cx| this.apply(result, cx),
        )
    }

    fn retry(&mut self, cx: &mut Context<Self>) {
        self.state = LoadState::Loading;
        self._tasks.push(Self::request_feed(cx));
        cx.notify();
    }

    #[cfg(test)]
    pub fn has_finished_marking_seen(&self) -> bool {
        self.seen_result.is_some()
    }

    #[cfg(test)]
    pub fn has_finished_loading(&self) -> bool {
        !matches!(self.state, LoadState::Loading)
    }

    fn apply(&mut self, result: Result<Value, PageError>, cx: &mut Context<Self>) {
        self.state = LoadState::from_result(
            result.map(|feed| group_by_period(parse_feed(&feed), current_month_index())),
        );
        cx.notify();
    }

    fn open(&mut self, entry: &FeedEntry, cx: &mut Context<Self>) {
        if let Some(view) = resolve_entry_view(entry) {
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
        let open_entry = entry.clone();
        let play_entry = entry.clone();
        let subtitle = feed_subtitle(entry);
        let menu = build_entry_menu_target(entry);
        let is_menu_open = self.menu_row == Some(key) && MenuHost::global(cx).read(cx).is_open();
        let image =
            TidalImage::new(item::image(&entry.item, 160), ImageKind::Album).rounded(px(6.));
        let view = cx.entity();
        let row = MediaRow::new(
            ("feed-row", key),
            RowStyle::Feed,
            image.into_any_element(),
            item::title(&entry.item),
        )
        .hover_group(group.clone())
        .selector(format!("feed-row-{key}"))
        .cover_selector(format!("feed-cover-{key}"))
        .with_inert(is_inert)
        .when(entry.item.flag("ai") == Some(true), |this| {
            this.badge(render_ai_badge(theme))
        })
        .when(!subtitle.is_empty(), |this| this.subtitle(subtitle))
        .when(!is_inert, |this| {
            this.on_play(move |_, cx| {
                view.update(cx, |this, cx| this.play(&play_entry, cx));
            })
            .on_click(cx.listener(move |this, _, _, cx| this.open(&open_entry, cx)))
        })
        .when_some(menu.clone(), |this, target| {
            this.on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, event: &MouseDownEvent, window, cx| {
                    open_row_menu(this, key, target.clone(), event.position, window, cx);
                }),
            )
        });
        row.when_some(menu, |this, target| {
            this.child(render_row_more_button(
                key,
                group,
                is_menu_open,
                target,
                theme,
                cx,
            ))
        })
        .into_any_element()
    }
}

impl Render for FeedView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = *DerivedTheme::global(cx);
        let title = match AdaptiveLayout::global(cx)
            .read(cx)
            .class()
            .uses_mobile_shell()
        {
            true => "Updates",
            false => "Feed",
        };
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
                            .debug_selector(|| "feed-group-label".into())
                            .mb_3()
                            .text_size(px(14.))
                            .line_height(px(20.))
                            .font_weight(TypeRole::LabelLarge.emphasized_weight())
                            .text_color(theme.text_secondary)
                            .child(group.label),
                    )
                    .child(div().flex().flex_col().gap_1().children(rows))
                    .into_any_element(),
            );
        }
        let is_failed = matches!(self.state, LoadState::Failed(_));
        let body = match &self.state {
            LoadState::Failed(error) => render_load_error(
                "Couldn't load Feed",
                &error.message,
                "retry",
                None,
                cx,
                |this, cx| this.retry(cx),
            )
            .fill()
            .into_any_element(),
            LoadState::Ready(groups) if groups.is_empty() => {
                EmptyState::new("Nothing here yet").into_any_element()
            }
            _ => div()
                .flex()
                .flex_col()
                .gap_8()
                .children(sections)
                .into_any_element(),
        };
        render_titled_page(
            render_page_root(&theme),
            render_page_container().px_8().py_10(),
            div()
                .mb_10()
                .font_weight(TypeRole::HeadlineLarge.emphasized_weight())
                .text_color(theme.text_primary)
                .debug_selector(move || format!("feed-title-{title}"))
                .child(render_tracked_text(title, 32., -0.025)),
            body,
            is_failed,
        )
    }
}

#[cfg(test)]
mod tests;
