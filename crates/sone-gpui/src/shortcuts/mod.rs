use gpui_kit::*;
use serde_json::Value;

use crate::backend::AppState;

mod action;
mod bindings;
mod combo;
mod dismiss;
mod dispatch;
mod keystroke;
#[cfg(test)]
mod tests;

pub use action::{ActionId, ESCAPE, REGISTRY};
pub use bindings::{BindingError, Bindings};
pub use combo::KeyCombo;
pub use dismiss::{dismiss_overlay, dismiss_topmost, find_topmost_video, has_overlay};
pub use dispatch::{resolve, run};
pub use keystroke::parse_keystroke;

const STORAGE_KEY: &str = "sone.shortcuts.v2";

struct GlobalShortcuts(Entity<Shortcuts>);

impl Global for GlobalShortcuts {}

pub struct Shortcuts {
    bindings: Bindings,
}

pub struct BindingsChanged;

impl EventEmitter<BindingsChanged> for Shortcuts {}

impl Shortcuts {
    pub fn global(cx: &mut App) -> Entity<Self> {
        if let Some(global) = cx.try_global::<GlobalShortcuts>() {
            return global.0.clone();
        }
        let stored_bindings = load(cx);
        let shortcuts = cx.new(|_| Self {
            bindings: Bindings::from_json(stored_bindings.as_ref()),
        });
        cx.set_global(GlobalShortcuts(shortcuts.clone()));
        shortcuts
    }

    pub fn bindings(&self) -> &Bindings {
        &self.bindings
    }

    pub fn set_binding(
        &mut self,
        action: ActionId,
        combo: Option<KeyCombo>,
        cx: &mut Context<Self>,
    ) -> Result<(), BindingError> {
        self.bindings.set(action, combo)?;
        self.persist(cx);
        Ok(())
    }

    #[allow(dead_code)]
    pub fn reset_binding(
        &mut self,
        action: ActionId,
        cx: &mut Context<Self>,
    ) -> Result<(), BindingError> {
        self.bindings.reset(action)?;
        self.persist(cx);
        Ok(())
    }

    pub fn reset_all(&mut self, cx: &mut Context<Self>) {
        self.bindings = Bindings::default();
        self.persist(cx);
    }

    fn persist(&self, cx: &mut Context<Self>) {
        let store = AppState::global(cx).collection.store().clone();
        if let Err(error) = store.set_preference(STORAGE_KEY, &self.bindings.to_json()) {
            log::warn!("[shortcuts] {error}");
        }
        cx.emit(BindingsChanged);
        cx.notify();
    }
}

fn load(cx: &App) -> Option<Value> {
    let store = AppState::global(cx).collection.store().clone();
    store.preference(STORAGE_KEY).unwrap_or_else(|error| {
        log::warn!("[shortcuts] {error}");
        None
    })
}
