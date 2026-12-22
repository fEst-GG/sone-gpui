use std::time::Duration;

use gpui_kit::App;
use tidal_client::tidal_api::StreamInfo;

use crate::toast::{ToastAction, ToastKind, Toaster};

const SUBSCRIPTION_URL: &str = "https://account.tidal.com/subscription";
pub const PREVIEW_NOTE: &str = "30-second preview \u{b7} Subscription not active";
const NOTICE_MESSAGE: &str =
    "Your TIDAL subscription isn't active, so only 30-second previews will play.";
const NOTICE_DURATION: Duration = Duration::from_secs(15);

pub(super) fn is_preview(info: Option<&StreamInfo>) -> bool {
    info.is_some_and(|info| info.asset_presentation.as_deref() == Some("PREVIEW"))
}

pub fn is_subscription_preview(info: Option<&StreamInfo>) -> bool {
    is_preview(info)
        && info.is_some_and(|info| {
            info.preview_reason.as_deref() == Some("FULL_REQUIRES_SUBSCRIPTION")
        })
}

pub(super) struct PreviewNotice {
    is_armed: bool,
}

impl PreviewNotice {
    pub(super) fn new() -> Self {
        Self { is_armed: true }
    }

    pub(super) fn should_show(&mut self, info: Option<&StreamInfo>) -> bool {
        let Some(info) = info else {
            return false;
        };
        if !is_preview(Some(info)) {
            self.is_armed = true;
            return false;
        }
        if !is_subscription_preview(Some(info)) {
            return false;
        }
        std::mem::take(&mut self.is_armed)
    }
}

pub(super) fn show_preview_notice(cx: &mut App) {
    let action = ToastAction {
        label: "Activate".into(),
        on_click: Box::new(|cx| cx.open_url(SUBSCRIPTION_URL)),
    };
    Toaster::show_with_action(
        NOTICE_MESSAGE,
        ToastKind::Error,
        NOTICE_DURATION,
        action,
        cx,
    );
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{is_subscription_preview, PreviewNotice};
    use tidal_client::tidal_api::StreamInfo;

    fn make_info(presentation: &str, reason: Option<&str>) -> StreamInfo {
        serde_json::from_value(json!({
            "url": "",
            "assetPresentation": presentation,
            "previewReason": reason,
        }))
        .unwrap()
    }

    #[test]
    fn only_a_preview_for_a_missing_subscription_counts() {
        let reason = Some("FULL_REQUIRES_SUBSCRIPTION");
        assert!(is_subscription_preview(Some(&make_info("PREVIEW", reason))));
        assert!(!is_subscription_preview(Some(&make_info("FULL", reason))));
        assert!(!is_subscription_preview(Some(&make_info(
            "PREVIEW",
            Some("FULL_REQUIRES_PURCHASE")
        ))));
        assert!(!is_subscription_preview(None));
    }

    #[test]
    fn the_notice_shows_once_per_run_of_previews_and_a_full_stream_re_arms_it() {
        let preview = make_info("PREVIEW", Some("FULL_REQUIRES_SUBSCRIPTION"));
        let other = make_info("PREVIEW", Some("FULL_REQUIRES_PURCHASE"));
        let full = make_info("FULL", None);
        let mut notice = PreviewNotice::new();

        assert!(notice.should_show(Some(&preview)));
        assert!(!notice.should_show(Some(&preview)));
        assert!(!notice.should_show(None));
        assert!(!notice.should_show(Some(&other)));
        assert!(!notice.should_show(Some(&preview)));
        assert!(!notice.should_show(Some(&full)));
        assert!(notice.should_show(Some(&preview)));
    }
}
