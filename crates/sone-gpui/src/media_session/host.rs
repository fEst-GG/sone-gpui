use sone_services::mpris::{MprisHost, MprisRequest};
use tokio::sync::mpsc::UnboundedSender;
use tokio::sync::oneshot;

use crate::playback::AudioCommandQueue;

pub(super) struct ChannelMprisHost {
    requests: UnboundedSender<MprisRequest>,
    audio_commands: AudioCommandQueue,
}

impl ChannelMprisHost {
    pub(super) fn new(
        requests: UnboundedSender<MprisRequest>,
        audio_commands: AudioCommandQueue,
    ) -> Self {
        Self {
            requests,
            audio_commands,
        }
    }
}

impl MprisHost for ChannelMprisHost {
    fn handle_request(&self, request: MprisRequest) {
        let _ = self.requests.send(request);
    }

    fn position_secs(&self) -> Option<f64> {
        let (reply, position) = oneshot::channel();
        self.audio_commands.query_position(reply);
        position.blocking_recv().ok()?.ok().map(f64::from)
    }
}
