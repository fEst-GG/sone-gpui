use gpui_kit::*;

use super::device::SessionOrigin;
use super::{flatten, Login, Step};
use crate::auth::session::ClientCredentials;
use crate::auth::token_import::{import_session, read_pasted, PasteOutcome};
use crate::backend::AppState;

impl Login {
    pub(super) fn start_import(&mut self, cx: &mut Context<Self>) {
        let Some(inputs) = &self.inputs else {
            return;
        };
        if !matches!(self.step, Step::Idle) {
            return;
        }
        let (curl, response) = (inputs.curl_text(cx), inputs.response_text(cx));
        if curl.trim().is_empty() && response.trim().is_empty() {
            return;
        }
        self.import_error = None;
        let session = match read_pasted(&curl, &response) {
            Ok(PasteOutcome::Ready(session)) => session,
            Ok(PasteOutcome::Missing(message)) => {
                self.import_error = Some(message.into());
                cx.notify();
                return;
            }
            Err(message) => {
                self.fail_with(message, cx);
                return;
            }
        };
        self.error = None;
        self.step = Step::Importing;
        cx.notify();
        let credentials = ClientCredentials {
            client_id: session.client_id.clone(),
            client_secret: session.client_secret.clone(),
        };
        let client = AppState::global(cx).tidal_client.clone();
        let imported =
            AppState::global(cx).spawn(async move { import_session(&client, &session).await });
        self.poll_task = Some(cx.spawn(async move |this, cx| {
            let outcome = flatten(imported.await);
            this.update(cx, |this, cx| match outcome {
                Ok(tokens) => {
                    this.credentials = Some(credentials);
                    this.finish(tokens, SessionOrigin::Import, cx);
                }
                Err(error) => this.fail(error, cx),
            })
            .ok();
        }));
    }
}
