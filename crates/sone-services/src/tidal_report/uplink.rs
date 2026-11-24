use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;

use super::event::{self, SendOutcome, SessionEvent};
use super::now_ms;
use super::queue::ReportQueue;

#[async_trait]
pub trait TokenSource: Send + Sync {
    async fn token_snapshot(&self) -> Option<(String, String)>;
    async fn refresh_snapshot(&self) -> Option<(String, String)>;
}

pub(super) struct Uplink {
    pub(super) tokens: Arc<dyn TokenSource>,
    pub(super) queue: ReportQueue,
    pub(super) http: sone_net::proxy_http::ProxiedHttp,
}

impl Uplink {
    /// Build a frozen message body for an event using current JWT claims.
    pub(super) async fn build_body(&self, ev: &SessionEvent) -> Option<String> {
        let (access_token, _) = self.tokens.token_snapshot().await?;
        let claims = event::parse_claims(&access_token);
        Some(event::build_body(ev, &claims))
    }

    /// POST a batch (bodies with prior attempt counts); queue again or drop on failure.
    pub(super) async fn post_events(&self, items: Vec<(String, u32)>) {
        if items.is_empty() {
            return;
        }
        let bodies: Vec<String> = items.iter().map(|(b, _)| b.clone()).collect();

        let Some((access_token, client_id)) = self.tokens.token_snapshot().await else {
            self.queue.requeue(items).await;
            return;
        };

        match self.try_post(&bodies, &access_token, &client_id).await {
            SendOutcome::Accepted => {
                log::debug!(
                    "tidal-report: {} event(s) accepted by ec.tidal.com",
                    bodies.len()
                )
            }
            SendOutcome::SenderFault => {
                log::warn!(
                    "tidal-report: {} event(s) rejected (SenderFault), dropping",
                    bodies.len()
                );
            }
            SendOutcome::Retryable => self.queue.requeue(items).await,
            SendOutcome::AuthFailed => {
                if let Some((token, cid)) = self.tokens.refresh_snapshot().await {
                    match self.try_post(&bodies, &token, &cid).await {
                        SendOutcome::Accepted => {}
                        SendOutcome::SenderFault => {
                            log::warn!("tidal-report: rejected after refresh, dropping");
                        }
                        _ => self.queue.requeue(items).await,
                    }
                } else {
                    self.queue.requeue(items).await;
                }
            }
        }
    }

    async fn try_post(
        &self,
        bodies: &[String],
        access_token: &str,
        client_id: &str,
    ) -> SendOutcome {
        let now = now_ms();
        let events: Vec<(String, String)> = bodies
            .iter()
            .map(|b| {
                (
                    b.clone(),
                    event::build_headers(client_id, access_token, now),
                )
            })
            .collect();
        let form = event::sqs_form(&events);
        let http = match self.http.client() {
            Ok(c) => c,
            // Queue again rather than drop: the play happened, only the proxy is
            // unusable right now.
            Err(e) => {
                log::debug!("tidal-report: proxy blocked, requeueing ({})", e.cause);
                return SendOutcome::Retryable;
            }
        };

        let send = http
            .post(event::EC_URL)
            .header("Authorization", format!("Bearer {access_token}"))
            .form(&form)
            .send();
        match tokio::time::timeout(Duration::from_secs(10), send).await {
            Ok(Ok(resp)) => {
                let status = resp.status();
                let body = resp.text().await.unwrap_or_default();
                log::debug!("tidal-report: POST {} -> {status}", event::EC_URL);
                event::classify(status, &body)
            }
            Ok(Err(e)) => {
                log::debug!("tidal-report: POST failed: {e}");
                SendOutcome::Retryable
            }
            Err(_) => {
                log::debug!("tidal-report: POST timed out");
                SendOutcome::Retryable
            }
        }
    }
}
