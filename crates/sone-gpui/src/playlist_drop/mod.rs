mod add;
mod pill;

use gpui_kit::*;
use tidal_client::tidal_api::TidalTrack;

use crate::appearance::DerivedTheme;
use crate::library::format_display_title;
use crate::navigation::PlaylistSummary;

pub use add::add_dropped;
pub use pill::DragPill;

#[derive(Clone, Debug, PartialEq)]
pub enum DragSource {
    Track(u64),
    Album(u64),
}

#[derive(Clone)]
pub struct PlaylistDrag {
    pub source: DragSource,
    pub label: SharedString,
}

impl PlaylistDrag {
    pub fn for_track(track: &TidalTrack) -> Self {
        Self {
            source: DragSource::Track(track.id),
            label: format_display_title(track).into(),
        }
    }

    pub fn for_album(album_id: u64, title: &str) -> Self {
        Self {
            source: DragSource::Album(album_id),
            label: title.to_string().into(),
        }
    }
}

pub fn make_draggable<E: StatefulInteractiveElement>(element: E, drag: PlaylistDrag) -> E {
    element.on_drag(drag, |drag, _, _, cx| {
        let theme = *DerivedTheme::global(cx);
        cx.new(|_| DragPill::new(drag.label.clone(), theme))
    })
}

pub fn accept_drops<E: StatefulInteractiveElement>(
    element: E,
    playlist: &PlaylistSummary,
    theme: &DerivedTheme,
) -> E {
    let highlight = theme.accent.alpha(0.18);
    let (uuid, title) = (playlist.uuid.clone(), playlist.title.clone());
    element
        .drag_over::<PlaylistDrag>(move |style, _, _, _| style.bg(highlight))
        .on_drop(move |drag: &PlaylistDrag, _, cx| {
            add_dropped(drag, uuid.clone(), title.clone(), cx)
        })
}
