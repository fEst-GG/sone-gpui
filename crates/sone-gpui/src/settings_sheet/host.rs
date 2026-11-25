use gpui_kit::*;

use super::TabId;

pub struct RefreshRequested;

pub struct SettingsHost {
    open_tab: Option<TabId>,
}

struct GlobalSettingsHost(Entity<SettingsHost>);

impl Global for GlobalSettingsHost {}

impl EventEmitter<RefreshRequested> for SettingsHost {}

impl SettingsHost {
    pub fn init(cx: &mut App) {
        let host = cx.new(|_| Self { open_tab: None });
        cx.set_global(GlobalSettingsHost(host));
    }

    pub fn global(cx: &App) -> Entity<Self> {
        cx.global::<GlobalSettingsHost>().0.clone()
    }

    pub fn open_tab(&self) -> Option<TabId> {
        self.open_tab
    }

    pub fn is_open(&self) -> bool {
        self.open_tab.is_some()
    }

    pub fn open(&mut self, tab: TabId, cx: &mut Context<Self>) {
        self.open_tab = Some(tab);
        cx.notify();
    }

    pub fn request_refresh(&mut self, cx: &mut Context<Self>) {
        cx.emit(RefreshRequested);
    }

    pub fn close(&mut self, cx: &mut Context<Self>) {
        if self.open_tab.take().is_some() {
            cx.notify();
        }
    }
}
