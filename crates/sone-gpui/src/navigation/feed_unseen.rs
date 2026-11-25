use gpui_kit::*;

use crate::backend::AppState;

struct GlobalFeedUnseen(Entity<FeedUnseen>);

impl Global for GlobalFeedUnseen {}

#[derive(Default)]
pub struct FeedUnseen {
    count: u32,
    _load_task: Option<Task<()>>,
}

impl FeedUnseen {
    pub fn global(cx: &mut App) -> Entity<Self> {
        if let Some(global) = cx.try_global::<GlobalFeedUnseen>() {
            return global.0.clone();
        }
        let feed_unseen = cx.new(|_| Self::default());
        cx.set_global(GlobalFeedUnseen(feed_unseen.clone()));
        feed_unseen
    }

    pub fn has_unseen(&self) -> bool {
        self.count > 0
    }

    #[cfg(test)]
    pub fn set_count(&mut self, count: u32, cx: &mut Context<Self>) {
        self.count = count;
        cx.notify();
    }

    pub fn mark_seen(&mut self, cx: &mut Context<Self>) {
        self.count = 0;
        cx.notify();
    }

    pub fn reset(&mut self, cx: &mut Context<Self>) {
        self.count = 0;
        self._load_task = None;
        cx.notify();
    }

    pub fn load(&mut self, user_id: u64, cx: &mut Context<Self>) {
        let client = AppState::global(cx).tidal_client.clone();
        let response = AppState::global(cx).spawn(async move { client.fetch_feed(user_id).await });
        self._load_task = Some(cx.spawn(async move |this, cx| {
            let Ok(Ok(feed)) = response.await else {
                return;
            };
            this.update(cx, |this, cx| {
                this.count = feed.unseen_count();
                cx.notify();
            })
            .ok();
        }));
    }
}
