use std::future::Future;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use gpui_kit::{App, Global};
use sone_core::crypto::Crypto;
use sone_net::proxy_http::ProxiedHttp;
use sone_store::LibraryStore;
use sone_sync::{Collection, CollectionEvent, SyncScheduler};
use tidal_client::tidal_api::TidalClient;
use tokio::runtime::Runtime;
use tokio::sync::{mpsc, oneshot};
use tokio::task::AbortHandle;

use crate::playback::AudioCommandQueue;

pub struct AppState {
    runtime: Runtime,
    pub http: ProxiedHttp,
    pub tidal_client: TidalClient,
    pub collection: Collection,
    collection_events: Mutex<Option<mpsc::UnboundedReceiver<CollectionEvent>>>,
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
        crypto: Arc<Crypto>,
        audio_commands: AudioCommandQueue,
        store: LibraryStore,
    ) -> Self {
        let tidal_client = TidalClient::new(http.clone());
        Self::with_client(
            tidal_client,
            runtime,
            http,
            settings_path,
            crypto,
            audio_commands,
            store,
        )
    }

    fn with_client(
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
        Self {
            runtime,
            http,
            tidal_client,
            collection,
            collection_events: Mutex::new(Some(events)),
            settings_path,
            crypto,
            audio_commands,
        }
    }

    #[cfg(test)]
    pub fn for_tests() -> Self {
        let http = ProxiedHttp::blocked("tests send no requests");
        Self::new(
            Runtime::new().expect("tokio runtime failed to start"),
            http,
            std::env::temp_dir().join("sone-gpui-tests-settings.json"),
            Arc::new(Crypto::for_tests()),
            AudioCommandQueue::for_tests(),
            LibraryStore::open_in_memory().expect("in-memory library database failed"),
        )
    }

    #[cfg(test)]
    pub fn with_tidal_client(self, tidal_client: TidalClient) -> Self {
        Self::with_client(
            tidal_client,
            self.runtime,
            self.http,
            self.settings_path,
            self.crypto,
            self.audio_commands,
            LibraryStore::open_in_memory().expect("in-memory library database failed"),
        )
    }

    #[cfg(test)]
    pub fn block_on<T>(&self, future: impl Future<Output = T>) -> T {
        self.runtime.block_on(future)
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

struct AbortGuard(AbortHandle);

impl Drop for AbortGuard {
    fn drop(&mut self) {
        self.0.abort();
    }
}
