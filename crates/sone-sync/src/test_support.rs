use fake_tidal::FakeTidal;
use sone_core::now_secs;
use sone_net::proxy::{plan, HostCaps};
use sone_net::proxy_http::ProxiedHttp;
use sone_net::ProxySettings;
use sone_store::{Account, LibraryStore};
use tidal_client::tidal_api::{AuthTokens, BaseUrls, TidalClient};
use tokio::sync::mpsc;

use crate::{Collection, CollectionEvent, SyncMode, SyncScheduler, SyncScope};

pub(crate) struct Fixture {
    pub(crate) server: FakeTidal,
    pub(crate) collection: Collection,
    pub(crate) scheduler: SyncScheduler,
    pub(crate) events: mpsc::UnboundedReceiver<CollectionEvent>,
}

impl Fixture {
    pub(crate) async fn start() -> Self {
        let server = FakeTidal::start().await;
        let caps = HostCaps::assume_all_present();
        let direct_plan = plan(&ProxySettings::default(), &caps).unwrap();
        let client = TidalClient::with_base_urls(
            ProxiedHttp::from_plan(&direct_plan, &caps),
            BaseUrls {
                auth: server.url("/auth"),
                api_v1: server.url("/v1"),
                api_v2: server.url("/v2"),
                openapi: server.url("/openapi"),
            },
        );
        client.set_credentials("client", "secret");
        client.set_tokens(Some(AuthTokens {
            access_token: "token-0".into(),
            refresh_token: "refresh".into(),
            expires_in: 3600,
            token_type: "Bearer".into(),
            user_id: Some(1),
            issued_at_secs: Some(now_secs()),
        }));
        let (requester, scheduler) = SyncScheduler::new();
        let store = LibraryStore::open_in_memory().unwrap();
        store
            .set_account(&Account {
                user_id: 1,
                country_code: client.country_code(),
            })
            .unwrap();
        let (collection, events) = Collection::new(client, store, requester);
        Self {
            server,
            collection,
            scheduler,
            events,
        }
    }

    pub(crate) async fn sync(&mut self) -> Vec<CollectionEvent> {
        self.collection
            .sync(SyncMode::Delta, SyncScope::All)
            .await
            .unwrap();
        self.drain_events()
    }

    pub(crate) fn drain_events(&mut self) -> Vec<CollectionEvent> {
        std::iter::from_fn(|| self.events.try_recv().ok()).collect()
    }
}
