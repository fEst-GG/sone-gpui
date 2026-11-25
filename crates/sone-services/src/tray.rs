use std::sync::Arc;

use ksni::menu::{MenuItem, StandardItem};
use ksni::TrayMethods;

pub trait TrayHost: Send + Sync + 'static {
    fn show(&self);
    fn toggle_play(&self);
    fn next_track(&self);
    fn previous_track(&self);
    fn quit(&self);
}

pub struct TrayIcon {
    width: i32,
    height: i32,
    argb: Vec<u8>,
}

impl TrayIcon {
    pub fn from_png(png: &[u8]) -> Result<Self, image::ImageError> {
        let rgba = image::load_from_memory(png)?.to_rgba8();
        let (width, height) = rgba.dimensions();
        Ok(Self {
            width: width as i32,
            height: height as i32,
            argb: rgba_to_argb(rgba.as_raw()),
        })
    }
}

pub struct TrayHandle(ksni::Handle<SoneTray>);

impl TrayHandle {
    pub async fn update_tooltip(&self, text: String) {
        self.0
            .update(move |tray| {
                tray.tooltip = text;
            })
            .await;
    }
}

pub struct SoneTray {
    host: Arc<dyn TrayHost>,
    tooltip: String,
    icon: ksni::Icon,
}

impl std::fmt::Debug for SoneTray {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("SoneTray")
            .field("tooltip", &self.tooltip)
            .finish()
    }
}

fn rgba_to_argb(rgba: &[u8]) -> Vec<u8> {
    let mut argb = Vec::with_capacity(rgba.len());
    for pixel in rgba.as_chunks::<4>().0 {
        argb.extend([pixel[3], pixel[0], pixel[1], pixel[2]]);
    }
    argb
}

impl ksni::Tray for SoneTray {
    fn id(&self) -> String {
        "sone".into()
    }

    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        vec![self.icon.clone()]
    }

    fn title(&self) -> String {
        self.tooltip.clone()
    }

    fn tool_tip(&self) -> ksni::ToolTip {
        ksni::ToolTip {
            title: self.tooltip.clone(),
            description: String::new(),
            icon_name: String::new(),
            icon_pixmap: Vec::new(),
        }
    }

    fn activate(&mut self, _x: i32, _y: i32) {
        self.host.show();
    }

    fn menu(&self) -> Vec<MenuItem<Self>> {
        vec![
            StandardItem {
                label: "Show".into(),
                activate: Box::new(|this: &mut Self| this.host.show()),
                ..Default::default()
            }
            .into(),
            MenuItem::Separator,
            StandardItem {
                label: "Play / Pause".into(),
                activate: Box::new(|this: &mut Self| this.host.toggle_play()),
                ..Default::default()
            }
            .into(),
            StandardItem {
                label: "Next Track".into(),
                activate: Box::new(|this: &mut Self| this.host.next_track()),
                ..Default::default()
            }
            .into(),
            StandardItem {
                label: "Previous Track".into(),
                activate: Box::new(|this: &mut Self| this.host.previous_track()),
                ..Default::default()
            }
            .into(),
            MenuItem::Separator,
            StandardItem {
                label: "Quit".into(),
                activate: Box::new(|this: &mut Self| this.host.quit()),
                ..Default::default()
            }
            .into(),
        ]
    }
}

/// Registers the tray on the current tokio runtime.
pub async fn spawn(host: Arc<dyn TrayHost>, icon: TrayIcon) -> Result<TrayHandle, ksni::Error> {
    let tray = SoneTray {
        host,
        tooltip: "Sone".into(),
        icon: ksni::Icon {
            width: icon.width,
            height: icon.height,
            data: icon.argb,
        },
    };
    // A Flatpak or Snap sandbox cannot own the well-known D-Bus name, so the tray
    // registers under the unique connection name there.
    let is_sandboxed = std::env::var("FLATPAK_ID").is_ok() || std::env::var("SNAP").is_ok();
    tray.disable_dbus_name(is_sandboxed)
        .spawn()
        .await
        .map(TrayHandle)
}

#[cfg(test)]
mod tests {
    use super::rgba_to_argb;

    #[test]
    fn pixels_are_reordered_to_argb() {
        assert_eq!(
            rgba_to_argb(&[1, 2, 3, 4, 5, 6, 7, 8]),
            [4, 1, 2, 3, 8, 5, 6, 7]
        );
    }
}
