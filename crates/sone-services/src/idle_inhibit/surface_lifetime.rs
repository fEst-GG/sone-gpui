use std::sync::{Arc, PoisonError, RwLock};

#[derive(Clone)]
pub struct SurfaceLifetime(Arc<RwLock<bool>>);

impl Default for SurfaceLifetime {
    fn default() -> Self {
        Self(Arc::new(RwLock::new(true)))
    }
}

impl SurfaceLifetime {
    // Waits for any `with_live` call still using the surface, so the caller may
    // destroy the surface as soon as this returns.
    pub fn end(&self) {
        *self.0.write().unwrap_or_else(PoisonError::into_inner) = false;
    }

    pub(crate) fn with_live<R>(&self, f: impl FnOnce() -> R) -> Option<R> {
        let is_live = self.0.read().unwrap_or_else(PoisonError::into_inner);
        (*is_live).then(f)
    }
}

#[cfg(test)]
mod tests {
    use super::SurfaceLifetime;

    #[test]
    fn an_ended_surface_is_never_used() {
        let lifetime = SurfaceLifetime::default();
        assert_eq!(lifetime.with_live(|| 1), Some(1));

        lifetime.clone().end();

        assert_eq!(lifetime.with_live(|| unreachable!()), None::<()>);
    }
}
