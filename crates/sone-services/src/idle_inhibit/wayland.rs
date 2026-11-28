use std::sync::Arc;

use super::{IdleWindow, WaylandHandles};

use wayland_client::backend::{Backend, ObjectId};
use wayland_client::globals::{registry_queue_init, GlobalListContents};
use wayland_client::protocol::wl_registry::WlRegistry;
use wayland_client::protocol::wl_surface::WlSurface;
use wayland_client::{Connection, Dispatch, Proxy, QueueHandle};
use wayland_protocols::wp::idle_inhibit::zv1::client::{
    zwp_idle_inhibit_manager_v1::ZwpIdleInhibitManagerV1, zwp_idle_inhibitor_v1::ZwpIdleInhibitorV1,
};

/// Minimal dispatch sink. We only ever send requests (bind, create_inhibitor,
/// destroy); none of these objects emit events we care about.
struct State;

impl Dispatch<WlRegistry, GlobalListContents> for State {
    fn event(
        _: &mut Self,
        _: &WlRegistry,
        _: <WlRegistry as Proxy>::Event,
        _: &GlobalListContents,
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}
impl Dispatch<ZwpIdleInhibitManagerV1, ()> for State {
    fn event(
        _: &mut Self,
        _: &ZwpIdleInhibitManagerV1,
        _: <ZwpIdleInhibitManagerV1 as Proxy>::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}
impl Dispatch<ZwpIdleInhibitorV1, ()> for State {
    fn event(
        _: &mut Self,
        _: &ZwpIdleInhibitorV1,
        _: <ZwpIdleInhibitorV1 as Proxy>::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

pub struct WaylandInhibitor {
    _conn: Connection,
    inhibitor: ZwpIdleInhibitorV1,
}

impl WaylandInhibitor {
    fn build(handles: WaylandHandles) -> Option<Self> {
        let WaylandHandles {
            display: display_ptr,
            surface: surface_ptr,
            lifetime,
        } = handles;
        if display_ptr.is_null() || surface_ptr.is_null() {
            log::warn!("wl_display/wl_surface unavailable (not realized or not Wayland)");
            return None;
        }

        let backend = unsafe { Backend::from_foreign_display(display_ptr as *mut _) };
        let conn = Connection::from_backend(backend);

        let (globals, mut queue) = registry_queue_init::<State>(&conn).ok()?;
        let qh = queue.handle();
        let manager: ZwpIdleInhibitManagerV1 =
            match globals.bind::<ZwpIdleInhibitManagerV1, _, _>(&qh, 1..=1, ()) {
                Ok(m) => m,
                Err(e) => {
                    log::warn!("compositor has no zwp_idle_inhibit_manager_v1: {e}");
                    return None;
                }
            };

        let Some(inhibitor) = lifetime.with_live(|| {
            let id =
                unsafe { ObjectId::from_ptr(WlSurface::interface(), surface_ptr as *mut _).ok()? };
            let surface = WlSurface::from_id(&conn, id).ok()?;
            let inhibitor = manager.create_inhibitor(&surface, &qh, ());
            let _ = queue.flush();
            Some(inhibitor)
        }) else {
            log::warn!("main window surface closed before the idle inhibitor was created");
            return None;
        };
        let inhibitor = inhibitor?;
        let mut state = State;
        let _ = queue.roundtrip(&mut state);
        log::info!("Wayland idle inhibitor created");

        Some(Self {
            _conn: conn,
            inhibitor,
        })
    }

    pub async fn start(window: &Arc<dyn IdleWindow>) -> Option<Self> {
        let handles = window.wayland_handles().await?;
        match tokio::task::spawn_blocking(move || Self::build(handles)).await {
            Ok(inhibitor) => inhibitor,
            Err(e) => {
                log::warn!("Wayland inhibitor build failed: {e}");
                None
            }
        }
    }

    pub fn stop(self) {
        self.inhibitor.destroy();
        log::info!("Wayland idle inhibitor destroyed");
    }
}

#[cfg(test)]
mod tests {
    use std::ffi::c_void;
    use std::future::{ready, Future};
    use std::pin::Pin;
    use std::ptr::null_mut;
    use std::sync::Arc;

    use super::super::SurfaceLifetime;
    use super::{IdleWindow, WaylandHandles, WaylandInhibitor};

    struct FakeWindow(Option<(*mut c_void, *mut c_void)>);

    unsafe impl Send for FakeWindow {}
    unsafe impl Sync for FakeWindow {}

    impl IdleWindow for FakeWindow {
        fn wayland_handles(
            &self,
        ) -> Pin<Box<dyn Future<Output = Option<WaylandHandles>> + Send + '_>> {
            Box::pin(ready(self.0.map(|(display, surface)| WaylandHandles {
                display,
                surface,
                lifetime: SurfaceLifetime::default(),
            })))
        }
    }

    #[tokio::test]
    async fn no_inhibitor_without_a_native_surface() {
        let missing: Arc<dyn IdleWindow> = Arc::new(FakeWindow(None));
        assert!(WaylandInhibitor::start(&missing).await.is_none());
        let null: Arc<dyn IdleWindow> = Arc::new(FakeWindow(Some((null_mut(), null_mut()))));
        assert!(WaylandInhibitor::start(&null).await.is_none());
    }
}
