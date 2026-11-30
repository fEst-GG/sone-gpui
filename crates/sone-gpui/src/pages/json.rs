use serde_json::{json, Value};

pub trait JsonExt {
    fn text(&self, key: &str) -> Option<&str>;
    fn count(&self, key: &str) -> Option<u64>;
    fn flag(&self, key: &str) -> Option<bool>;
    fn list(&self, key: &str) -> &[Value];
    fn object(&self, key: &str) -> Option<&Value>;
}

impl JsonExt for Value {
    fn text(&self, key: &str) -> Option<&str> {
        self.get(key).and_then(Value::as_str)
    }

    fn count(&self, key: &str) -> Option<u64> {
        self.get(key).and_then(Value::as_u64)
    }

    fn flag(&self, key: &str) -> Option<bool> {
        self.get(key).and_then(Value::as_bool)
    }

    fn list(&self, key: &str) -> &[Value] {
        self.get(key)
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }

    fn object(&self, key: &str) -> Option<&Value> {
        self.get(key).filter(|value| value.is_object())
    }
}

pub fn filter_non_empty(text: Option<&str>) -> Option<&str> {
    text.filter(|text| !text.is_empty())
}

pub fn unwrap_item(item: &Value) -> Value {
    let mut inner = item.get("data").unwrap_or(item).clone();
    if let (Some("VIDEO"), Some(object)) = (item.text("type"), inner.as_object_mut()) {
        object.insert("_itemType".into(), json!("VIDEO"));
    }
    inner
}
