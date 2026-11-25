mod advanced;
mod credentials;
mod device;
mod help;
mod import;
mod methods;
#[cfg(test)]
mod tests;
mod view;

use gpui_kit::*;
use sone_core::SoneError;

use super::session::ClientCredentials;
use advanced::Inputs;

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
    TokenImport,
}

pub struct Login {
    step: Step,
    view: View,
    method: Method,
    has_defaults: bool,
    error: Option<SharedString>,
    has_credential_error: bool,
    import_error: Option<SharedString>,
    is_help_open: bool,
    inputs: Option<Inputs>,
    credentials: Option<ClientCredentials>,
    poll_task: Option<Task<()>>,
}

impl EventEmitter<SignedIn> for Login {}

impl Login {
    pub fn new() -> Self {
        let has_defaults = tidal_client::embedded_config::has_stream_keys();
        Self {
            step: Step::Idle,
            view: match has_defaults {
                true => View::Simple,
                false => View::Advanced,
            },
            method: Method::DeviceCode,
            has_defaults,
            error: None,
            has_credential_error: false,
            import_error: None,
            is_help_open: false,
            inputs: None,
            credentials: None,
            poll_task: None,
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
        self.step = Step::Idle;
        self.has_credential_error = false;
        self.error = Some(message.into());
        cx.notify();
    }

    fn cancel(&mut self, cx: &mut Context<Self>) {
        self.poll_task = None;
        self.credentials = None;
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
