use gpui_kit::Context;
use serde_json::{json, Value};

use super::Library;

const OPENED_PREFERENCE: &str = "sidebar-opened";
const RETAINED_COUNT: usize = 200;

impl Library {
    pub fn opened_keys(&self) -> &[String] {
        &self.opened_keys
    }

    pub(super) fn restore_opened(&mut self, cx: &mut Context<Self>) {
        let collection = self.collection.clone();
        let read_task = cx
            .background_executor()
            .spawn(async move { collection.store().preference(OPENED_PREFERENCE) });
        self._opened_task = Some(cx.spawn(async move |this, cx| {
            let result = read_task.await;
            this.update(cx, |this, cx| match result {
                Ok(value) => {
                    let keys = value.as_ref().and_then(Value::as_array);
                    let stored = keys
                        .into_iter()
                        .flatten()
                        .filter_map(|key| key.as_str().map(str::to_string));
                    let newer = std::mem::take(&mut this.opened_keys);
                    let older: Vec<String> = stored.filter(|key| !newer.contains(key)).collect();
                    this.opened_keys = newer.into_iter().chain(older).collect();
                    this.opened_keys.truncate(RETAINED_COUNT);
                    cx.notify();
                }
                Err(e) => log::warn!("[library] {e}"),
            })
            .ok();
        }));
    }

    pub(super) fn clear_opened(&mut self, cx: &mut Context<Self>) {
        self.opened_keys.clear();
        self._opened_task = None;
        self.store_opened(cx);
    }

    pub fn push_opened(&mut self, key: &str, cx: &mut Context<Self>) {
        if self.opened_keys.first().is_some_and(|first| first == key) {
            return;
        }
        self.opened_keys.retain(|opened| opened != key);
        self.opened_keys.insert(0, key.to_string());
        self.opened_keys.truncate(RETAINED_COUNT);
        self.store_opened(cx);
    }

    fn store_opened(&mut self, cx: &mut Context<Self>) {
        let value = json!(self.opened_keys);
        let collection = self.collection.clone();
        cx.background_executor()
            .spawn(async move {
                if let Err(e) = collection.store().set_preference(OPENED_PREFERENCE, &value) {
                    log::warn!("[library] {e}");
                }
            })
            .detach();
        cx.notify();
    }
}
