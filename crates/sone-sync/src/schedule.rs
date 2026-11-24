use std::time::Duration;

use sone_core::ErrorKind;
use tokio::sync::mpsc;
use tokio::time::Instant;

use crate::pass::{SyncMode, SyncScope};
use crate::{Collection, CollectionError};

const ACTIVE_INTERVAL: Duration = Duration::from_secs(2 * 60);
const INACTIVE_INTERVAL: Duration = Duration::from_secs(10 * 60);
const ACTIVATION_COOLDOWN: Duration = Duration::from_secs(5);
const FIRST_RETRY_DELAY: Duration = Duration::from_secs(5);
const MAX_RETRY_DELAY: Duration = Duration::from_secs(2 * 60);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SyncTrigger {
    Startup,
    WindowActivated,
    WindowDeactivated,
    EditSettled(SyncScope),
    IntervalElapsed,
    NetworkRecovered,
    Manual,
}

#[derive(Clone)]
pub struct SyncRequester(mpsc::UnboundedSender<SyncTrigger>);

impl SyncRequester {
    pub fn request(&self, trigger: SyncTrigger) {
        let _ = self.0.send(trigger);
    }
}

pub struct SyncScheduler {
    triggers: mpsc::UnboundedReceiver<SyncTrigger>,
    is_window_active: bool,
    retry_delay: Option<Duration>,
    is_session_expired: bool,
    attempted_at: Option<Instant>,
}

impl SyncScheduler {
    pub fn new() -> (SyncRequester, Self) {
        let (sender, triggers) = mpsc::unbounded_channel();
        let scheduler = Self {
            triggers,
            is_window_active: true,
            retry_delay: None,
            is_session_expired: false,
            attempted_at: None,
        };
        (SyncRequester(sender), scheduler)
    }

    pub async fn run(mut self, collection: Collection) {
        loop {
            let delay = self.delay();
            let trigger = tokio::select! {
                Some(trigger) = self.triggers.recv() => trigger,
                _ = tokio::time::sleep(delay) => {
                    SyncTrigger::IntervalElapsed
                }
            };
            let Some(plan) = self.plan(trigger) else {
                continue;
            };
            let (mode, scope) = self.drain_triggers(plan);
            let result = collection.sync(mode, scope).await;
            self.record(scope, result);
        }
    }

    #[cfg(test)]
    pub(crate) fn take_triggers(&mut self) -> Vec<SyncTrigger> {
        std::iter::from_fn(|| self.triggers.try_recv().ok()).collect()
    }

    fn delay(&self) -> Duration {
        let interval = if self.is_window_active && !self.is_session_expired {
            ACTIVE_INTERVAL
        } else {
            INACTIVE_INTERVAL
        };
        let elapsed = self.attempted_at.map_or(Duration::ZERO, |at| at.elapsed());
        self.retry_delay.unwrap_or(interval).saturating_sub(elapsed)
    }

    fn plan(&mut self, trigger: SyncTrigger) -> Option<(SyncMode, SyncScope)> {
        match trigger {
            SyncTrigger::WindowDeactivated => {
                self.is_window_active = false;
                None
            }
            SyncTrigger::WindowActivated => {
                self.is_window_active = true;
                let is_fresh = self
                    .attempted_at
                    .is_some_and(|at| at.elapsed() < ACTIVATION_COOLDOWN);
                (!is_fresh).then_some((SyncMode::Delta, SyncScope::All))
            }
            SyncTrigger::Startup | SyncTrigger::IntervalElapsed | SyncTrigger::NetworkRecovered => {
                Some((SyncMode::Delta, SyncScope::All))
            }
            SyncTrigger::EditSettled(scope) => Some((SyncMode::Delta, scope)),
            SyncTrigger::Manual => Some((SyncMode::Full, SyncScope::All)),
        }
    }

    fn drain_triggers(&mut self, plan: (SyncMode, SyncScope)) -> (SyncMode, SyncScope) {
        let (mut mode, mut scope) = plan;
        while let Ok(trigger) = self.triggers.try_recv() {
            if let Some((other_mode, other_scope)) = self.plan(trigger) {
                scope = scope.merge(other_scope);
                if other_mode == SyncMode::Full {
                    mode = SyncMode::Full;
                }
            }
        }
        (mode, scope)
    }

    fn record(&mut self, scope: SyncScope, result: Result<(), CollectionError>) {
        if scope == SyncScope::All || result.is_err() {
            self.attempted_at = Some(Instant::now());
        }
        self.is_session_expired = matches!(
            &result,
            Err(error) if error.kind() == ErrorKind::SessionExpired
        );
        let Err(error) = result else {
            if scope == SyncScope::All {
                self.retry_delay = None;
            }
            return;
        };
        self.retry_delay = match error.kind() {
            ErrorKind::Network
            | ErrorKind::Interrupted
            | ErrorKind::Server
            | ErrorKind::RateLimited => Some(
                self.retry_delay
                    .map_or(FIRST_RETRY_DELAY, |delay| (delay * 2).min(MAX_RETRY_DELAY)),
            ),
            _ => None,
        };
    }
}

#[cfg(test)]
mod tests;
