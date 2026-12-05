use std::collections::{HashMap, HashSet};

use gpui_kit::*;
use sone_core::ErrorKind;
use tidal_client::save_for_later::SaveForLaterRef;

use crate::backend::AppState;

#[cfg(test)]
mod tests;

struct GlobalSavedForLater(Entity<SavedForLater>);

impl Global for GlobalSavedForLater {}

/// `refs` is `None` until the first load succeeds; `known` and `pending` hold what a page
/// showed and what the user changed meanwhile. `removed_references` stops a stale page from restoring a removal.
#[derive(Default)]
pub struct SavedForLater {
    refs: Option<HashSet<SaveForLaterRef>>,
    known: HashSet<SaveForLaterRef>,
    pending: HashMap<SaveForLaterRef, bool>,
    removed_references: HashSet<SaveForLaterRef>,
    is_loading: bool,
    _load_task: Option<Task<()>>,
}

impl SavedForLater {
    pub fn global(cx: &mut App) -> Entity<Self> {
        if let Some(global) = cx.try_global::<GlobalSavedForLater>() {
            return global.0.clone();
        }
        let saved = cx.new(|_| Self::default());
        cx.set_global(GlobalSavedForLater(saved.clone()));
        saved
    }

    pub fn contains(reference: &SaveForLaterRef, cx: &App) -> bool {
        cx.try_global::<GlobalSavedForLater>()
            .is_some_and(|global| global.0.read(cx).is_saved(reference))
    }

    pub fn is_loaded(&self) -> bool {
        self.refs.is_some()
    }

    pub fn count(&self) -> usize {
        self.refs.as_ref().map_or(0, HashSet::len)
    }

    pub fn is_saved(&self, reference: &SaveForLaterRef) -> bool {
        self.refs
            .as_ref()
            .is_some_and(|refs| refs.contains(reference))
    }

    #[cfg(test)]
    pub fn replace(
        &mut self,
        refs: impl IntoIterator<Item = SaveForLaterRef>,
        cx: &mut Context<Self>,
    ) {
        self.refs = Some(refs.into_iter().collect());
        cx.notify();
    }

    pub fn reset(&mut self, cx: &mut Context<Self>) {
        self.refs = None;
        self.known.clear();
        self.pending.clear();
        self.removed_references.clear();
        self.is_loading = false;
        self._load_task = None;
        cx.notify();
    }

    pub fn load_if_missing(&mut self, cx: &mut Context<Self>) {
        if self.refs.is_none() && !self.is_loading {
            self.load(cx);
        }
    }

    pub fn load(&mut self, cx: &mut Context<Self>) {
        let state = AppState::global(cx);
        let client = state.tidal_client.clone();
        let request = state.spawn(async move { client.get_save_for_later_ids().await });
        self.is_loading = true;
        self._load_task = Some(cx.spawn(async move |this, cx| {
            let result = request
                .await
                .and_then(|result| result.map_err(|e| e.log_safe()));
            this.update(cx, |this, cx| {
                this.is_loading = false;
                match result {
                    Ok(refs) => {
                        let mut loaded: HashSet<SaveForLaterRef> = refs.into_iter().collect();
                        loaded.extend(this.known.drain());
                        for (reference, is_saved) in this.pending.drain() {
                            match is_saved {
                                true => loaded.insert(reference),
                                false => loaded.remove(&reference),
                            };
                        }
                        this.refs = Some(loaded);
                        cx.notify();
                    }
                    Err(message) => log::warn!("[save-for-later] ids failed to load: {message}"),
                }
            })
            .ok();
        }));
    }

    pub fn note_present(
        &mut self,
        refs: impl IntoIterator<Item = SaveForLaterRef>,
        cx: &mut Context<Self>,
    ) {
        let refs = refs
            .into_iter()
            .filter(|reference| !self.removed_references.contains(reference));
        match self.refs.as_mut() {
            Some(current) => {
                let previous_count = current.len();
                current.extend(refs);
                if current.len() != previous_count {
                    cx.notify();
                }
            }
            None => self.known.extend(refs),
        }
    }

    fn apply(
        &mut self,
        reference: &SaveForLaterRef,
        is_saved: bool,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(refs) = self.refs.as_mut() else {
            return false;
        };
        let has_changed = match is_saved {
            true => refs.insert(reference.clone()),
            false => refs.remove(reference),
        };
        if has_changed {
            cx.notify();
        }
        has_changed
    }

    fn roll_back(
        &mut self,
        reference: &SaveForLaterRef,
        is_saved: bool,
        has_changed: bool,
        cx: &mut Context<Self>,
    ) {
        if self.refs.is_none() {
            self.pending.remove(reference);
        }
        if self.refs.is_some() && self.is_saved(reference) != is_saved {
            return;
        }
        if has_changed {
            self.apply(reference, !is_saved, cx);
        }
        if !is_saved {
            self.removed_references.remove(reference);
        }
    }

    /// The change shows at once and is undone if the request fails.
    pub fn set_saved(
        &mut self,
        reference: SaveForLaterRef,
        is_saved: bool,
        cx: &mut Context<Self>,
    ) -> Task<Result<(), ErrorKind>> {
        let has_changed = self.apply(&reference, is_saved, cx);
        if self.refs.is_none() {
            self.pending.insert(reference.clone(), is_saved);
        }
        match is_saved {
            true => self.removed_references.remove(&reference),
            false => self.removed_references.insert(reference.clone()),
        };
        let state = AppState::global(cx);
        let client = state.tidal_client.clone();
        let request_reference = reference.clone();
        let request = state.spawn_detached(async move {
            let refs = [request_reference];
            match is_saved {
                true => client.add_to_save_for_later(&refs).await,
                false => client.remove_from_save_for_later(&refs).await,
            }
        });
        cx.spawn(async move |this, cx| {
            let result = match request.await {
                Ok(Ok(())) => Ok(()),
                Ok(Err(error)) => {
                    log::warn!("[save-for-later] {}", error.log_safe());
                    Err(error.kind())
                }
                Err(message) => {
                    log::warn!("[save-for-later] {message}");
                    Err(ErrorKind::Internal)
                }
            };
            if result.is_err() {
                this.update(cx, |this, cx| {
                    this.roll_back(&reference, is_saved, has_changed, cx)
                })
                .ok();
            }
            result
        })
    }
}
