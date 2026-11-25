use std::collections::HashMap;
use std::hash::Hash;
use std::rc::{Rc, Weak};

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

    pub(super) fn take_released(&mut self) -> Vec<K> {
        self.handles
            .extract_if(|_, handle| handle.strong_count() == 0)
            .map(|(key, _)| key)
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::UsageRegistry;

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
