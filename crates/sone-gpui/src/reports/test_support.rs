use std::cell::RefCell;
use std::rc::Rc;

use super::{ReportCommand, ReportSink, StartReport};

#[derive(Clone, Default)]
pub(crate) struct RecordingSink {
    pub(crate) labels: Rc<RefCell<Vec<String>>>,
    pub(crate) starts: Rc<RefCell<Vec<StartReport>>>,
}

impl ReportSink for RecordingSink {
    fn send(&self, command: ReportCommand) {
        let label = match command {
            ReportCommand::Started(play) => {
                let id = play.scrobble.track_id.unwrap();
                let label = match play.scrobble.chosen_by_user {
                    true => format!("started {id} chosen"),
                    false => format!("started {id} automatic"),
                };
                self.starts.borrow_mut().push(*play);
                label
            }
            ReportCommand::Paused { position_secs } => format!("paused {position_secs}"),
            ReportCommand::Resumed { position_secs } => format!("resumed {position_secs}"),
            ReportCommand::Seeked { position_secs } => format!("seeked {position_secs}"),
            ReportCommand::Finished => "finished".into(),
            ReportCommand::Stopped => "stopped".into(),
            ReportCommand::SignedIn => "signed in".into(),
            ReportCommand::SignedOut => "signed out".into(),
            ReportCommand::Quit(done) => {
                let _ = done.send(());
                "quit".into()
            }
        };
        self.labels.borrow_mut().push(label);
    }
}

impl RecordingSink {
    pub(crate) fn take(&self) -> Vec<String> {
        std::mem::take(&mut *self.labels.borrow_mut())
    }
}

pub(crate) fn disable_gapless(
    player: &gpui_kit::Entity<crate::playback::Player>,
    cx: &mut impl gpui_kit::AppContext,
) {
    let settings = crate::playback::GaplessSettings {
        is_gapless: false,
        is_exclusive: false,
        is_bit_perfect: false,
    };
    player.update(cx, |player, cx| player.apply_gapless_settings(settings, cx));
}
