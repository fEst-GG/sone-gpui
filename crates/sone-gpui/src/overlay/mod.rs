mod theme_css;
mod track;

#[cfg(test)]
mod tests;

use gpui_kit::*;
use sone_services::overlay::{OverlayConfig, OverlayService, OverlayStatus};
use tokio::sync::mpsc::UnboundedReceiver;

use crate::appearance::DerivedTheme;
use crate::backend::AppState;
use crate::playback::{Player, PositionChanged};
use crate::settings::AppSettings;
use theme_css::format_theme_css;
use track::read_track;

pub struct Overlay {
    service: OverlayService,
    player: Entity<Player>,
    settings: Entity<AppSettings>,
    status: OverlayStatus,
    requested_config: Option<OverlayConfig>,
    _status_task: Task<()>,
    _subscriptions: [Subscription; 5],
}

struct ActiveOverlay(Entity<Overlay>);

impl Global for ActiveOverlay {}

impl Overlay {
    pub fn init(player: Entity<Player>, cx: &mut App) {
        let (service, statuses) = OverlayService::spawn(&AppState::global(cx).runtime_handle());
        let overlay = Self::with_service(service, statuses, player, cx);
        cx.set_global(ActiveOverlay(overlay));
    }

    fn with_service(
        service: OverlayService,
        statuses: UnboundedReceiver<OverlayStatus>,
        player: Entity<Player>,
        cx: &mut App,
    ) -> Entity<Self> {
        let settings = AppSettings::global(cx);
        cx.new(|cx| {
            let status_task = cx.spawn(async move |this: WeakEntity<Self>, cx| {
                let mut statuses = statuses;
                while let Some(status) = statuses.recv().await {
                    let is_alive = this
                        .update(cx, |this, cx| {
                            this.status = status;
                            cx.notify();
                        })
                        .is_ok();
                    if !is_alive {
                        break;
                    }
                }
            });
            let subscriptions = [
                cx.observe(&player, |this, _, cx| this.publish_track(cx)),
                cx.subscribe(&player, |this, _, _: &PositionChanged, cx| {
                    this.publish_track(cx)
                }),
                cx.observe(&settings, |this, _, cx| this.apply_settings(cx)),
                cx.observe_global::<DerivedTheme>(|this, cx| this.publish_theme(cx)),
                cx.on_app_quit(|this, _| {
                    let finished = this.service.quit();
                    async move {
                        let _ = finished.await;
                    }
                }),
            ];
            let mut overlay = Self {
                service,
                player,
                settings,
                status: OverlayStatus::Stopped,
                requested_config: None,
                _status_task: status_task,
                _subscriptions: subscriptions,
            };
            overlay.publish_theme(cx);
            overlay.apply_settings(cx);
            overlay
        })
    }

    pub fn global(cx: &App) -> Entity<Self> {
        cx.global::<ActiveOverlay>().0.clone()
    }

    pub fn status(&self) -> &OverlayStatus {
        &self.status
    }

    fn publish_track(&self, cx: &App) {
        if self.requested_config.is_none() {
            return;
        }
        let track = read_track(self.player.read(cx));
        self.service.hub().set_track(track);
    }

    fn publish_theme(&self, cx: &App) {
        let css = format_theme_css(DerivedTheme::global(cx));
        self.service.hub().set_theme_css(css);
    }

    fn apply_settings(&mut self, cx: &mut Context<Self>) {
        let settings = self.settings.read(cx).get();
        let requested_config = settings.overlay_enabled.then(|| OverlayConfig {
            host: settings.overlay_host.clone(),
            port: settings.overlay_port,
        });
        if requested_config == self.requested_config {
            return;
        }
        self.requested_config = requested_config.clone();
        self.service.configure(requested_config);
        self.publish_track(cx);
    }
}
