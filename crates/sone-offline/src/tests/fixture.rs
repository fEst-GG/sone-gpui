use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use fake_tidal::{FakeRequest, FakeTidal};
use sone_core::crypto::Crypto;
use sone_core::now_secs;
use sone_net::proxy::{plan, HostCaps};
use sone_net::proxy_http::ProxiedHttp;
use sone_net::ProxySettings;
use sone_store::{Account, CoverKey, LibraryStore, OfflineCollection, OfflineState};
use sone_sync::{Collection, SyncMode, SyncScheduler, SyncScope};
use tidal_client::tidal_api::{AuthTokens, BaseUrls, TidalClient};
use tokio::sync::mpsc;
use tokio::task::JoinHandle;

use crate::{OfflineError, OfflineEvent, OfflineLibrary, OfflineOptions};

const WAIT_LIMIT: Duration = Duration::from_secs(10);

pub(super) struct Fixture {
    pub(super) server: FakeTidal,
    pub(super) http: ProxiedHttp,
    pub(super) collection: Collection,
    pub(super) offline: OfflineLibrary,
    pub(super) free_bytes: Arc<AtomicU64>,
    pub(super) options: OfflineOptions,
    pub(super) crypto: Arc<Crypto>,
    _scheduler: SyncScheduler,
    _dir: tempfile::TempDir,
    events: mpsc::UnboundedReceiver<OfflineEvent>,
    queue_task: Option<JoinHandle<()>>,
}

pub(super) fn make_tokens(user_id: u64) -> AuthTokens {
    AuthTokens {
        access_token: "token-0".into(),
        refresh_token: "refresh".into(),
        expires_in: 3600,
        token_type: "Bearer".into(),
        user_id: Some(user_id),
        issued_at_secs: Some(now_secs()),
    }
}

pub(super) fn make_direct_http() -> ProxiedHttp {
    let caps = HostCaps::assume_all_present();
    let direct_plan = plan(&ProxySettings::default(), &caps).unwrap();
    ProxiedHttp::from_plan(&direct_plan, &caps)
}

impl Fixture {
    pub(super) async fn start() -> Self {
        Self::start_with(|_| {}).await
    }

    pub(super) async fn start_with(configure: impl FnOnce(&mut OfflineOptions)) -> Self {
        let server = FakeTidal::start().await;
        let http = make_direct_http();
        let client = TidalClient::with_base_urls(
            http.clone(),
            BaseUrls {
                auth: server.url("/auth"),
                api_v1: server.url("/v1"),
                api_v2: server.url("/v2"),
                openapi: server.url("/openapi"),
            },
        );
        client.set_credentials("client", "secret");
        client.set_tokens(Some(make_tokens(1)));
        let dir = tempfile::tempdir().unwrap();
        let store = LibraryStore::open(&dir.path().join("library.sqlite")).unwrap();
        store
            .set_account(&Account {
                user_id: 1,
                country_code: client.country_code(),
            })
            .unwrap();
        let (requester, scheduler) = SyncScheduler::new();
        let (collection, _) = Collection::new(client, store, requester);
        let free_bytes = Arc::new(AtomicU64::new(u64::MAX));
        let mut options = OfflineOptions::new(dir.path().join("offline"), "LOSSLESS".into());
        options.free_space_probe = Arc::new({
            let free_bytes = free_bytes.clone();
            move |_| Ok(free_bytes.load(Ordering::SeqCst))
        });
        options.network_retry = Duration::from_millis(20);
        options.disk_retry = Duration::from_millis(20);
        options.track_retry_secs = 3600;
        options.image_base_url = server.url("/images");
        configure(&mut options);
        let crypto = Arc::new(Crypto::for_tests());
        let (offline, queue, events) = OfflineLibrary::new(
            collection.clone(),
            http.clone(),
            crypto.clone(),
            options.clone(),
        );
        Self {
            server,
            http,
            collection,
            offline,
            free_bytes,
            options,
            crypto,
            _scheduler: scheduler,
            _dir: dir,
            events,
            queue_task: Some(tokio::spawn(queue.run())),
        }
    }

    pub(super) async fn stop_queue(&mut self) {
        if let Some(task) = self.queue_task.take() {
            task.abort();
            let _ = task.await;
        }
    }

    pub(super) async fn restart(&mut self) {
        self.stop_queue().await;
        let (offline, queue, events) = OfflineLibrary::new(
            self.collection.clone(),
            self.http.clone(),
            self.crypto.clone(),
            self.options.clone(),
        );
        self.offline = offline;
        self.events = events;
        self.queue_task = Some(tokio::spawn(queue.run()));
    }

    pub(super) fn connect(&self) {
        let caps = HostCaps::assume_all_present();
        self.http.apply(&ProxySettings::default(), &caps).unwrap();
    }

    pub(super) async fn lose_database(&mut self) {
        self.stop_queue().await;
        let store = LibraryStore::open_in_memory().unwrap();
        let (requester, _) = SyncScheduler::new();
        let client = self.collection.client().clone();
        let (collection, _) = Collection::new(client, store, requester);
        let (_, queue, _) = OfflineLibrary::new(
            collection,
            self.http.clone(),
            self.crypto.clone(),
            self.options.clone(),
        );
        let _ = tokio::time::timeout(Duration::from_secs(2), queue.run()).await;
    }

    pub(super) async fn sync(&self) {
        self.collection
            .sync(SyncMode::Delta, SyncScope::All)
            .await
            .unwrap();
    }

    pub(super) async fn love(&self, ids: &[u64]) {
        for id in ids {
            self.server.state().like("tracks", id);
        }
        self.sync().await;
    }

    pub(super) async fn enable(&self, collection: OfflineCollection) {
        self.collection.enable_offline(&collection).unwrap();
        self.sync().await;
    }

    pub(super) async fn wait_until(&mut self, mut is_met: impl FnMut(&Self) -> bool) {
        let deadline = tokio::time::Instant::now() + WAIT_LIMIT;
        while !is_met(self) {
            tokio::time::timeout_at(deadline, self.events.recv())
                .await
                .expect("the condition was never met");
        }
    }

    pub(super) fn state(&self, track_id: u64) -> Option<OfflineState> {
        let track = self.collection.store().offline_track(track_id).unwrap();
        track.map(|track| track.state)
    }

    pub(super) async fn wait_for(&mut self, track_id: u64, state: OfflineState) {
        self.wait_until(|fixture| fixture.state(track_id) == Some(state))
            .await;
    }

    pub(super) fn read(&self, track_id: u64) -> Result<Vec<u8>, OfflineError> {
        let mut reader = self.offline.open(track_id)?;
        let mut bytes = vec![0; reader.size_bytes() as usize];
        reader.read_at(0, &mut bytes)?;
        Ok(bytes)
    }

    pub(super) fn media_requests(&self, track_id: u64) -> Vec<FakeRequest> {
        self.server
            .requests_to("GET", &format!("/media/{track_id}/"))
    }

    pub(super) fn list_cover_files(&self) -> Vec<PathBuf> {
        let entries = std::fs::read_dir(self.options.directory.join("covers"));
        entries
            .map(|entries| entries.map(|entry| entry.unwrap().path()).collect())
            .unwrap_or_default()
    }

    pub(super) fn read_cover(&self, cover_id: &str, size: u32) -> Option<Vec<u8>> {
        let key = CoverKey {
            cover_id: cover_id.into(),
            size,
        };
        self.offline.read_cover(&key)
    }

    pub(super) fn read_nearest_cover(&self, cover_id: &str, size: u32) -> Option<Vec<u8>> {
        let key = CoverKey {
            cover_id: cover_id.into(),
            size,
        };
        self.offline.read_nearest_cover(&key)
    }

    pub(super) fn has_cover(&self, cover_id: &str, size: u32) -> bool {
        let key = CoverKey {
            cover_id: cover_id.into(),
            size,
        };
        let store = self.collection.store();
        store.offline_cover_file(&key).unwrap().is_some()
    }

    pub(super) fn list_cover_gaps(&self) -> (Vec<u64>, Vec<OfflineCollection>) {
        let snapshot = self.offline.snapshot().unwrap();
        let mut tracks: Vec<u64> = snapshot
            .tracks
            .iter()
            .filter(|(_, status)| status.is_cover_missing)
            .map(|(track_id, _)| *track_id)
            .collect();
        tracks.sort();
        (
            tracks,
            snapshot.collections_without_cover.into_iter().collect(),
        )
    }

    pub(super) fn list_files(&self) -> Vec<PathBuf> {
        std::fs::read_dir(&self.options.directory)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.is_file())
            .collect()
    }
}
