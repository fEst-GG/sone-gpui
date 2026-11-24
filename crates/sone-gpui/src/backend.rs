use std::future::Future;
use std::path::PathBuf;
use std::sync::Arc;

use gpui_kit::{App, Global};
use sone_core::crypto::Crypto;
use sone_net::proxy_http::ProxiedHttp;
use tidal_client::tidal_api::TidalClient;
use tokio::runtime::Runtime;
use tokio::sync::{oneshot, Mutex};
use tokio::task::AbortHandle;

use crate::playback::AudioCommandQueue;

pub struct AppState {
    runtime: Runtime,
    pub http: ProxiedHttp,
    pub tidal_client: Arc<Mutex<TidalClient>>,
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
    ) -> Self {
        let tidal_client = Arc::new(Mutex::new(TidalClient::new(http.clone())));
        Self {
            runtime,
            http,
            tidal_client,
            settings_path,
            crypto,
            audio_commands,
        }
    }

    #[cfg(test)]
    pub fn for_tests() -> Self {
        Self::new(
            Runtime::new().expect("tokio runtime failed to start"),
            ProxiedHttp::blocked("tests send no requests"),
            std::env::temp_dir().join("sone-gpui-tests-settings.json"),
            Arc::new(Crypto::for_tests()),
            AudioCommandQueue::for_tests(),
        )
    }

    pub fn global(cx: &App) -> &Self {
        cx.global::<Self>()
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
