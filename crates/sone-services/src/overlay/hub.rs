use std::sync::{Mutex, MutexGuard};

use serde::{Deserialize, Serialize};
use tokio::sync::broadcast;

const UPDATE_BACKLOG: usize = 16;

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OverlayTrack {
    pub title: String,
    pub artist: String,
    pub album: Option<String>,
    pub cover_url: Option<String>,
    pub is_playing: bool,
    pub position_seconds: f64,
    pub duration_seconds: f64,
    pub quality: String,
}

#[derive(Debug, Clone)]
pub(super) enum Update {
    State(String),
    Theme,
}

pub struct OverlayHub {
    track: Mutex<Option<OverlayTrack>>,
    theme_css: Mutex<String>,
    updates: broadcast::Sender<Update>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

impl OverlayHub {
    pub fn new() -> Self {
        Self {
            track: Mutex::new(None),
            theme_css: Mutex::new(String::new()),
            updates: broadcast::channel(UPDATE_BACKLOG).0,
        }
    }

    pub fn set_track(&self, track: Option<OverlayTrack>) {
        let mut current = lock(&self.track);
        if *current == track {
            return;
        }
        *current = track;
        let json = Self::format_state(current.as_ref());
        let _ = self.updates.send(Update::State(json));
    }

    pub fn set_theme_css(&self, css: String) {
        let mut current = lock(&self.theme_css);
        if *current == css {
            return;
        }
        *current = css;
        let _ = self.updates.send(Update::Theme);
    }

    pub(super) fn state_json(&self) -> String {
        Self::format_state(lock(&self.track).as_ref())
    }

    pub(super) fn theme_css(&self) -> String {
        lock(&self.theme_css).clone()
    }

    pub(super) fn subscribe(&self) -> broadcast::Receiver<Update> {
        self.updates.subscribe()
    }

    fn format_state(track: Option<&OverlayTrack>) -> String {
        serde_json::to_string(&track.cloned().unwrap_or_default()).unwrap_or_else(|_| "{}".into())
    }
}

impl Default for OverlayHub {
    fn default() -> Self {
        Self::new()
    }
}
