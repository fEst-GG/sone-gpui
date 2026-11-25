mod host;
#[cfg(test)]
mod tests;

use gpui_kit::*;
use tokio::sync::mpsc::UnboundedReceiver;

pub(crate) use host::ClientHost;

use crate::backend::AppState;
use crate::collection::Library;
use crate::playback::{PlayEvent, Player};
use crate::toast::{ToastKind, Toaster};

pub struct Privileges {
    player: Entity<Player>,
    is_local_play: bool,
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
        revoked: UnboundedReceiver<Option<String>>,
        player: Entity<Player>,
        cx: &mut Context<Self>,
    ) -> Self {
        let revoked_task = cx.spawn(async move |this, cx| {
            let mut revoked = revoked;
            while let Some(device) = revoked.recv().await {
                if this
                    .update(cx, |this, cx| this.pause_for(device, cx))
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
            is_local_play: false,
            is_online,
            _revoked_task: revoked_task,
            _subscriptions: subscriptions,
        }
    }

    fn handle_event(&mut self, event: &PlayEvent, cx: &mut Context<Self>) {
        let privileges = &AppState::global(cx).privileges;
        match event {
            PlayEvent::Started(start) => {
                self.is_local_play = start.is_local;
                if start.is_chosen_by_user && !start.is_local {
                    privileges.notify_user_action();
                }
            }
            PlayEvent::Resumed { .. } if !self.is_local_play => privileges.notify_user_action(),
            PlayEvent::SignedOut | PlayEvent::SessionEnded => privileges.disconnect(),
            _ => {}
        }
    }

    fn pause_for(&mut self, device: Option<String>, cx: &mut Context<Self>) {
        if self.is_local_play || !self.player.read(cx).is_playing() {
            return;
        }
        self.player.update(cx, |player, cx| player.pause(cx));
        let name = device.as_deref().unwrap_or("another device");
        let message = format!("Playback paused: {name} started playing");
        Toaster::show(message, ToastKind::Info, cx);
    }
}
