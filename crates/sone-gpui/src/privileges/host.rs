use sone_services::async_trait;
use sone_services::streaming_privileges::{PrivilegesHost, TakeoverNotice, UrlError};
use tidal_client::tidal_api::TidalClient;
use tokio::sync::mpsc::UnboundedSender;

use crate::auth::is_auth_rejection;

pub(crate) struct ClientHost {
    client: TidalClient,
    revoked: UnboundedSender<TakeoverNotice>,
}

impl ClientHost {
    pub(crate) fn new(client: TidalClient, revoked: UnboundedSender<TakeoverNotice>) -> Self {
        Self { client, revoked }
    }
}

#[async_trait]
impl PrivilegesHost for ClientHost {
    async fn request_url(&self) -> Result<String, UrlError> {
        let request = async {
            if self.client.session_id().is_none() {
                self.client.get_session_info().await?;
            }
            self.client.get_streaming_privileges_url().await
        };
        request.await.map_err(|e| match is_auth_rejection(&e) {
            true => UrlError::Rejected,
            false => UrlError::Failed(e.to_string()),
        })
    }

    fn session_id(&self) -> Option<String> {
        self.client.session_id()
    }

    fn on_revoked(&self, notice: TakeoverNotice) {
        let _ = self.revoked.send(notice);
    }
}
