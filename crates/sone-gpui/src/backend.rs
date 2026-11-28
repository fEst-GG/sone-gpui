use std::future::Future;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use gpui_kit::{App, Global};
use sone_core::crypto::Crypto;
use sone_net::proxy_http::ProxiedHttp;
use sone_offline::{OfflineEvent, OfflineLibrary, OfflineOptions};
use sone_services::streaming_privileges::{PrivilegesOptions, StreamingPrivileges, TakeoverNotice};
use sone_store::LibraryStore;
use sone_sync::{Collection, CollectionEvent, SyncScheduler};
use tidal_client::settings::Settings;
use tidal_client::tidal_api::TidalClient;
use tokio::runtime::{Handle, Runtime};
use tokio::sync::{mpsc, oneshot};
use tokio::task::AbortHandle;

use crate::artwork::ImageDiskCache;
use crate::auth::load_client_unique_key;
use crate::lyrics::TidalLyricsProvider;
use crate::playback::AudioCommandQueue;
use crate::privileges::ClientHost;
use crate::settings::{SettingsChange, SettingsFile};
use sone_services::lyrics::{LrclibProvider, LyricsChain, LyricsProvider, NeteaseProvider};

pub struct AppState {
    runtime: Handle,
    _owned_runtime: Option<Runtime>,
    pub http: ProxiedHttp,
    pub tidal_client: TidalClient,
    pub lyrics: Arc<LyricsChain>,
    pub collection: Collection,
    collection_events: Mutex<Option<mpsc::UnboundedReceiver<CollectionEvent>>>,
    pub offline: OfflineLibrary,
    pub image_cache: Arc<ImageDiskCache>,
    offline_events: Mutex<Option<mpsc::UnboundedReceiver<OfflineEvent>>>,
    pub privileges: StreamingPrivileges,
    pub settings_file: SettingsFile,
    settings_changes: Mutex<Option<mpsc::UnboundedReceiver<SettingsChange>>>,
    privilege_notices: Mutex<Option<mpsc::UnboundedReceiver<TakeoverNotice>>>,
    pub settings_path: PathBuf,
    pub crypto: Arc<Crypto>,
    pub audio_commands: AudioCommandQueue,
}

impl Global for AppState {}

impl AppState {
    pub fn new(
        runtime: Runtime,
        http: ProxiedHttp,
        settings_path: PathBuf,
        offline_directory: PathBuf,
        crypto: Arc<Crypto>,
        audio_commands: AudioCommandQueue,
        store: LibraryStore,
    ) -> Self {
        let tidal_client = TidalClient::new(http.clone());
        Self::with_client(
            None,
            tidal_client,
            runtime.handle().clone(),
            Some(runtime),
            http,
            settings_path,
            offline_directory,
            crypto,
            audio_commands,
            store,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn with_client(
        image_base_url: Option<String>,
        tidal_client: TidalClient,
        runtime: Handle,
        owned_runtime: Option<Runtime>,
        http: ProxiedHttp,
        settings_path: PathBuf,
        offline_directory: PathBuf,
        crypto: Arc<Crypto>,
        audio_commands: AudioCommandQueue,
        store: LibraryStore,
    ) -> Self {
        let (requester, scheduler) = SyncScheduler::new();
        let (collection, events) = Collection::new(tidal_client.clone(), store, requester);
        runtime.spawn(scheduler.run(collection.clone()));
        let mut options = OfflineOptions::new(offline_directory, Settings::default().max_quality);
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
        tidal_client.set_client_unique_key(&load_client_unique_key(&settings_path, crypto.clone()));
        let (settings_file, settings_changes) =
            SettingsFile::new(settings_path.clone(), Arc::clone(&crypto));
        let (revoked, privilege_notices) = mpsc::unbounded_channel();
        let privileges = StreamingPrivileges::spawn(
            &runtime,
            Arc::new(ClientHost::new(tidal_client.clone(), revoked)),
            http.clone(),
            PrivilegesOptions::default(),
        );
        let mut lyric_providers: Vec<Arc<dyn LyricsProvider>> =
            vec![Arc::new(TidalLyricsProvider::new(tidal_client.clone()))];
        if !cfg!(test) {
            lyric_providers.push(Arc::new(LrclibProvider::new(http.clone())));
            lyric_providers.push(Arc::new(NeteaseProvider::new(http.clone())));
        }
        let lyrics = Arc::new(LyricsChain::new(lyric_providers));
        Self {
            runtime,
            _owned_runtime: owned_runtime,
            http,
            tidal_client,
            lyrics,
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
        }
    }

    #[cfg(test)]
    pub fn for_tests() -> Self {
        let (runtime, folder) = crate::test_scope::open();
        let http = ProxiedHttp::blocked("tests send no requests");
        Self::with_client(
            None,
            TidalClient::new(http.clone()),
            runtime,
            None,
            http,
            folder.join("settings.json"),
            folder.join("offline"),
            Arc::new(Crypto::for_tests()),
            AudioCommandQueue::for_tests(),
            open_test_store(&folder, "library.sqlite"),
        )
    }

    #[cfg(test)]
    pub fn with_tidal_client(
        self,
        tidal_client: TidalClient,
        http: ProxiedHttp,
        image_base_url: String,
    ) -> Self {
        let folder = self.settings_path.parent().unwrap().to_path_buf();
        std::fs::create_dir_all(folder.join("connected")).unwrap();
        Self::with_client(
            Some(image_base_url),
            tidal_client,
            self.runtime,
            None,
            http,
            folder.join("connected").join("settings.json"),
            folder.join("connected").join("offline"),
            self.crypto,
            self.audio_commands,
            open_test_store(&folder, "connected.sqlite"),
        )
    }

    #[cfg(test)]
    pub fn block_on<T>(&self, future: impl Future<Output = T>) -> T {
        self.runtime.block_on(future)
    }

    pub fn runtime_handle(&self) -> tokio::runtime::Handle {
        self.runtime.clone()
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

    pub fn take_privilege_notices(&self) -> Option<mpsc::UnboundedReceiver<TakeoverNotice>> {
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
fn open_test_store(dir: &std::path::Path, name: &str) -> LibraryStore {
    LibraryStore::open(&dir.join(name)).expect("no test database")
}

struct AbortGuard(AbortHandle);

impl Drop for AbortGuard {
    fn drop(&mut self) {
        self.0.abort();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn runtime_is_stopped(handle: &tokio::runtime::Handle) -> bool {
        handle.block_on(handle.spawn(async {})).is_err()
    }

    #[test]
    fn a_finished_test_removes_its_folder_and_stops_its_runtime() {
        let (folder, handle) = std::thread::spawn(|| {
            let state = Box::leak(Box::new(AppState::for_tests()));
            let folder = state.settings_path.parent().unwrap().to_path_buf();
            assert!(folder.is_dir());
            (folder, state.runtime_handle())
        })
        .join()
        .unwrap();
        assert!(!folder.exists());
        assert!(runtime_is_stopped(&handle));
    }

    #[test]
    fn a_panicking_test_removes_its_folder_and_stops_its_runtime() {
        let (sender, receiver) = std::sync::mpsc::channel();
        let outcome = std::thread::spawn(move || {
            let state = Box::leak(Box::new(AppState::for_tests()));
            sender
                .send((
                    state.settings_path.parent().unwrap().to_path_buf(),
                    state.runtime_handle(),
                ))
                .unwrap();
            panic!("the test failed");
        })
        .join();
        assert!(outcome.is_err());
        let (folder, handle) = receiver.recv().unwrap();
        assert!(!folder.exists());
        assert!(runtime_is_stopped(&handle));
    }
}
