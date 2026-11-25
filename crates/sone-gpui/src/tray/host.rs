use sone_services::tray::TrayHost;
use tokio::sync::mpsc::UnboundedSender;

use super::{TrayEvent, TrayRequest};

pub(super) struct ChannelTrayHost(pub(super) UnboundedSender<TrayEvent>);

impl ChannelTrayHost {
    fn request(&self, request: TrayRequest) {
        let _ = self.0.send(TrayEvent::Request(request));
    }
}

impl TrayHost for ChannelTrayHost {
    fn show(&self) {
        self.request(TrayRequest::Show);
    }

    fn toggle_play(&self) {
        self.request(TrayRequest::TogglePlay);
    }

    fn next_track(&self) {
        self.request(TrayRequest::NextTrack);
    }

    fn previous_track(&self) {
        self.request(TrayRequest::PreviousTrack);
    }

    fn quit(&self) {
        self.request(TrayRequest::Quit);
    }
}
