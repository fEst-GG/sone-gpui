use serde::Deserialize;
use sone_core::{describe_json_error, SoneError};

use super::transport::check_status;
use super::TidalClient;

#[derive(Deserialize)]
struct Connection {
    url: String,
}

impl TidalClient {
    pub async fn get_streaming_privileges_url(&self) -> Result<String, SoneError> {
        let session_id = self.session_id();
        let response = self
            .execute(|client| {
                let request = client.post(format!("{}/rt/connect", self.base_urls.api_v1));
                match &session_id {
                    Some(session_id) => request.query(&[("sessionId", session_id.as_str())]),
                    None => request,
                }
            })
            .await?;
        let body = check_status(response).await?;
        let connection: Connection =
            serde_json::from_str(&body).map_err(|e| SoneError::Parse(describe_json_error(&e)))?;
        Ok(connection.url)
    }
}

#[cfg(test)]
mod tests {
    use fake_tidal::FakeTidal;

    use super::super::test_support::connect;

    #[tokio::test]
    async fn the_socket_url_is_requested_with_the_session_id_from_the_session_info() {
        let server = FakeTidal::start().await;
        let client = connect(&server, "token-0");
        client.get_session_info().await.unwrap();

        let url = client.get_streaming_privileges_url().await.unwrap();

        assert_eq!(url, server.socket().url());
        let requests = server.requests_to("POST", "/v1/rt/connect");
        assert_eq!(requests.len(), 1);
        assert_eq!(requests[0].query("sessionId"), "own-session");
        assert_eq!(client.session_id().as_deref(), Some("own-session"));
    }

    #[tokio::test]
    async fn a_session_response_without_an_id_keeps_the_known_one() {
        let server = FakeTidal::start().await;
        let client = connect(&server, "token-0");
        client.get_session_info().await.unwrap();
        server.state().session_id = None;

        client.get_session_info().await.unwrap();

        assert_eq!(client.session_id().as_deref(), Some("own-session"));
    }

    #[tokio::test]
    async fn the_session_id_is_forgotten_on_sign_out() {
        let server = FakeTidal::start().await;
        let client = connect(&server, "token-0");
        client.get_session_info().await.unwrap();

        client.set_tokens(None);

        assert_eq!(client.session_id(), None);
    }
}
