pub mod embedded_lastfm;
pub mod embedded_librefm;
pub mod lastfm;
pub mod librefm;
pub mod listenbrainz;
mod musicbrainz;
mod queue;
#[cfg(test)]
mod tests;

use std::collections::{HashMap, HashSet};
use std::future::Future;
use std::path::Path;
use std::sync::{Arc, Mutex as StdMutex};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use tokio::sync::{Mutex, RwLock};

use sone_core::crypto::Crypto;

// ---------------------------------------------------------------------------
// Data types
// ---------------------------------------------------------------------------

#[derive(Serialize, Deserialize, Clone, Debug)]
pub struct ScrobbleTrack {
    pub artist: String,
    pub track: String,
    #[serde(default)]
    pub album: Option<String>,
    #[serde(default)]
    pub album_artist: Option<String>,
    pub duration_secs: u32,
    #[serde(default)]
    pub track_number: Option<u32>,
    pub timestamp: i64,
    pub chosen_by_user: bool,
    #[serde(default)]
    pub isrc: Option<String>,
    #[serde(default)]
    pub track_id: Option<u64>,
    #[serde(default)]
    pub recording_mbid: Option<String>,
    /// Single primary artist for Audioscrobbler providers (Last.fm/Libre.fm).
    /// Empty for pre-upgrade queued entries — providers fall back to `artist`.
    #[serde(default)]
    pub artist_primary: String,
    /// MusicBrainz Artist IDs for ListenBrainz, from an artist-corroborated
    /// MusicBrainz match only. Empty when the match was not corroborated.
    #[serde(default)]
    pub artist_mbids: Vec<String>,
}

impl ScrobbleTrack {
    /// The single artist to scrobble (Audioscrobbler) or match on (MusicBrainz):
    /// the primary artist, falling back to the combined `artist` string for
    /// pre-upgrade queue entries whose `artist_primary` is empty.
    pub fn scrobble_artist(&self) -> &str {
        if self.artist_primary.is_empty() {
            &self.artist
        } else {
            &self.artist_primary
        }
    }
}

#[derive(Serialize, Clone)]
pub struct ProviderStatus {
    pub name: String,
    pub connected: bool,
    pub username: Option<String>,
}

pub enum ScrobbleResult {
    Ok,
    AuthError(String),
    Retryable(String),
}

// ---------------------------------------------------------------------------
// Provider trait
// ---------------------------------------------------------------------------

#[async_trait]
pub trait ScrobbleProvider: Send + Sync {
    fn name(&self) -> &str;
    fn is_authenticated(&self) -> bool;
    fn max_batch_size(&self) -> usize;
    async fn username(&self) -> Option<String>;
    async fn now_playing(&self, track: &ScrobbleTrack) -> ScrobbleResult;
    async fn scrobble(&self, tracks: &[ScrobbleTrack]) -> ScrobbleResult;
}

// ---------------------------------------------------------------------------
// Track playback state (private)
// ---------------------------------------------------------------------------

struct TrackPlayback {
    track: ScrobbleTrack,
    accumulated_secs: f64,
    last_resumed_at: Option<Instant>,
    scrobbled: bool,
}

impl TrackPlayback {
    fn new(track: ScrobbleTrack) -> Self {
        Self {
            track,
            accumulated_secs: 0.0,
            last_resumed_at: Some(Instant::now()),
            scrobbled: false,
        }
    }

    /// Total seconds of actual playback so far.
    fn elapsed(&self) -> f64 {
        let live = self
            .last_resumed_at
            .map(|t| t.elapsed().as_secs_f64())
            .unwrap_or(0.0);
        self.accumulated_secs + live
    }

    fn pause(&mut self) {
        if let Some(resumed) = self.last_resumed_at.take() {
            self.accumulated_secs += resumed.elapsed().as_secs_f64();
        }
    }

    fn resume(&mut self) {
        if self.last_resumed_at.is_none() {
            self.last_resumed_at = Some(Instant::now());
        }
    }

    /// After a seek, reset the live timer but keep accumulated time.
    /// If paused (last_resumed_at is None), do nothing — stay paused.
    fn on_seek(&mut self) {
        if let Some(resumed) = self.last_resumed_at.take() {
            self.accumulated_secs += resumed.elapsed().as_secs_f64();
            self.last_resumed_at = Some(Instant::now());
        }
    }

    /// Meets the scrobble threshold:
    /// - track is longer than 30 seconds
    /// - listened to at least 50% of the track OR at least 4 minutes
    fn meets_threshold(&self) -> bool {
        if self.track.duration_secs <= 30 {
            return false;
        }
        let listened = self.elapsed();
        let half = self.track.duration_secs as f64 / 2.0;
        listened >= half || listened >= 240.0
    }
}

// ---------------------------------------------------------------------------
// ScrobbleManager
// ---------------------------------------------------------------------------

pub struct TrackStart {
    track: ScrobbleTrack,
    displaced: Option<ScrobbleTrack>,
}

pub trait AuthErrorNotifier: Send + Sync {
    fn notify_auth_error(&self, provider: &str);
}

#[derive(Default)]
struct Rejections {
    names: HashSet<String>,
    generations: HashMap<String, u64>,
}

const LIBREFM_RECHECK_DELAY: Duration = Duration::from_secs(2);

pub struct ScrobbleManager {
    providers: RwLock<Vec<Box<dyn ScrobbleProvider>>>,
    queue: queue::ScrobbleQueue,
    current_track: Arc<Mutex<Option<TrackPlayback>>>,
    notifier: Arc<dyn AuthErrorNotifier>,
    rejections: StdMutex<Rejections>,
    auth_recheck_delay: Duration,
    mb_lookup: Arc<musicbrainz::MusicBrainzLookup>,
}

impl ScrobbleManager {
    pub fn new(
        notifier: Arc<dyn AuthErrorNotifier>,
        crypto: Arc<Crypto>,
        config_dir: &Path,
        http: sone_net::proxy_http::ProxiedHttp,
    ) -> Self {
        let queue_path = config_dir.join("scrobble_queue.bin");
        Self {
            providers: RwLock::new(Vec::new()),
            queue: queue::ScrobbleQueue::new(&queue_path, crypto),
            current_track: Arc::new(Mutex::new(None)),
            notifier,
            rejections: StdMutex::new(Rejections::default()),
            auth_recheck_delay: LIBREFM_RECHECK_DELAY,
            mb_lookup: Arc::new(musicbrainz::MusicBrainzLookup::new(config_dir, http)),
        }
    }

    pub fn with_auth_recheck_delay(mut self, delay: Duration) -> Self {
        self.auth_recheck_delay = delay;
        self
    }

    pub async fn add_provider(&self, provider: Box<dyn ScrobbleProvider>) {
        let mut providers = self.providers.write().await;
        // Remove existing provider with the same name
        let name = provider.name().to_string();
        providers.retain(|p| p.name() != name);
        providers.push(provider);
        self.forget_rejection(&name);
    }

    pub async fn remove_provider(&self, name: &str) {
        let mut providers = self.providers.write().await;
        providers.retain(|p| p.name() != name);
        self.forget_rejection(name);
    }

    /// Remove all providers, clear the in-memory now-playing track, and wipe
    /// the retry queue. Used on logout to fully purge scrobbling state.
    pub async fn disconnect_all(&self) {
        self.providers.write().await.clear();
        self.rejections.lock().unwrap().names.clear();
        *self.current_track.lock().await = None;
        self.queue.clear().await;
    }

    fn is_rejected(&self, name: &str) -> bool {
        self.rejections.lock().unwrap().names.contains(name)
    }

    fn forget_rejection(&self, name: &str) {
        let mut rejections = self.rejections.lock().unwrap();
        rejections.names.remove(name);
        *rejections.generations.entry(name.to_string()).or_default() += 1;
    }

    fn generation(&self, name: &str) -> u64 {
        let rejections = self.rejections.lock().unwrap();
        rejections
            .generations
            .get(name)
            .copied()
            .unwrap_or_default()
    }

    fn reject(&self, name: &str, generation: u64, message: &str) {
        let mut rejections = self.rejections.lock().unwrap();
        let current = rejections
            .generations
            .get(name)
            .copied()
            .unwrap_or_default();
        if current != generation {
            return;
        }
        log::warn!("{name} rejected the saved credentials: {message}");
        if rejections.names.insert(name.to_string()) {
            drop(rejections);
            self.notifier.notify_auth_error(name);
        }
    }

    async fn call_confirming_auth<F, Fut>(&self, name: &str, mut call: F) -> ScrobbleResult
    where
        F: FnMut() -> Fut,
        Fut: Future<Output = ScrobbleResult>,
    {
        let result = call().await;
        if name != "librefm" || !matches!(result, ScrobbleResult::AuthError(_)) {
            return result;
        }
        tokio::time::sleep(self.auth_recheck_delay).await;
        call().await
    }

    async fn authenticated_names(&self) -> Vec<String> {
        let providers = self.providers.read().await;
        providers
            .iter()
            .filter(|p| p.is_authenticated())
            .map(|p| p.name().to_string())
            .collect()
    }

    pub async fn provider_statuses(&self) -> Vec<ProviderStatus> {
        let providers = self.providers.read().await;
        let mut statuses = Vec::new();

        let known = ["lastfm", "listenbrainz", "librefm"];
        for &name in &known {
            if let Some(p) = providers.iter().find(|p| p.name() == name) {
                statuses.push(ProviderStatus {
                    name: name.to_string(),
                    connected: p.is_authenticated() && !self.is_rejected(name),
                    username: p.username().await,
                });
            } else {
                statuses.push(ProviderStatus {
                    name: name.to_string(),
                    connected: false,
                    username: None,
                });
            }
        }
        statuses
    }

    /// Called when a new track begins playing.
    pub async fn on_track_started(&self, track: ScrobbleTrack) {
        let start = self.begin_track(track).await;
        self.announce_track(start).await;
    }

    // No network here: pause, resume and seek that follow must count from this instant.
    pub async fn begin_track(&self, track: ScrobbleTrack) -> TrackStart {
        let mut current = self.current_track.lock().await;
        let displaced = current.take().and_then(|p| {
            if !p.scrobbled && p.meets_threshold() {
                Some(p.track)
            } else {
                None
            }
        });
        *current = Some(TrackPlayback::new(track.clone()));
        TrackStart { track, displaced }
    }

    pub async fn announce_track(&self, start: TrackStart) {
        let TrackStart { track, displaced } = start;
        tokio::join!(
            async {
                if let Some(prev) = displaced {
                    self.dispatch_scrobble(prev).await;
                }
            },
            self.fire_now_playing(&track),
        );

        // Spawn fire-and-forget MBID lookup (only if we have ISRC + track_id for guard).
        // Match against the PRIMARY artist (single name) so multi-artist tracks can be
        // corroborated; fall back to the combined string for pre-upgrade entries.
        let isrc = track.isrc.clone();
        let track_name = track.track.clone();
        let artist_match = track.scrobble_artist().to_string();
        let expected_id = track.track_id;
        if let (Some(isrc), Some(expected_id)) = (isrc, expected_id) {
            let mb = Arc::clone(&self.mb_lookup);
            let ct = Arc::clone(&self.current_track);
            tokio::spawn(async move {
                let lookup = mb.lookup_isrc(&isrc, &track_name, &artist_match).await;
                if lookup.recording_mbid.is_some() || !lookup.artist_mbids.is_empty() {
                    let mut current = ct.lock().await;
                    if let Some(ref mut playback) = *current {
                        if playback.track.track_id == Some(expected_id) {
                            playback.track.recording_mbid = lookup.recording_mbid;
                            playback.track.artist_mbids = lookup.artist_mbids;
                        }
                    }
                }
            });
        }
    }

    pub async fn on_pause(&self) {
        let mut current = self.current_track.lock().await;
        if let Some(playback) = current.as_mut() {
            playback.pause();
        }
    }

    pub async fn on_resume(&self) {
        let mut current = self.current_track.lock().await;
        if let Some(playback) = current.as_mut() {
            playback.resume();
        }
    }

    pub async fn on_seek(&self) {
        let mut current = self.current_track.lock().await;
        if let Some(playback) = current.as_mut() {
            playback.on_seek();
        }
    }

    /// Called when the audio stream ends naturally (EOS event).
    /// Peeks at the current track and scrobbles if threshold is met, but
    /// NEVER removes it from `current_track`. This prevents a stale EOS
    /// event from destroying a newly-started track's tracking state.
    pub async fn try_scrobble_finished(&self) {
        if let Some(track) = self.take_finished().await {
            self.dispatch_scrobble(track).await;
        }
    }

    pub async fn take_finished(&self) -> Option<ScrobbleTrack> {
        let mut current = self.current_track.lock().await;
        let playback = current.as_mut()?;
        if playback.scrobbled || !playback.meets_threshold() {
            return None;
        }
        playback.scrobbled = true;
        Some(playback.track.clone())
    }

    /// Called on explicit stop (user action). Scrobbles if threshold is met
    /// and unconditionally clears the current track.
    pub async fn on_track_stopped(&self) {
        if let Some(track) = self.take_stopped().await {
            self.dispatch_scrobble(track).await;
        }
    }

    pub async fn take_stopped(&self) -> Option<ScrobbleTrack> {
        let mut current = self.current_track.lock().await;
        current.take().and_then(|mut p| {
            if !p.scrobbled && p.meets_threshold() {
                p.scrobbled = true;
                Some(p.track)
            } else {
                None
            }
        })
    }

    /// Shutdown: scrobble current if threshold met, persist queue.
    pub async fn flush(&self) {
        // Try to scrobble current track with a 2s timeout
        let track_to_scrobble = {
            let mut current = self.current_track.lock().await;
            if let Some(mut playback) = current.take() {
                if !playback.scrobbled && playback.meets_threshold() {
                    playback.scrobbled = true;
                    Some(playback.track.clone())
                } else {
                    None
                }
            } else {
                None
            }
        };

        if let Some(track) = track_to_scrobble {
            let _ =
                tokio::time::timeout(Duration::from_secs(2), self.dispatch_scrobble(track)).await;
        }

        self.queue.flush().await;
        self.mb_lookup.persist().await;
    }

    /// Send a scrobbled track to all connected providers.
    /// Queue failures for retry. Emit auth errors to the frontend.
    pub async fn dispatch_scrobble(&self, track: ScrobbleTrack) {
        for name in self.authenticated_names().await {
            if self.is_rejected(&name) {
                self.queue.push(&name, track.clone()).await;
                continue;
            }
            // Acquire, call, and drop the lock per-provider.
            // The scrobble() call returns a boxed future (async_trait);
            // we must await it while still borrowing the guard, but a read
            // lock is cheap and only blocks writers briefly.
            let providers = self.providers.read().await;
            let Some(provider) = providers.iter().find(|p| p.name() == name) else {
                continue;
            };
            let generation = self.generation(&name);
            let result = self
                .call_confirming_auth(&name, || provider.scrobble(std::slice::from_ref(&track)))
                .await;
            drop(providers);

            match result {
                ScrobbleResult::Ok => {
                    log::debug!("Scrobbled to {name}: {} - {}", track.artist, track.track);
                }
                ScrobbleResult::AuthError(msg) => {
                    self.reject(&name, generation, &msg);
                    self.queue.push(&name, track.clone()).await;
                }
                ScrobbleResult::Retryable(msg) => {
                    log::warn!("Scrobble failed for {name} (will retry): {msg}");
                    self.queue.push(&name, track.clone()).await;
                }
            }
        }
    }

    /// Drain the retry queue: send queued scrobbles to their providers.
    /// Called once on startup after providers are registered.
    pub async fn drain_queue(&self) {
        // Clean up entries for disconnected providers / expired entries first
        let registered = self.authenticated_names().await;
        self.queue.cleanup(&registered).await;
        let connected: Vec<String> = registered
            .into_iter()
            .filter(|name| !self.is_rejected(name))
            .collect();

        let total = self.queue.len().await;
        if total == 0 {
            return;
        }
        log::info!("Draining scrobble retry queue ({total} entries)");

        for provider_name in &connected {
            let pending = self.queue.take_for_provider(provider_name).await;
            if pending.is_empty() {
                continue;
            }
            log::info!(
                "Retrying {} queued scrobbles for {provider_name}",
                pending.len()
            );

            let batch_size = {
                let providers = self.providers.read().await;
                providers
                    .iter()
                    .find(|p| p.name() == provider_name)
                    .map(|p| p.max_batch_size())
                    .unwrap_or(50)
            };

            let mut failed: Vec<(ScrobbleTrack, u32)> = Vec::new();
            let chunks: Vec<&[(ScrobbleTrack, u32)]> = pending.chunks(batch_size).collect();
            let mut chunk_idx = 0;
            while chunk_idx < chunks.len() {
                let chunk = chunks[chunk_idx];
                chunk_idx += 1;
                let tracks: Vec<ScrobbleTrack> = chunk.iter().map(|(t, _)| t.clone()).collect();

                // Acquire lock, find provider, drop lock before network call
                let provider_exists = {
                    let providers = self.providers.read().await;
                    providers.iter().any(|p| p.name() == provider_name)
                };
                if !provider_exists {
                    // Provider removed — requeue this chunk and all remaining
                    failed.extend(chunk.iter().cloned());
                    for remaining in &chunks[chunk_idx..] {
                        failed.extend(remaining.iter().cloned());
                    }
                    break;
                }

                let (generation, result) = {
                    let providers = self.providers.read().await;
                    let provider = providers
                        .iter()
                        .find(|p| p.name() == provider_name)
                        .unwrap();
                    let generation = self.generation(provider_name);
                    let result = self
                        .call_confirming_auth(provider_name, || async {
                            tokio::time::timeout(
                                Duration::from_secs(15),
                                provider.scrobble(&tracks),
                            )
                            .await
                            .unwrap_or_else(|_| ScrobbleResult::Retryable("timed out".into()))
                        })
                        .await;
                    (generation, result)
                };

                match result {
                    ScrobbleResult::Ok => {
                        log::debug!("Retried {} scrobbles to {provider_name}", tracks.len());
                    }
                    _ => {
                        match &result {
                            ScrobbleResult::AuthError(msg) => {
                                self.reject(provider_name, generation, msg);
                            }
                            ScrobbleResult::Retryable(msg) => {
                                log::warn!("Retry failed for {provider_name}: {msg}");
                            }
                            ScrobbleResult::Ok => {}
                        }
                        // Requeue current chunk + all remaining unprocessed chunks
                        failed.extend(chunk.iter().cloned());
                        for remaining in &chunks[chunk_idx..] {
                            failed.extend(remaining.iter().cloned());
                        }
                        break;
                    }
                }
            }

            if !failed.is_empty() {
                log::info!(
                    "Re-queuing {} failed scrobbles for {provider_name}",
                    failed.len()
                );
                self.queue.requeue(provider_name, failed).await;
            }
        }
    }

    pub async fn queue_size(&self) -> usize {
        self.queue.len().await
    }

    /// Fire now_playing to all providers (non-blocking, with timeout).
    async fn fire_now_playing(&self, track: &ScrobbleTrack) {
        for name in self.authenticated_names().await {
            if self.is_rejected(&name) {
                continue;
            }
            let providers = self.providers.read().await;
            let Some(provider) = providers.iter().find(|p| p.name() == name) else {
                continue;
            };
            let generation = self.generation(&name);
            let result = self
                .call_confirming_auth(&name, || async {
                    tokio::time::timeout(Duration::from_secs(5), provider.now_playing(track))
                        .await
                        .unwrap_or_else(|_| ScrobbleResult::Retryable("timed out".into()))
                })
                .await;
            drop(providers);

            match result {
                ScrobbleResult::Ok => {
                    log::debug!("Now playing sent to {name}");
                }
                ScrobbleResult::AuthError(msg) => self.reject(&name, generation, &msg),
                ScrobbleResult::Retryable(msg) => {
                    log::debug!("Now playing failed for {name} (non-critical): {msg}");
                }
            }
        }
    }
}
