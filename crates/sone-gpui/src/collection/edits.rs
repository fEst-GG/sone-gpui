use std::future::Future;

use gpui_kit::*;
use serde_json::Value;
use sone_core::ErrorKind;
use sone_store::OfflineCollection;
use sone_sync::{Collection, CollectionError, CollectionKind};
use tidal_client::tidal_api::FavoriteKind;

use super::{describe_failure, Library};
use crate::backend::AppState;
use crate::offline::Downloads;
use crate::offline_device::OfflineDevice;
use crate::toast::{ToastKind, Toaster};

impl Library {
    pub fn set_favorite(
        &mut self,
        kind: FavoriteKind,
        id: &str,
        item: Option<Value>,
        is_favorite: bool,
        cx: &mut Context<Self>,
    ) -> Task<Result<(), ErrorKind>> {
        let is_loved_track_download = is_favorite
            && kind == FavoriteKind::Track
            && Downloads::try_global(cx).is_some_and(|downloads| {
                downloads
                    .read(cx)
                    .is_enabled(&OfflineCollection::LovedTracks)
            });
        if is_loved_track_download {
            OfflineDevice::register(cx);
        }
        let ids = self.favorite_ids.entry(kind).or_default();
        if is_favorite {
            ids.insert(id.to_string());
        } else {
            ids.remove(id);
        }
        cx.notify();
        let collection = self.collection.clone();
        let change = collection.plan_favorite(kind, id, item, is_favorite);
        let edit = AppState::global(cx)
            .spawn_detached(async move { collection.apply_favorite(change).await });
        cx.spawn(async move |this, cx| {
            let result = to_outcome(edit.await);
            if result.is_err() {
                this.update(cx, |this, cx| {
                    this.reload(CollectionKind::Favorites(kind), cx)
                })
                .ok();
            }
            result
        })
    }

    pub fn run_edit<T: Send + 'static, F>(
        &self,
        edit: impl FnOnce(Collection) -> F,
        cx: &App,
    ) -> Task<Result<T, ErrorKind>>
    where
        F: Future<Output = Result<T, CollectionError>> + Send + 'static,
    {
        let edit = AppState::global(cx).spawn_detached(edit(self.collection.clone()));
        cx.spawn(async move |_| to_outcome(edit.await))
    }
}

fn to_outcome<T>(result: Result<Result<T, CollectionError>, String>) -> Result<T, ErrorKind> {
    match result {
        Ok(Ok(value)) => Ok(value),
        Ok(Err(error)) => {
            log::warn!("[library] {error}");
            Err(error.kind())
        }
        Err(message) => {
            log::warn!("[library] {message}");
            Err(ErrorKind::Internal)
        }
    }
}

pub fn toggle_favorite(
    kind: FavoriteKind,
    id: &str,
    item: Option<Value>,
    failure_message: &'static str,
    cx: &mut App,
) {
    run_toggle(kind, id, item, failure_message, None, cx);
}

pub fn toggle_favorite_with_notice(
    kind: FavoriteKind,
    id: &str,
    item: Option<Value>,
    failure_message: &'static str,
    notices: (&'static str, &'static str),
    cx: &mut App,
) {
    run_toggle(kind, id, item, failure_message, Some(notices), cx);
}

fn run_toggle(
    kind: FavoriteKind,
    id: &str,
    item: Option<Value>,
    failure_message: &'static str,
    notices: Option<(&'static str, &'static str)>,
    cx: &mut App,
) {
    let library = Library::global(cx);
    let (task, is_favorite) = library.update(cx, |library, cx| {
        let is_favorite = !library.is_favorite(kind, id);
        (
            library.set_favorite(kind, id, item, is_favorite, cx),
            is_favorite,
        )
    });
    cx.spawn(async move |cx| match task.await {
        Err(kind) => cx.update(|cx| show_failure(kind, failure_message, cx)),
        Ok(()) => {
            if let Some((added, removed)) = notices {
                let message = if is_favorite { added } else { removed };
                cx.update(|cx| Toaster::show(message, ToastKind::Success, cx));
            }
        }
    })
    .detach();
}

pub fn show_failure(kind: ErrorKind, message: &'static str, cx: &mut App) {
    if let Some(message) = describe_failure(kind, message) {
        Toaster::show(message, ToastKind::Error, cx);
    }
}
