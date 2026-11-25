use std::collections::HashMap;
use std::hash::Hash;
use std::rc::{Rc, Weak};

use gpui_kit::{EntityId, SharedString};

pub(super) struct UsageToken {
    _handle: Rc<()>,
}

pub(super) struct UsageRegistry<K> {
    handles: HashMap<K, Weak<()>>,
}

impl<K> Default for UsageRegistry<K> {
    fn default() -> Self {
        Self {
            handles: HashMap::new(),
        }
    }
}

impl<K: Eq + Hash> UsageRegistry<K> {
    pub(super) fn acquire(&mut self, key: K) -> UsageToken {
        let slot = self.handles.entry(key).or_default();
        let handle = slot.upgrade().unwrap_or_default();
        *slot = Rc::downgrade(&handle);
        UsageToken { _handle: handle }
    }

    pub(super) fn contains(&self, key: &K) -> bool {
        self.handles
            .get(key)
            .is_some_and(|handle| handle.strong_count() > 0)
    }

    fn is_used(&self) -> bool {
        self.handles
            .values()
            .any(|handle| handle.strong_count() > 0)
    }

    fn used_keys(&self) -> Vec<K>
    where
        K: Clone,
    {
        self.handles
            .iter()
            .filter(|(_, handle)| handle.strong_count() > 0)
            .map(|(key, _)| key.clone())
            .collect()
    }

    pub(super) fn take_released(&mut self) -> Vec<K> {
        self.handles
            .extract_if(|_, handle| handle.strong_count() == 0)
            .map(|(key, _)| key)
            .collect()
    }
}

#[derive(Default)]
pub(super) struct ShownKeys(HashMap<SharedString, UsageRegistry<EntityId>>);

impl ShownKeys {
    pub(super) fn acquire(&mut self, key: &SharedString, view_id: EntityId) -> UsageToken {
        self.0.entry(key.clone()).or_default().acquire(view_id)
    }

    pub(super) fn contains(&self, key: &SharedString) -> bool {
        self.0.get(key).is_some_and(UsageRegistry::is_used)
    }

    pub(super) fn view_ids(&self, key: &SharedString) -> Vec<EntityId> {
        let views = self.0.get(key);
        views.map_or_else(Vec::new, UsageRegistry::used_keys)
    }

    pub(super) fn take_released(&mut self) -> Vec<SharedString> {
        let mut released_keys = Vec::new();
        self.0.retain(|key, views| {
            views.take_released();
            let is_used = views.is_used();
            if !is_used {
                released_keys.push(key.clone());
            }
            is_used
        });
        released_keys
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::{AppContext, SharedString, TestAppContext};

    use super::{ShownKeys, UsageRegistry};

    #[gpui_kit::test]
    fn a_key_is_shown_only_by_the_views_that_hold_a_token_for_it(cx: &mut TestAppContext) {
        let view_ids = [(); 2].map(|_| cx.new(|_| ()).entity_id());
        let key = SharedString::from("cover");
        let mut shown_keys = ShownKeys::default();
        let [first, second] = view_ids.map(|view_id| shown_keys.acquire(&key, view_id));

        drop(first);
        assert_eq!(shown_keys.view_ids(&key), [view_ids[1]]);
        assert!(shown_keys.take_released().is_empty());

        drop(second);
        assert!(!shown_keys.contains(&key));
        assert_eq!(shown_keys.take_released(), [key]);
    }

    #[test]
    fn a_key_is_used_until_its_last_token_is_dropped() {
        let mut registry = UsageRegistry::default();
        let (first, second) = (registry.acquire("a"), registry.acquire("a"));
        drop(first);
        assert!(registry.take_released().is_empty());
        assert!(registry.contains(&"a"));

        drop(second);
        assert!(!registry.contains(&"a"));
        assert_eq!(registry.take_released(), ["a"]);
        assert!(registry.take_released().is_empty());
    }
}
