use gpui_kit::*;
use sone_services::streaming_privileges::TakeoverNotice;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OtherSession {
    pub device: Option<String>,
    pub started_at_ms: Option<u64>,
}

impl OtherSession {
    pub fn device_name(&self) -> &str {
        self.device.as_deref().unwrap_or("another device")
    }
}

impl From<TakeoverNotice> for OtherSession {
    fn from(notice: TakeoverNotice) -> Self {
        Self {
            device: notice.device,
            started_at_ms: notice.started_at_ms,
        }
    }
}

pub struct OtherDevice {
    session: Option<OtherSession>,
}

struct GlobalOtherDevice(Entity<OtherDevice>);

impl Global for GlobalOtherDevice {}

impl OtherDevice {
    pub fn init(cx: &mut App) {
        let model = cx.new(|_| Self { session: None });
        cx.set_global(GlobalOtherDevice(model));
    }

    pub fn global(cx: &App) -> Entity<Self> {
        cx.global::<GlobalOtherDevice>().0.clone()
    }

    pub fn try_global(cx: &App) -> Option<Entity<Self>> {
        cx.try_global::<GlobalOtherDevice>()
            .map(|global| global.0.clone())
    }

    pub fn session(&self) -> Option<&OtherSession> {
        self.session.as_ref()
    }

    pub fn show(&mut self, session: OtherSession, cx: &mut Context<Self>) {
        self.session = Some(session);
        cx.notify();
    }

    pub fn clear(&mut self, cx: &mut Context<Self>) {
        if self.session.take().is_some() {
            cx.notify();
        }
    }
}
