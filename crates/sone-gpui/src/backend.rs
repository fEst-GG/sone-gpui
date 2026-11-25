use std::future::Future;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use gpui_kit::{App, Global};
use sone_core::crypto::Crypto;
use sone_net::proxy_http::ProxiedHttp;
use sone_offline::{OfflineEvent, OfflineLibrary, OfflineOptions};
use sone_services::streaming_privileges::{PrivilegesOptions, StreamingPrivileges};
use sone_store::LibraryStore;
use sone_sync::{Collection, CollectionEvent, SyncScheduler};
use tidal_client::settings::Settings;
use tidal_client::tidal_api::TidalClient;
use tokio::runtime::Runtime;
use tokio::sync::{mpsc, oneshot};
use tokio::task::AbortHandle;

use crate::artwork::ImageDiskCache;
use crate::playback::AudioCommandQueue;
use crate::privileges::ClientHost;
use crate::settings::{SettingsChange, SettingsFile};

pub struct AppState {
    runtime: Runtime,
    pub http: ProxiedHttp,
    pub tidal_client: TidalClient,
    pub collection: Collection,
    collection_events: Mutex<Option<mpsc::UnboundedReceiver<CollectionEvent>>>,
    pub offline: OfflineLibrary,
    pub image_cache: Arc<ImageDiskCache>,
    offline_events: Mutex<Option<mpsc::UnboundedReceiver<OfflineEvent>>>,
    pub privileges: StreamingPrivileges,
    pub settings_file: SettingsFile,
    settings_changes: Mutex<Option<mpsc::UnboundedReceiver<SettingsChange>>>,
    privilege_notices: Mutex<Option<mpsc::UnboundedReceiver<Option<String>>>>,
    pub settings_path: PathBuf,
    pub crypto: Arc<Crypto>,
    pub audio_commands: AudioCommandQueue,
    #[cfg(test)]
    _test_dir: Option<tempfile::TempDir>,
}

impl Global for AppState {}

impl AppState {
    pub fn new(
        runtime: Runtime,
        http: ProxiedHttp,
        settings_path: PathBuf,
        crypto: Arc<Crypto>,
        audio_commands: AudioCommandQueue,
        store: LibraryStore,
    ) -> Self {
        let tidal_client = TidalClient::new(http.clone());
        Self::with_client(
            None,
            tidal_client,
            runtime,
            http,
            settings_path,
            crypto,
            audio_commands,
            store,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn with_client(
        image_base_url: Option<String>,
        tidal_client: TidalClient,
        runtime: Runtime,
        http: ProxiedHttp,
        settings_path: PathBuf,
        crypto: Arc<Crypto>,
        audio_commands: AudioCommandQueue,
        store: LibraryStore,
    ) -> Self {
        let (requester, scheduler) = SyncScheduler::new();
        let (collection, events) = Collection::new(tidal_client.clone(), store, requester);
        runtime.spawn(scheduler.run(collection.clone()));
        let mut options = OfflineOptions::new(
            settings_path.with_file_name("offline"),
            Settings::default().max_quality,
        );
        if let Some(image_base_url) = image_base_url {
            options.image_base_url = image_base_url;
        }
        let (offline, download_queue, offline_events) =
            OfflineLibrary::new(collection.clone(), http.clone(), crypto.clone(), options);
        runtime.spawn(download_queue.run());
        let image_cache = Arc::new(ImageDiskCache::new(
            collection.store().clone(),
            crypto.clone(),
            settings_path.with_file_name("cache").join("covers"),
        ));
        let sweeping_cache = image_cache.clone();
        runtime.spawn_blocking(move || {
            if let Err(e) = sweeping_cache.sweep() {
                log::warn!("[artwork] the image cache is unavailable: {e}");
            }
        });
        let (settings_file, settings_changes) =
            SettingsFile::new(settings_path.clone(), Arc::clone(&crypto));
        let (revoked, privilege_notices) = mpsc::unbounded_channel();
        let privileges = StreamingPrivileges::spawn(
            runtime.handle(),
            Arc::new(ClientHost::new(tidal_client.clone(), revoked)),
            http.clone(),
            PrivilegesOptions::default(),
        );
        Self {
            runtime,
            http,
            tidal_client,
            collection,
            collection_events: Mutex::new(Some(events)),
            offline,
            image_cache,
            offline_events: Mutex::new(Some(offline_events)),
            privileges,
            privilege_notices: Mutex::new(Some(privilege_notices)),
            settings_file,
            settings_changes: Mutex::new(Some(settings_changes)),
            settings_path,
            crypto,
            audio_commands,
            #[cfg(test)]
            _test_dir: None,
        }
    }

    #[cfg(test)]
    pub fn for_tests() -> Self {
        let http = ProxiedHttp::blocked("tests send no requests");
        let test_dir = tempfile::tempdir().expect("no temporary directory");
        let state = Self::new(
            Runtime::new().expect("tokio runtime failed to start"),
            http,
            test_dir.path().join("settings.json"),
            Arc::new(Crypto::for_tests()),
            AudioCommandQueue::for_tests(),
            open_test_store(&test_dir, "library.sqlite"),
        );
        Self {
            _test_dir: Some(test_dir),
            ..state
        }
    }

    #[cfg(test)]
    pub fn with_tidal_client(
        self,
        tidal_client: TidalClient,
        http: ProxiedHttp,
        image_base_url: String,
    ) -> Self {
        let test_dir = self._test_dir.expect("only tests connect a state");
        let state = Self::with_client(
            Some(image_base_url),
            tidal_client,
            self.runtime,
            http,
            self.settings_path
                .with_file_name("connected")
                .join("settings.json"),
            self.crypto,
            self.audio_commands,
            open_test_store(&test_dir, "connected.sqlite"),
        );
        Self {
            _test_dir: Some(test_dir),
            ..state
        }
    }

    #[cfg(test)]
    pub fn block_on<T>(&self, future: impl Future<Output = T>) -> T {
        self.runtime.block_on(future)
    }

    pub fn runtime_handle(&self) -> tokio::runtime::Handle {
        self.runtime.handle().clone()
    }

    pub fn global(cx: &App) -> &Self {
        cx.global::<Self>()
    }

    pub fn take_collection_events(&self) -> Option<mpsc::UnboundedReceiver<CollectionEvent>> {
        self.collection_events
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take()
    }

    pub fn take_offline_events(&self) -> Option<mpsc::UnboundedReceiver<OfflineEvent>> {
        self.offline_events
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take()
    }

    pub fn take_settings_changes(&self) -> Option<mpsc::UnboundedReceiver<SettingsChange>> {
        self.settings_changes
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take()
    }

    pub fn take_privilege_notices(&self) -> Option<mpsc::UnboundedReceiver<Option<String>>> {
        self.privilege_notices
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take()
    }

    pub fn spawn_detached<T>(
        &self,
        future: impl Future<Output = T> + Send + 'static,
    ) -> impl Future<Output = Result<T, String>> + 'static
    where
        T: Send + 'static,
    {
        let task = self.runtime.spawn(future);
        async move { task.await.map_err(|e| e.to_string()) }
    }

    pub fn spawn<T>(
        &self,
        future: impl Future<Output = T> + Send + 'static,
    ) -> impl Future<Output = Result<T, String>> + 'static
    where
        T: Send + 'static,
    {
        let (sender, receiver) = oneshot::channel();
        let task = self.runtime.spawn(async move {
            let _ = sender.send(future.await);
        });
        let abort_guard = AbortGuard(task.abort_handle());
        async move {
            let _abort_guard = abort_guard;
            receiver
                .await
                .map_err(|_| "background task ended without a result".to_string())
        }
    }
}

#[cfg(test)]
fn open_test_store(dir: &tempfile::TempDir, name: &str) -> LibraryStore {
    LibraryStore::open(&dir.path().join(name)).expect("no test database")
}

struct AbortGuard(AbortHandle);

impl Drop for AbortGuard {
    fn drop(&mut self) {
        self.0.abort();
    }
}
