use gpui_kit::SharedString;
use tidal_client::tidal_api::TidalTrack;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VideoStatus {
    Loading,
    Playing,
    Paused,
    Ended,
    Failed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum TransportCommand {
    Pause,
    Resume,
    Restart,
}

#[derive(Clone)]
pub struct VideoSession {
    video: TidalTrack,
    status: VideoStatus,
    position_secs: f32,
    message: Option<SharedString>,
    is_requested: bool,
}

impl VideoSession {
    pub(super) fn new(mut video: TidalTrack) -> Self {
        video.item_type = Some("video".into());
        Self {
            video,
            status: VideoStatus::Loading,
            position_secs: 0.,
            message: None,
            is_requested: false,
        }
    }

    pub fn video(&self) -> &TidalTrack {
        &self.video
    }

    pub fn status(&self) -> VideoStatus {
        self.status
    }

    pub fn is_playing(&self) -> bool {
        self.status == VideoStatus::Playing
    }

    pub fn position_secs(&self) -> f32 {
        self.position_secs
    }

    pub fn duration_secs(&self) -> f32 {
        self.video.duration as f32
    }

    pub fn message(&self) -> Option<&SharedString> {
        self.message.as_ref()
    }

    pub(super) fn mark_requested(&mut self) {
        self.is_requested = true;
    }

    pub(super) fn is_running(&self) -> bool {
        match self.status {
            VideoStatus::Playing | VideoStatus::Paused => true,
            VideoStatus::Loading => self.is_requested,
            VideoStatus::Ended | VideoStatus::Failed => false,
        }
    }

    pub(super) fn start(&mut self) {
        if self.status == VideoStatus::Loading {
            self.status = VideoStatus::Playing;
        }
    }

    pub(super) fn fail(&mut self, message: impl Into<SharedString>) {
        self.status = VideoStatus::Failed;
        self.message = Some(message.into());
    }

    pub(super) fn end(&mut self) {
        if matches!(self.status, VideoStatus::Playing | VideoStatus::Paused) {
            self.status = VideoStatus::Ended;
            self.position_secs = self.duration_secs();
        }
    }

    pub(super) fn toggle(&mut self) -> Option<TransportCommand> {
        match self.status {
            VideoStatus::Playing => {
                self.status = VideoStatus::Paused;
                Some(TransportCommand::Pause)
            }
            VideoStatus::Paused => {
                self.status = VideoStatus::Playing;
                Some(TransportCommand::Resume)
            }
            VideoStatus::Ended => Some(TransportCommand::Restart),
            VideoStatus::Loading | VideoStatus::Failed => None,
        }
    }

    pub(super) fn seek(&mut self, position_secs: f32) -> Option<f32> {
        if !matches!(self.status, VideoStatus::Playing | VideoStatus::Paused) {
            return None;
        }
        self.position_secs = position_secs.clamp(0., self.duration_secs().max(0.));
        Some(self.position_secs)
    }

    pub(super) fn apply_position(&mut self, position_secs: f32) {
        if self.status == VideoStatus::Playing {
            self.position_secs = position_secs;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{TransportCommand, VideoSession, VideoStatus};

    fn make_session() -> VideoSession {
        let video = serde_json::from_value(serde_json::json!({
            "id": 5, "title": "Clip", "duration": 200,
        }))
        .unwrap();
        VideoSession::new(video)
    }

    #[test]
    fn a_session_plays_only_once_started_and_toggles_between_pause_and_play() {
        let mut session = make_session();
        assert_eq!(session.toggle(), None);
        assert_eq!(session.seek(10.), None);
        session.start();
        assert!(session.is_playing());
        assert_eq!(session.toggle(), Some(TransportCommand::Pause));
        assert_eq!(session.status(), VideoStatus::Paused);
        assert_eq!(session.toggle(), Some(TransportCommand::Resume));
        assert_eq!(session.status(), VideoStatus::Playing);
    }

    #[test]
    fn positions_follow_seeks_within_the_video_and_polls_only_while_playing() {
        let mut session = make_session();
        session.start();
        assert_eq!(session.seek(500.), Some(200.));
        assert_eq!(session.seek(-3.), Some(0.));
        session.apply_position(12.);
        assert_eq!(session.position_secs(), 12.);
        session.toggle();
        session.apply_position(40.);
        assert_eq!(session.position_secs(), 12.);
    }

    #[test]
    fn an_ended_video_restarts_and_a_failed_one_stays_failed() {
        let mut session = make_session();
        session.end();
        assert_eq!(session.status(), VideoStatus::Loading);
        session.start();
        session.end();
        assert_eq!(session.status(), VideoStatus::Ended);
        assert_eq!(session.position_secs(), 200.);
        assert_eq!(session.toggle(), Some(TransportCommand::Restart));

        session.fail("Protected");
        session.start();
        assert_eq!(session.status(), VideoStatus::Failed);
        assert_eq!(session.toggle(), None);
        assert_eq!(
            session.message().map(|message| message.as_ref()),
            Some("Protected")
        );
    }

    #[test]
    fn a_failure_after_the_request_outlasts_a_late_start() {
        let mut session = make_session();
        assert!(!session.is_running());
        session.mark_requested();
        assert!(session.is_running());

        session.fail("Gone");
        session.start();

        assert_eq!(session.status(), VideoStatus::Failed);
        assert!(!session.is_running());
    }
}
