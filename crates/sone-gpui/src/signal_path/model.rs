use std::sync::Arc;
use std::time::Duration;

use gpui_kit::*;
use sone_audio::signal_path::SignalPath;

const HEARTBEAT: Duration = Duration::from_secs(2);

pub struct SignalPathSource(pub Arc<dyn Fn() -> SignalPath + Send + Sync>);

impl Global for SignalPathSource {}

pub struct SignalPathPanel {
    path: Option<SignalPath>,
    is_open: bool,
    is_expanded: bool,
    heartbeat: Option<Task<()>>,
    events_seen: u64,
}

struct GlobalSignalPathPanel(Entity<SignalPathPanel>);

impl Global for GlobalSignalPathPanel {}

impl SignalPathPanel {
    pub fn init(cx: &mut App) {
        let panel = cx.new(|_| Self {
            path: None,
            is_open: false,
            is_expanded: false,
            heartbeat: None,
            events_seen: 0,
        });
        cx.set_global(GlobalSignalPathPanel(panel));
    }

    pub fn global(cx: &App) -> Entity<Self> {
        cx.global::<GlobalSignalPathPanel>().0.clone()
    }

    pub fn path(&self) -> Option<&SignalPath> {
        self.path.as_ref()
    }

    pub fn is_open(&self) -> bool {
        self.is_open
    }

    pub fn is_expanded(&self) -> bool {
        self.is_expanded
    }

    pub fn apply_event(&mut self, payload: &str, cx: &mut Context<Self>) {
        match serde_json::from_str(payload) {
            Ok(path) => {
                self.events_seen += 1;
                self.path = Some(path);
                cx.notify();
            }
            Err(e) => log::warn!("[signal-path] an update was not understood: {e}"),
        }
    }

    fn apply_refresh(&mut self, path: SignalPath, events_seen: u64, cx: &mut Context<Self>) {
        if self.events_seen != events_seen {
            return;
        }
        self.path = Some(path);
        cx.notify();
    }

    pub fn set_expanded(&mut self, is_expanded: bool, cx: &mut Context<Self>) {
        self.is_expanded = is_expanded;
        cx.notify();
    }

    pub fn open(&mut self, cx: &mut Context<Self>) {
        if self.is_open {
            return;
        }
        self.is_open = true;
        self.heartbeat = cx.has_global::<SignalPathSource>().then(|| {
            let refresh = cx.global::<SignalPathSource>().0.clone();
            cx.spawn(async move |this, cx| loop {
                let refresh = refresh.clone();
                let Ok(events_seen) = this.read_with(cx, |this, _| this.events_seen) else {
                    break;
                };
                let path = cx.background_spawn(async move { refresh() }).await;
                if this
                    .update(cx, |this, cx| this.apply_refresh(path, events_seen, cx))
                    .is_err()
                {
                    break;
                }
                cx.background_executor().timer(HEARTBEAT).await;
            })
        });
        cx.notify();
    }

    pub fn close(&mut self, cx: &mut Context<Self>) {
        if !self.is_open {
            return;
        }
        self.is_open = false;
        self.is_expanded = false;
        self.heartbeat = None;
        cx.notify();
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::{AppContext, TestAppContext};

    use super::SignalPathPanel;

    fn path_json(rate: u32) -> String {
        format!(
            r#"{{"backend":"Normal","decodedFormat":null,"decodedRate":{rate},"decodedChannels":null,
            "outputFormat":null,"outputRate":null,"outputChannels":null,"outputDevice":null,
            "exclusiveMode":false,"bitPerfect":false,"volumeNormalization":false,"userVolume":1.0,
            "normGainFactor":1.0,"resampledFrom":null,"resampledTo":null,"promotedFrom":null,
            "promotedTo":null,"formatFallbackFrom":null,"formatFallbackTo":null,"dac":null,
            "osMixer":null}}"#
        )
    }

    #[gpui_kit::test]
    fn a_refresh_that_began_before_an_event_does_not_overwrite_it(cx: &mut TestAppContext) {
        let panel = cx.new(|_| SignalPathPanel {
            path: None,
            is_open: true,
            is_expanded: false,
            heartbeat: None,
            events_seen: 0,
        });
        let stale = serde_json::from_str(&path_json(1)).unwrap();
        panel.update(cx, |panel, cx| panel.apply_event(&path_json(2), cx));
        panel.update(cx, |panel, cx| panel.apply_refresh(stale, 0, cx));
        let rate = panel.read_with(cx, |panel, _| {
            panel.path().and_then(|path| path.decoded_rate)
        });
        assert_eq!(rate, Some(2));
    }
}
