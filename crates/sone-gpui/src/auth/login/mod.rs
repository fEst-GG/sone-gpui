mod advanced;
mod credentials;
mod device;
mod help;
mod import;
mod methods;
mod pkce;
mod redirect_form;
mod simple_view;
#[cfg(test)]
mod tests;
mod view;

use std::time::Duration;

use gpui_kit::*;
use sone_core::SoneError;
use tidal_client::embedded_config;

use super::session::ClientCredentials;
use advanced::Inputs;
use pkce::PkceAttempt;
use simple_view::SimpleTabs;

pub struct SignedIn {
    pub user_id: Option<u64>,
}

enum Step {
    Idle,
    CodeRequest,
    DevicePending {
        user_code: SharedString,
        verification_uri: SharedString,
    },
    DeviceExpired,
    PkcePending,
    CodeExchange,
    Importing,
    TokenExchange,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum View {
    Simple,
    Advanced,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Method {
    DeviceCode,
    Pkce,
    TokenImport,
}

pub struct Login {
    step: Step,
    view: View,
    simple_tabs: SimpleTabs,
    method: Method,
    has_defaults: bool,
    error: Option<SharedString>,
    has_credential_error: bool,
    import_error: Option<SharedString>,
    is_help_open: bool,
    inputs: Option<Inputs>,
    credentials: Option<ClientCredentials>,
    pkce_attempt: Option<PkceAttempt>,
    poll_task: Option<Task<()>>,
    poll_interval: Duration,
}

impl EventEmitter<SignedIn> for Login {}

impl Login {
    pub fn new() -> Self {
        let has_pkce_keys = embedded_config::has_pkce_keys();
        let has_defaults = has_pkce_keys || embedded_config::has_stream_keys();
        Self {
            step: Step::Idle,
            view: match has_defaults {
                true => View::Simple,
                false => View::Advanced,
            },
            simple_tabs: SimpleTabs::new(has_pkce_keys),
            method: Method::DeviceCode,
            has_defaults,
            error: None,
            has_credential_error: false,
            import_error: None,
            is_help_open: false,
            inputs: None,
            credentials: None,
            pkce_attempt: None,
            poll_task: None,
            poll_interval: Duration::ZERO,
        }
    }

    fn fail(&mut self, error: SoneError, cx: &mut Context<Self>) {
        let has_credential_error = is_credential_related(&error);
        self.fail_with(error.to_string(), cx);
        self.has_credential_error = has_credential_error;
    }

    fn fail_with(&mut self, message: String, cx: &mut Context<Self>) {
        self.poll_task = None;
        self.credentials = None;
        self.pkce_attempt = None;
        self.step = Step::Idle;
        self.has_credential_error = false;
        self.error = Some(message.into());
        cx.notify();
    }

    fn cancel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.set_redirect_url(String::new(), window, cx);
        self.poll_task = None;
        self.credentials = None;
        self.pkce_attempt = None;
        self.step = Step::Idle;
        self.error = None;
        self.has_credential_error = false;
        cx.notify();
    }

    fn show_view(&mut self, view: View, cx: &mut Context<Self>) {
        self.view = view;
        self.error = None;
        self.has_credential_error = false;
        cx.notify();
    }

    fn show_method(&mut self, method: Method, cx: &mut Context<Self>) {
        self.method = method;
        self.error = None;
        self.import_error = None;
        cx.notify();
    }
}

fn flatten<T>(result: Result<Result<T, SoneError>, String>) -> Result<T, SoneError> {
    result.map_err(SoneError::Interrupted)?
}

fn is_credential_related(error: &SoneError) -> bool {
    match error {
        SoneError::Api { status, body } => {
            let body = body.to_lowercase();
            matches!(status, 401 | 403)
                || body.contains("invalid_client")
                || body.contains("unauthorized")
                || (body.contains("client") && body.contains("not found"))
        }
        _ => false,
    }
}
