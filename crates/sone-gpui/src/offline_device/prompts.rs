use std::rc::Rc;

use gpui_kit::*;

use super::{DevicePrompt, OfflineDevice};
use crate::settings_sheet::controls::{ConfirmPrompt, Handler};

const LIMIT_MESSAGE: &str = "This computer couldn't be authorized for offline use. TIDAL allows \
    five devices to download for offline use; deauthorize one of them to make room. Downloads \
    on this computer go on meanwhile.";
const OTHER_DEVICE_MESSAGE: &str =
    "That device can no longer download for offline use until it is authorized again.";
const THIS_DEVICE_MESSAGE: &str = "This computer stops being authorized for offline use, and \
    the offline switch for this computer turns off.";
const DOWNLOAD_REMOVAL_MESSAGE: &str = "This computer is no longer used for offline. Its \
    downloaded tracks can stay on this computer or be deleted.";

fn make_handler(
    device: &Entity<OfflineDevice>,
    action: impl Fn(&mut OfflineDevice, &mut Context<OfflineDevice>) + 'static,
) -> Handler {
    let device = device.clone();
    Rc::new(move |_, cx| device.update(cx, |device, cx| action(device, cx)))
}

impl Render for OfflineDevice {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let device = cx.entity();
        let this_device_id = self.this_device(cx).map(|own_device| own_device.id);
        let dismiss_handler = make_handler(&device, |device, cx| device.dismiss_prompt(cx));
        let prompt = self.prompt.clone().map(|prompt| match prompt {
            DevicePrompt::DeviceLimit => ConfirmPrompt::new(
                "offline-limit",
                "Couldn't authorize this computer",
                LIMIT_MESSAGE,
                ("Close", "Manage devices"),
                (
                    dismiss_handler,
                    make_handler(&device, |device, cx| device.manage_devices(cx)),
                ),
            ),
            DevicePrompt::Deauthorization(target) => {
                let is_this_device = this_device_id == Some(target.id);
                let (title, message) = match is_this_device {
                    true => (
                        "Deauthorize this computer?".to_string(),
                        THIS_DEVICE_MESSAGE,
                    ),
                    false => (
                        format!("Deauthorize \"{}\"?", target.name),
                        OTHER_DEVICE_MESSAGE,
                    ),
                };
                ConfirmPrompt::new(
                    "offline-deauthorize",
                    title,
                    message,
                    ("Cancel", "Deauthorize"),
                    (
                        dismiss_handler,
                        make_handler(&device, |device, cx| device.confirm_deauthorization(cx)),
                    ),
                )
            }
            DevicePrompt::DownloadRemoval => ConfirmPrompt::new(
                "offline-downloads",
                "Delete the downloads on this computer?",
                DOWNLOAD_REMOVAL_MESSAGE,
                ("Keep", "Delete"),
                (
                    dismiss_handler,
                    make_handler(&device, |device, cx| device.remove_downloads(cx)),
                ),
            ),
        });
        div().absolute().inset_0().children(prompt)
    }
}
