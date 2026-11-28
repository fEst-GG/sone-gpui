use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use super::{Lyrics, LyricsError, LyricsProvider, TrackQuery};

pub(super) const CACHE_TTL: Duration = Duration::from_secs(2 * 60 * 60);

type CacheKey = (u64, bool);

pub struct LyricsChain {
    primary: Arc<dyn LyricsProvider>,
    extras: Vec<Arc<dyn LyricsProvider>>,
    cache: Mutex<HashMap<CacheKey, (Instant, Lyrics)>>,
}

impl LyricsChain {
    pub fn new(primary: Arc<dyn LyricsProvider>, extras: Vec<Arc<dyn LyricsProvider>>) -> Self {
        Self {
            primary,
            extras,
            cache: Mutex::new(HashMap::new()),
        }
    }

    pub fn read_cached(&self, track_id: u64, uses_extras: bool) -> Option<Lyrics> {
        self.get(track_id, uses_extras, Instant::now())
    }

    pub fn clear_cache(&self) {
        self.lock().clear();
    }

    pub async fn fetch(
        &self,
        query: &TrackQuery,
        uses_extras: bool,
    ) -> Result<Lyrics, LyricsError> {
        let extras: &[Arc<dyn LyricsProvider>] = match uses_extras {
            true => &self.extras,
            false => &[],
        };
        let mut best: Option<Lyrics> = None;
        let mut last_error = None;
        for provider in std::iter::once(&self.primary).chain(extras) {
            match provider.fetch(query).await {
                Ok(Some(lyrics)) if lyrics.is_synced() => {
                    best = Some(lyrics);
                    break;
                }
                Ok(Some(lyrics)) if best.is_none() && !lyrics.is_empty() => best = Some(lyrics),
                Ok(_) => {}
                Err(error) => {
                    log::warn!("[lyrics] {} failed: {error}", provider.name());
                    last_error = Some(error);
                }
            }
        }
        match (best, last_error) {
            (Some(lyrics), _) => {
                self.insert(query.track_id, uses_extras, lyrics.clone(), Instant::now());
                Ok(lyrics)
            }
            (None, Some(error)) => Err(error),
            (None, None) => {
                let lyrics = Lyrics::default();
                self.insert(query.track_id, uses_extras, lyrics.clone(), Instant::now());
                Ok(lyrics)
            }
        }
    }

    pub(super) fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<CacheKey, (Instant, Lyrics)>> {
        self.cache.lock().unwrap_or_else(|error| error.into_inner())
    }

    pub(super) fn get(&self, track_id: u64, uses_extras: bool, now: Instant) -> Option<Lyrics> {
        let cache = self.lock();
        let (stored_at, lyrics) = cache.get(&(track_id, uses_extras))?;
        (now.saturating_duration_since(*stored_at) < CACHE_TTL).then(|| lyrics.clone())
    }

    pub(super) fn insert(&self, track_id: u64, uses_extras: bool, lyrics: Lyrics, now: Instant) {
        let mut cache = self.lock();
        cache.retain(|_, (stored_at, _)| now.saturating_duration_since(*stored_at) < CACHE_TTL);
        cache.insert((track_id, uses_extras), (now, lyrics));
    }
}
