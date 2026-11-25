use sone_core::SoneError;
use tidal_client::tidal_api::{AuthTokens, TidalClient};

const IMPORTED_ACCESS_LIFETIME_SECS: u64 = 86400;

#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub(super) struct PastedTokens {
    pub(super) client_id: Option<String>,
    pub(super) client_secret: Option<String>,
    pub(super) refresh_token: Option<String>,
    pub(super) access_token: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct ImportedSession {
    pub(super) client_id: String,
    pub(super) client_secret: String,
    pub(super) refresh_token: String,
    pub(super) access_token: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum PasteOutcome {
    Ready(ImportedSession),
    Missing(&'static str),
}

fn extract_form_value(text: &str, key: &str) -> Option<String> {
    let pattern = format!("{key}=");
    let start = text.match_indices(&pattern).find_map(|(index, _)| {
        let before = text[..index].chars().next_back();
        before
            .is_none_or(|c| !(c.is_alphanumeric() || c == '_'))
            .then_some(index + pattern.len())
    })?;
    let rest = &text[start..];
    let end = rest
        .find(|c: char| matches!(c, '&' | '"' | '\'') || c.is_whitespace())
        .unwrap_or(rest.len());
    let value = &rest[..end];
    (!value.is_empty()).then(|| value.to_string())
}

fn extract_json_value(text: &str, key: &str) -> Option<String> {
    for quote in ['"', '\''] {
        let pattern = format!("{quote}{key}{quote}");
        let Some(key_position) = text.find(&pattern) else {
            continue;
        };
        let after_key = text[key_position + pattern.len()..].trim_start();
        let Some(rest) = after_key
            .strip_prefix(':')
            .or_else(|| after_key.strip_prefix('='))
        else {
            continue;
        };
        let rest = rest.trim_start();
        for value_quote in ['"', '\''] {
            let Some(quoted) = rest.strip_prefix(value_quote) else {
                continue;
            };
            if let Some(end) = quoted.find(value_quote).filter(|end| *end > 0) {
                return Some(quoted[..end].to_string());
            }
        }
    }
    None
}

pub(super) fn parse_token_data(raw_text: &str) -> Result<PastedTokens, String> {
    let text = raw_text.trim();
    let form_or_json = |key: &str| extract_form_value(text, key).or(extract_json_value(text, key));
    let pasted_tokens = PastedTokens {
        client_id: form_or_json("client_id"),
        client_secret: form_or_json("client_secret"),
        refresh_token: form_or_json("refresh_token"),
        access_token: extract_json_value(text, "access_token"),
    };
    if pasted_tokens.client_id.is_none()
        && pasted_tokens.refresh_token.is_none()
        && pasted_tokens.access_token.is_none()
    {
        return Err("Could not find any credentials or tokens in the pasted text.".into());
    }
    Ok(pasted_tokens)
}

pub(super) fn read_pasted(curl: &str, response: &str) -> Result<PasteOutcome, String> {
    let (curl, response) = (curl.trim(), response.trim());
    let mut merged_tokens = PastedTokens::default();
    if !curl.is_empty() {
        merged_tokens = parse_token_data(curl)?;
    }
    if !response.is_empty() {
        let response_tokens = parse_token_data(response)?;
        merged_tokens.access_token = response_tokens.access_token.or(merged_tokens.access_token);
        merged_tokens.refresh_token = response_tokens
            .refresh_token
            .or(merged_tokens.refresh_token);
        merged_tokens.client_id = merged_tokens.client_id.or(response_tokens.client_id);
    }
    let Some(client_id) = merged_tokens.client_id else {
        return Ok(PasteOutcome::Missing(
            "Could not find a Client ID. Make sure you pasted the cURL command.",
        ));
    };
    if merged_tokens.refresh_token.is_none() && merged_tokens.access_token.is_none() {
        return Ok(PasteOutcome::Missing(
            "No session tokens found. Make sure you pasted the Response body (JSON) from the token request.",
        ));
    }
    Ok(PasteOutcome::Ready(ImportedSession {
        client_id,
        client_secret: merged_tokens.client_secret.unwrap_or_default(),
        refresh_token: merged_tokens.refresh_token.unwrap_or_default(),
        access_token: merged_tokens.access_token,
    }))
}

pub(super) async fn import_session(
    client: &TidalClient,
    session: &ImportedSession,
) -> Result<AuthTokens, SoneError> {
    if session.client_id.is_empty() || session.refresh_token.is_empty() {
        return Err(SoneError::NotConfigured(
            "Client ID and refresh token are required".into(),
        ));
    }
    client.set_credentials(&session.client_id, &session.client_secret);
    let make_tokens = |access_token: String, expires_in: u64| AuthTokens {
        access_token,
        refresh_token: session.refresh_token.clone(),
        expires_in,
        token_type: "Bearer".into(),
        user_id: None,
        issued_at_secs: None,
    };
    match session
        .access_token
        .as_deref()
        .filter(|token| !token.is_empty())
    {
        Some(access_token) => {
            let tokens = make_tokens(access_token.to_string(), IMPORTED_ACCESS_LIFETIME_SECS);
            client.set_tokens(Some(tokens.clone()));
            let tokens = AuthTokens {
                user_id: client.get_session_info().await.ok(),
                ..tokens
            };
            client.set_tokens(Some(tokens.clone()));
            Ok(tokens)
        }
        None => {
            client.set_tokens(Some(make_tokens(String::new(), 0)));
            let tokens = client.refresh_token().await?;
            if let Err(e) = client.get_session_info().await {
                log::warn!("[login] the session country was not refreshed: {e}");
            }
            Ok(tokens)
        }
    }
}

#[cfg(test)]
mod tests {
    use fake_tidal::FakeTidal;
    use sone_net::proxy::{plan, HostCaps};
    use sone_net::proxy_http::ProxiedHttp;
    use sone_net::ProxySettings;
    use tidal_client::tidal_api::BaseUrls;

    use super::*;

    const CURL: &str = r#"curl 'https://auth.tidal.com/v1/oauth2/token' --data-raw 'client_id=web-id&client_secret=web-secret&refresh_token=old-refresh&grant_type=refresh_token'"#;
    const RESPONSE: &str =
        r#"{"access_token":"new-access","refresh_token":"new-refresh","user_id":1}"#;

    fn make_session(access_token: Option<&str>, refresh_token: &str) -> ImportedSession {
        ImportedSession {
            client_id: "client".into(),
            client_secret: "secret".into(),
            refresh_token: refresh_token.into(),
            access_token: access_token.map(str::to_string),
        }
    }

    async fn connect(server: &FakeTidal) -> TidalClient {
        let caps = HostCaps::assume_all_present();
        let direct_plan = plan(&ProxySettings::default(), &caps).unwrap();
        TidalClient::with_base_urls(
            ProxiedHttp::from_plan(&direct_plan, &caps),
            BaseUrls {
                auth: server.url("/auth"),
                api_v1: server.url("/v1"),
                api_v2: server.url("/v2"),
                openapi: server.url("/openapi"),
            },
        )
    }

    #[test]
    fn a_curl_command_gives_the_client_and_the_refresh_token() {
        let pasted_tokens = parse_token_data(CURL).unwrap();

        assert_eq!(
            pasted_tokens,
            PastedTokens {
                client_id: Some("web-id".into()),
                client_secret: Some("web-secret".into()),
                refresh_token: Some("old-refresh".into()),
                access_token: None,
            }
        );
    }

    #[test]
    fn a_key_inside_a_longer_name_is_not_taken() {
        let pasted_tokens = parse_token_data("old_refresh_token=aaa&refresh_token=bbb").unwrap();

        assert_eq!(pasted_tokens.refresh_token.as_deref(), Some("bbb"));
    }

    #[test]
    fn a_json_body_gives_the_tokens_in_either_quote_style() {
        let double = parse_token_data(RESPONSE).unwrap();
        let single = parse_token_data("{'access_token' : 'a', 'refresh_token':'r'}").unwrap();

        assert_eq!(double.access_token.as_deref(), Some("new-access"));
        assert_eq!(double.refresh_token.as_deref(), Some("new-refresh"));
        assert_eq!(single.access_token.as_deref(), Some("a"));
        assert_eq!(single.refresh_token.as_deref(), Some("r"));
    }

    #[test]
    fn text_without_credentials_is_refused() {
        assert_eq!(
            parse_token_data("nothing useful"),
            Err("Could not find any credentials or tokens in the pasted text.".into())
        );
    }

    #[test]
    fn the_response_tokens_win_over_the_curl_ones() {
        let outcome = read_pasted(CURL, RESPONSE).unwrap();

        assert_eq!(
            outcome,
            PasteOutcome::Ready(ImportedSession {
                client_id: "web-id".into(),
                client_secret: "web-secret".into(),
                refresh_token: "new-refresh".into(),
                access_token: Some("new-access".into()),
            })
        );
    }

    #[test]
    fn a_missing_client_or_missing_tokens_is_explained() {
        let without_client = read_pasted("", RESPONSE).unwrap();
        let without_tokens = read_pasted("client_id=web-id", "").unwrap();

        assert_eq!(
            without_client,
            PasteOutcome::Missing(
                "Could not find a Client ID. Make sure you pasted the cURL command."
            )
        );
        assert_eq!(
            without_tokens,
            PasteOutcome::Missing(
                "No session tokens found. Make sure you pasted the Response body (JSON) from the token request."
            )
        );
    }

    #[tokio::test]
    async fn an_access_token_is_used_as_it_is_and_the_user_is_looked_up() {
        let server = FakeTidal::start().await;
        server.state().access_token = "pasted-access".into();
        let client = connect(&server).await;

        let tokens = import_session(&client, &make_session(Some("pasted-access"), "refresh"))
            .await
            .unwrap();

        assert_eq!(tokens.access_token, "pasted-access");
        assert_eq!(tokens.user_id, Some(1));
        assert!(server.requests_to("POST", "/auth/token").is_empty());
    }

    #[tokio::test]
    async fn a_refresh_token_alone_is_exchanged_for_an_access_token() {
        let server = FakeTidal::start().await;
        let client = connect(&server).await;

        let tokens = import_session(&client, &make_session(None, "refresh"))
            .await
            .unwrap();

        assert_eq!(tokens.access_token, "token-1");
        assert_eq!(tokens.refresh_token, "refresh");
        assert_eq!(server.requests_to("POST", "/auth/token").len(), 1);
    }

    #[tokio::test]
    async fn a_refused_refresh_token_is_an_error() {
        let server = FakeTidal::start().await;
        let client = connect(&server).await;

        let result = import_session(&client, &make_session(None, "wrong")).await;

        assert!(matches!(result, Err(SoneError::SessionExpired { .. })));
    }

    #[tokio::test]
    async fn an_empty_refresh_token_is_refused_before_any_request() {
        let server = FakeTidal::start().await;
        let client = connect(&server).await;

        let result = import_session(&client, &make_session(Some("access"), "")).await;

        assert!(matches!(result, Err(SoneError::NotConfigured(_))));
        assert!(server.requests().is_empty());
    }
}
