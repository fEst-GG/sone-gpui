use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use futures_util::stream::{FuturesUnordered, StreamExt};

use super::{Lyrics, LyricsProvider, LyricsQuality, LyricsSources, TrackQuery};

pub(super) const CACHE_TTL: Duration = Duration::from_secs(2 * 60 * 60);

type CacheKey = (u64, u8);

#[derive(Debug, Clone, PartialEq)]
pub struct LyricsOutcome {
    pub lyrics: Lyrics,
    pub is_complete: bool,
}

pub struct LyricsChain {
    providers: Vec<Arc<dyn LyricsProvider>>,
    cache: Mutex<HashMap<CacheKey, (Instant, Lyrics)>>,
}

impl LyricsChain {
    pub fn new(providers: Vec<Arc<dyn LyricsProvider>>) -> Self {
        Self {
            providers,
            cache: Mutex::new(HashMap::new()),
        }
    }

    pub fn read_cached(&self, track_id: u64, sources: LyricsSources) -> Option<Lyrics> {
        self.get(track_id, sources, Instant::now())
    }

    pub fn clear_cache(&self) {
        self.lock().clear();
    }

    pub async fn fetch(
        &self,
        query: &TrackQuery,
        sources: LyricsSources,
        mut on_update: impl FnMut(&Lyrics),
    ) -> LyricsOutcome {
        if let Some(lyrics) = self.read_cached(query.track_id, sources) {
            if !lyrics.is_empty() {
                on_update(&lyrics);
            }
            return LyricsOutcome {
                lyrics,
                is_complete: true,
            };
        }
        let mut pending: FuturesUnordered<_> = self
            .providers
            .iter()
            .filter(|provider| sources.allows(provider.group()))
            .map(|provider| async move { (provider, provider.fetch(query).await) })
            .collect();
        let mut best = Lyrics::default();
        let mut has_failed = false;
        while let Some((provider, answer)) = pending.next().await {
            let answer = match answer {
                Ok(answer) => answer,
                Err(error) => {
                    log::warn!("[lyrics] {} failed: {error}", provider.name());
                    has_failed = true;
                    continue;
                }
            };
            let Some(mut lyrics) = answer.filter(|lyrics| lyrics.quality() > best.quality()) else {
                continue;
            };
            lyrics.group = provider.group();
            on_update(&lyrics);
            best = lyrics;
            if best.quality() == Some(LyricsQuality::Word) {
                break;
            }
        }
        let is_complete = !has_failed || best.quality() == Some(LyricsQuality::Word);
        if is_complete {
            self.insert(query.track_id, sources, best.clone(), Instant::now());
        }
        LyricsOutcome {
            lyrics: best,
            is_complete,
        }
    }

    pub(super) fn lock(&self) -> std::sync::MutexGuard<'_, HashMap<CacheKey, (Instant, Lyrics)>> {
        self.cache.lock().unwrap_or_else(|error| error.into_inner())
    }

    pub(super) fn get(
        &self,
        track_id: u64,
        sources: LyricsSources,
        now: Instant,
    ) -> Option<Lyrics> {
        let cache = self.lock();
        let (stored_at, lyrics) = cache.get(&(track_id, sources.mask()))?;
        (now.saturating_duration_since(*stored_at) < CACHE_TTL).then(|| lyrics.clone())
    }

    pub(super) fn insert(
        &self,
        track_id: u64,
        sources: LyricsSources,
        lyrics: Lyrics,
        now: Instant,
    ) {
        let mut cache = self.lock();
        cache.retain(|_, (stored_at, _)| now.saturating_duration_since(*stored_at) < CACHE_TTL);
        cache.insert((track_id, sources.mask()), (now, lyrics));
    }
}
