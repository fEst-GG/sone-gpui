mod clock;
mod host;
mod other_device;
mod other_device_bar;
#[cfg(test)]
mod tests;

use gpui_kit::*;
use sone_services::streaming_privileges::TakeoverNotice;
use tokio::sync::mpsc::UnboundedReceiver;

pub(crate) use host::ClientHost;
pub use other_device::{OtherDevice, OtherSession};
pub use other_device_bar::{OtherDeviceBar, OTHER_DEVICE_BAR_HEIGHT};

use crate::backend::AppState;
use crate::collection::Library;
use crate::playback::{PlayEvent, Player};
use crate::toast::{ToastKind, Toaster};

pub struct Privileges {
    player: Entity<Player>,
    is_online: bool,
    _revoked_task: Task<()>,
    _subscriptions: [Subscription; 2],
}

struct ActivePrivileges(#[allow(dead_code)] Entity<Privileges>);

impl Global for ActivePrivileges {}

impl Privileges {
    pub fn init(player: Entity<Player>, cx: &mut App) {
        let Some(revoked) = AppState::global(cx).take_privilege_notices() else {
            return;
        };
        let privileges = cx.new(|cx| Self::new(revoked, player, cx));
        cx.set_global(ActivePrivileges(privileges));
    }

    fn new(
        revoked: UnboundedReceiver<TakeoverNotice>,
        player: Entity<Player>,
        cx: &mut Context<Self>,
    ) -> Self {
        let revoked_task = cx.spawn(async move |this, cx| {
            let mut revoked = revoked;
            while let Some(notice) = revoked.recv().await {
                if this
                    .update(cx, |this, cx| this.handle_takeover(notice, cx))
                    .is_err()
                {
                    break;
                }
            }
        });
        let library = Library::global(cx);
        let is_online = !library.read(cx).is_unreachable();
        AppState::global(cx).privileges.set_online(is_online);
        let subscriptions = [
            cx.subscribe(&player, |this, _, event: &PlayEvent, cx| {
                this.handle_event(event, cx)
            }),
            cx.observe(&library, |this, library, cx| {
                let is_online = !library.read(cx).is_unreachable();
                if is_online != this.is_online {
                    this.is_online = is_online;
                    AppState::global(cx).privileges.set_online(is_online);
                }
            }),
        ];
        Self {
            player,
            is_online,
            _revoked_task: revoked_task,
            _subscriptions: subscriptions,
        }
    }

    fn handle_event(&self, event: &PlayEvent, cx: &mut Context<Self>) {
        let privileges = AppState::global(cx).privileges.clone();
        let is_playing = self.player.read(cx).is_playing();
        match event {
            PlayEvent::Started(start) if start.is_chosen_by_user && is_playing => {
                privileges.notify_user_action();
                Self::clear_other_device(cx);
            }
            PlayEvent::Resumed { .. } => {
                privileges.notify_user_action();
                Self::clear_other_device(cx);
            }
            PlayEvent::SignedOut | PlayEvent::SessionEnded => {
                privileges.disconnect();
                Self::clear_other_device(cx);
            }
            _ => {}
        }
    }

    fn clear_other_device(cx: &mut App) {
        OtherDevice::global(cx).update(cx, |device, cx| device.clear(cx));
    }

    pub(super) fn handle_takeover(&mut self, notice: TakeoverNotice, cx: &mut Context<Self>) {
        if notice.epoch != AppState::global(cx).privileges.epoch() {
            return;
        }
        let session = OtherSession::from(notice);
        let name = session.device_name().to_string();
        OtherDevice::global(cx).update(cx, |device, cx| device.show(session, cx));
        if !self.player.read(cx).is_playing() {
            return;
        }
        self.player.update(cx, |player, cx| player.pause(cx));
        let message = format!("Playback paused: {name} started playing");
        Toaster::show(message, ToastKind::Info, cx);
    }
}
