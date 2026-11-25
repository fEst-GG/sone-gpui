use std::collections::{HashMap, HashSet};

use serde_json::{Map, Value};

use super::action::{is_reserved, ActionId, REGISTRY};
use super::combo::KeyCombo;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BindingError {
    Fixed,
    Reserved,
    Taken(ActionId),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bindings {
    combos: HashMap<ActionId, Option<KeyCombo>>,
}

impl Default for Bindings {
    fn default() -> Self {
        Self {
            combos: REGISTRY
                .iter()
                .map(|meta| (meta.id, Some(meta.default.clone())))
                .collect(),
        }
    }
}

impl Bindings {
    pub fn from_json(value: Option<&Value>) -> Self {
        let Some(stored_bindings) = value.and_then(Value::as_object) else {
            return Self::default();
        };
        let mut bindings = Self::default();
        let mut claimed_combos: HashSet<KeyCombo> = REGISTRY
            .iter()
            .filter(|meta| meta.is_fixed)
            .map(|meta| meta.default.clone())
            .collect();
        let mut pending_actions = Vec::new();
        for meta in REGISTRY.iter().filter(|meta| !meta.is_fixed) {
            match stored_bindings.get(meta.key) {
                Some(Value::Null) => {
                    bindings.combos.insert(meta.id, None);
                }
                Some(value) => match parse_combo(value) {
                    Some(combo) if !is_reserved(&combo) && claimed_combos.insert(combo.clone()) => {
                        bindings.combos.insert(meta.id, Some(combo));
                    }
                    _ => pending_actions.push(meta),
                },
                None => pending_actions.push(meta),
            }
        }
        for meta in pending_actions {
            let is_free = !claimed_combos.contains(&meta.default) && !is_reserved(&meta.default);
            let combo = is_free.then(|| meta.default.clone());
            if let Some(combo) = &combo {
                claimed_combos.insert(combo.clone());
            }
            bindings.combos.insert(meta.id, combo);
        }
        bindings
    }

    pub fn to_json(&self) -> Value {
        let map: Map<String, Value> = REGISTRY
            .iter()
            .filter(|meta| !meta.is_fixed)
            .map(|meta| {
                let value = match self.get(meta.id) {
                    Some(combo) => serde_json::to_value(combo).unwrap_or(Value::Null),
                    None => Value::Null,
                };
                (meta.key.to_string(), value)
            })
            .collect();
        Value::Object(map)
    }

    pub fn get(&self, action: ActionId) -> Option<&KeyCombo> {
        self.combos.get(&action)?.as_ref()
    }

    pub fn find_action(&self, combo: &KeyCombo) -> Option<ActionId> {
        REGISTRY
            .iter()
            .find(|meta| self.get(meta.id) == Some(combo))
            .map(|meta| meta.id)
    }

    pub fn set(&mut self, action: ActionId, combo: Option<KeyCombo>) -> Result<(), BindingError> {
        if action.meta().is_fixed {
            return Err(BindingError::Fixed);
        }
        if let Some(combo) = &combo {
            if is_reserved(combo) {
                return Err(BindingError::Reserved);
            }
            if let Some(owner) = self.find_action(combo).filter(|owner| *owner != action) {
                return Err(BindingError::Taken(owner));
            }
        }
        self.combos.insert(action, combo);
        Ok(())
    }

    pub fn reset(&mut self, action: ActionId) -> Result<(), BindingError> {
        self.set(action, Some(action.meta().default.clone()))
    }
}

fn parse_combo(value: &Value) -> Option<KeyCombo> {
    serde_json::from_value(value.clone()).ok()
}
