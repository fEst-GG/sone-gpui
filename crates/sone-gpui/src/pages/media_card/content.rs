use gpui_kit::*;

pub(super) const LOVED_GRADIENT: [u32; 3] = [0x450af5, 0x8e2de2, 0x00d2ff];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CardShape {
    Square,
    Video,
    Promo,
}

impl CardShape {
    pub(super) fn aspect_ratio(self) -> f32 {
        match self {
            CardShape::Square => 1.,
            CardShape::Video => 16. / 9.,
            CardShape::Promo => 11. / 8.,
        }
    }
}

pub struct CardContent {
    pub image: Option<SharedString>,
    pub title: SharedString,
    pub subtitle: SharedString,
    pub eyebrow: Option<SharedString>,
    pub shape: CardShape,
    pub is_artist: bool,
    pub is_explicit: bool,
    pub is_ai: bool,
    pub is_restricted: bool,
    pub is_loved_tracks: bool,
    pub is_folder: bool,
    pub has_play_button: bool,
    pub is_favorite: Option<bool>,
}

impl Default for CardContent {
    fn default() -> Self {
        Self {
            image: None,
            title: SharedString::default(),
            subtitle: SharedString::default(),
            eyebrow: None,
            shape: CardShape::Square,
            is_artist: false,
            is_explicit: false,
            is_ai: false,
            is_restricted: false,
            is_loved_tracks: false,
            is_folder: false,
            has_play_button: true,
            is_favorite: None,
        }
    }
}
