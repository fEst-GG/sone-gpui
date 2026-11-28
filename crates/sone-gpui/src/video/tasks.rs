use std::sync::Arc;
use std::time::Duration;

use gpui_kit::*;
use serde_json::Value;
use tidal_client::tidal_api::TidalTrack;
use tokio::sync::oneshot;

use super::frames::FrameSlot;
use super::stream::{describe_start_failure, UNAVAILABLE_MESSAGE};
use super::VideoPlayer;
use crate::backend::AppState;
use crate::pages::item::magazine_data;

const POSITION_POLL_INTERVAL: Duration = Duration::from_millis(500);

impl VideoPlayer {
    pub fn open_item(item: &Value, cx: &mut App) {
        if let Ok(video) = serde_json::from_value::<TidalTrack>(item.clone()) {
            return Self::open_global(video, cx);
        }
        let Some(video_id) = magazine_data(item)
            .get("artifactId")
            .and_then(Value::as_str)
            .and_then(|id| id.parse::<u64>().ok())
        else {
            log::warn!("[video] a page item names no video");
            return;
        };
        let state = AppState::global(cx);
        let client = state.tidal_client.clone();
        let request = state.spawn(async move { client.get_video(video_id).await });
        Self::global(cx).update(cx, |this, cx| {
            this.lookup_task = Some(cx.spawn(async move |this, cx| {
                let video = request
                    .await
                    .ok()
                    .and_then(Result::ok)
                    .and_then(|video| serde_json::to_value(video).ok())
                    .and_then(|value| serde_json::from_value::<TidalTrack>(value).ok());
                match video {
                    Some(video) => {
                        this.update(cx, |this, cx| this.open(video, cx)).ok();
                    }
                    None => log::warn!("[video] video {video_id} could not be loaded"),
                }
            }));
        });
    }

    pub(super) fn poll_position(&self, cx: &mut Context<Self>) -> Task<()> {
        cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(POSITION_POLL_INTERVAL).await;
            let Ok(generation) = this.read_with(cx, |this, _| {
                this.is_playing().then_some(this.position_generation)
            }) else {
                break;
            };
            let Some(generation) = generation else {
                continue;
            };
            let (reply, position) = oneshot::channel();
            cx.read_global(|state: &AppState, _| state.audio_commands.query_position(reply));
            if let Ok(Ok(position_secs)) = position.await {
                this.update(cx, |this, cx| {
                    let session = this.session.as_mut();
                    if let Some(session) =
                        session.filter(|_| this.position_generation == generation)
                    {
                        session.apply_position(position_secs);
                        cx.notify();
                    }
                })
                .ok();
            }
        })
    }
}

pub(super) async fn start_playback(
    this: &WeakEntity<VideoPlayer>,
    uri: String,
    slot: Arc<FrameSlot>,
    cx: &mut AsyncApp,
) -> Result<(), String> {
    let (reply, start_result) = oneshot::channel();
    this.update(cx, |this, cx| {
        if let Some(session) = this.session.as_mut() {
            session.mark_requested();
        }
        AppState::global(cx)
            .audio_commands
            .play_video(uri, slot, reply);
    })
    .map_err(|_| UNAVAILABLE_MESSAGE.to_string())?;
    match start_result.await {
        Ok(Ok(())) => Ok(()),
        Ok(Err(message)) => Err(describe_start_failure(&message).to_string()),
        Err(_) => Err(UNAVAILABLE_MESSAGE.to_string()),
    }
}
