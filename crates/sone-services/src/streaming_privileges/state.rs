use super::Command;

pub(super) enum Interrupt {
    Shutdown,
    Disconnect,
    Restart,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Stage {
    Idle,
    AddressRequest,
    Handshake,
    Open,
}

pub(super) struct State {
    pub(super) is_enabled: bool,
    pub(super) is_online: bool,
    pub(super) stage: Stage,
    pub(super) pending_action_ms: Option<u64>,
}

impl State {
    pub(super) fn is_wanted(&self) -> bool {
        self.is_enabled && self.is_online
    }

    pub(super) fn apply(&mut self, command: Command) -> Option<Interrupt> {
        match command {
            Command::Connect => {
                self.is_enabled = true;
                None
            }
            Command::Disconnect => {
                self.is_enabled = false;
                self.pending_action_ms = None;
                Some(Interrupt::Disconnect)
            }
            Command::TokensRefreshed => {
                let has_old_address = matches!(self.stage, Stage::Handshake | Stage::Open);
                (self.is_wanted() && has_old_address).then_some(Interrupt::Restart)
            }
            Command::SetOnline(is_online) => {
                self.is_online = is_online;
                (!is_online).then_some(Interrupt::Disconnect)
            }
            Command::UserAction { started_at_ms } => {
                if self.is_wanted() {
                    self.pending_action_ms = Some(started_at_ms);
                }
                None
            }
        }
    }
}
