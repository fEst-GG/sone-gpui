#[cfg(test)]
mod tests;

pub trait RunningInstance {
    fn open_uri(&self, uri: &str) -> bool;
    fn raise(&self) -> bool;
}

pub struct SessionBus;

impl RunningInstance for SessionBus {
    fn open_uri(&self, uri: &str) -> bool {
        sone_services::mpris::forward_open_uri(uri)
    }

    fn raise(&self) -> bool {
        sone_services::mpris::forward_raise()
    }
}

pub fn forward_launch(instance: &impl RunningInstance, deep_link: Option<&str>) -> bool {
    match deep_link {
        Some(uri) => instance.open_uri(uri),
        None => instance.raise(),
    }
}
