use std::future::Future;
use std::sync::Arc;

use gpui_kit::*;
use serde_json::Value;
use sone_core::SoneError;
use tidal_client::tidal_api::TidalClient;
use tokio::sync::Mutex;

use crate::backend::AppState;

#[derive(Debug, Clone, PartialEq)]
pub struct PageError {
    pub status: Option<u16>,
    pub message: String,
}

impl PageError {
    pub fn is_not_found(&self) -> bool {
        self.status == Some(404)
    }
}

impl From<SoneError> for PageError {
    fn from(error: SoneError) -> Self {
        match &error {
            SoneError::Api { status, body } => Self {
                status: Some(*status),
                message: api_body_detail(body),
            },
            other => Self {
                status: None,
                message: other.to_string(),
            },
        }
    }
}

impl From<serde_json::Error> for PageError {
    fn from(error: serde_json::Error) -> Self {
        error.to_string().into()
    }
}

impl From<String> for PageError {
    fn from(message: String) -> Self {
        Self {
            status: None,
            message,
        }
    }
}

fn api_body_detail(body: &str) -> String {
    let Ok(parsed) = serde_json::from_str::<Value>(body) else {
        return body.to_string();
    };
    if let Some(message) = parsed.get("userMessage").and_then(Value::as_str) {
        if !message.is_empty() {
            return message.to_string();
        }
    }
    let details: Vec<&str> = parsed
        .get("errors")
        .and_then(Value::as_array)
        .map(|errors| {
            errors
                .iter()
                .filter_map(|error| {
                    error
                        .get("detail")
                        .or_else(|| error.get("title"))
                        .and_then(Value::as_str)
                })
                .filter(|detail| !detail.is_empty())
                .collect()
        })
        .unwrap_or_default();
    if details.is_empty() {
        body.to_string()
    } else {
        details.join("\n")
    }
}

pub enum Load<T> {
    Loading,
    Ready(T),
    Failed(PageError),
}

impl<T> Load<T> {
    pub fn from_result(result: Result<T, PageError>) -> Self {
        match result {
            Ok(value) => Load::Ready(value),
            Err(error) => Load::Failed(error),
        }
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use sone_core::SoneError;

    use super::PageError;

    #[test]
    fn api_errors_keep_their_status_and_show_the_server_detail() {
        let body = json!({ "errors": [{ "detail": "Album not found" }] }).to_string();
        let error = PageError::from(SoneError::Api { status: 404, body });
        assert!(error.is_not_found());
        assert_eq!(error.message, "Album not found");
        let plain = PageError::from(SoneError::Api {
            status: 500,
            body: "boom".into(),
        });
        assert!(!plain.is_not_found());
        assert_eq!(plain.message, "boom");
        assert_eq!(PageError::from(SoneError::NotAuthenticated).status, None);
    }
}

pub type Client = Arc<Mutex<TidalClient>>;

macro_rules! to_json {
    ($result:expr) => {
        $result
            .map_err($crate::pages::loading::PageError::from)
            .and_then(|value| serde_json::to_value(value).map_err(|e| e.to_string().into()))
    };
}

pub(crate) use to_json;

pub fn request<V, F>(
    cx: &mut Context<V>,
    work: impl FnOnce(Client) -> F + Send + 'static,
    apply: impl FnOnce(&mut V, Result<Value, PageError>, &mut Context<V>) + 'static,
) -> Task<()>
where
    V: 'static,
    F: Future<Output = Result<Value, PageError>> + Send + 'static,
{
    cx.spawn(async move |this, cx| {
        let response = cx.read_global(|state: &AppState, _| {
            let client = state.tidal_client.clone();
            state.spawn(work(client))
        });
        let result = response
            .await
            .map_err(PageError::from)
            .and_then(|result| result);
        this.update(cx, |this, cx| apply(this, result, cx)).ok();
    })
}

#[derive(Clone, Copy, Default)]
pub struct CurrentUser(pub Option<u64>);

impl Global for CurrentUser {}
