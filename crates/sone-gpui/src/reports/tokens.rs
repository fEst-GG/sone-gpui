use sone_services::tidal_report::TokenSource;
use tidal_client::tidal_api::TidalClient;

pub struct ClientTokens(pub TidalClient);

#[sone_services::async_trait]
impl TokenSource for ClientTokens {
    async fn token_snapshot(&self) -> Option<(String, String)> {
        let tokens = self.0.tokens()?;
        Some((tokens.access_token, self.0.client_id()))
    }

    async fn refresh_snapshot(&self) -> Option<(String, String)> {
        match self.0.refresh_token().await {
            Ok(tokens) => Some((tokens.access_token, self.0.client_id())),
            Err(e) => {
                log::debug!("[reports] the TIDAL token was not refreshed: {e}");
                None
            }
        }
    }
}
