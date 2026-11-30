use serde_json::Value;

use super::item::{self, ItemKind};
use super::json::JsonExt;
use super::media_card::{CardContent, CardShape};
use super::play::MediaTarget;
use crate::window_layout::Shell;

const SQUARE_CARD_COLUMNS: [(f32, usize); 7] = [
    (1824., 8),
    (1658., 7),
    (1444., 6),
    (1230., 5),
    (1016., 4),
    (802., 3),
    (588., 2),
];
const VIDEO_CARD_COLUMNS: [(f32, usize); 4] = [(1800., 6), (1500., 5), (1200., 4), (900., 3)];
const PROMO_CARD_COLUMNS: [(f32, usize); 3] = [(2000., 4), (1400., 3), (800., 2)];
pub const CARD_GAP: f32 = 16.;

pub fn count_card_columns(shape: CardShape, width: f32, shell: Shell) -> usize {
    let (steps, fallback, desktop_minimum): (&[(f32, usize)], usize, usize) = match shape {
        CardShape::Square => (&SQUARE_CARD_COLUMNS, 2, 3),
        CardShape::Video => (&VIDEO_CARD_COLUMNS, 2, 3),
        CardShape::Promo => (&PROMO_CARD_COLUMNS, 1, 2),
    };
    let columns = steps
        .iter()
        .find(|(min_width, _)| width >= *min_width)
        .map_or(fallback, |(_, columns)| *columns);
    match shell {
        Shell::Desktop => columns.max(desktop_minimum),
        Shell::Mobile | Shell::Tiny => columns,
    }
}

pub fn measure_card_width(shape: CardShape, container_width: f32, shell: Shell) -> f32 {
    let columns = count_card_columns(shape, container_width, shell) as f32;
    ((container_width - (columns - 1.) * CARD_GAP) / columns).max(0.)
}

pub fn resolve_card_shape(item: &Value, section_type: Option<&str>) -> CardShape {
    if item::is_magazine(item) || section_type == Some("MULTIPLE_TOP_PROMOTIONS") {
        return CardShape::Promo;
    }
    if item::kind(item, section_type) == ItemKind::Video {
        return CardShape::Video;
    }
    CardShape::Square
}

pub fn resolve_media_target(
    item: &Value,
    section_type: Option<&str>,
) -> Option<(MediaTarget, String)> {
    if item::is_my_tracks(item) {
        return Some((MediaTarget::LovedTracks, "Loved Tracks".to_string()));
    }
    let name = item::title(item);
    match item::kind(item, section_type) {
        ItemKind::Mix => Some((MediaTarget::Mix(item::mix_id(item)?), name)),
        ItemKind::Artist => Some((MediaTarget::Artist(item.count("id")?), name)),
        ItemKind::Playlist => Some((MediaTarget::Playlist(item.text("uuid")?.to_string()), name)),
        ItemKind::Album => Some((MediaTarget::Album(item.count("id")?), name)),
        _ => None,
    }
}

pub struct CardOptions {
    pub user_id: Option<u64>,
    pub subtitle: Option<String>,
    pub is_explicit_shown: bool,
}

pub fn card_content(
    item: &Value,
    section_type: Option<&str>,
    options: &CardOptions,
) -> CardContent {
    let shape = resolve_card_shape(item, section_type);
    let is_my_tracks = item::is_my_tracks(item);
    if item::is_magazine(item) || shape == CardShape::Promo {
        let promo = if item::is_magazine(item) {
            item::magazine_data(item)
        } else {
            item
        };
        let short_header = promo.text("shortHeader").filter(|text| !text.is_empty());
        let header = promo.text("header").filter(|text| !text.is_empty());
        let title = short_header.or(header).unwrap_or_default();
        let image_id = promo
            .text("imageURL")
            .filter(|text| !text.is_empty())
            .or_else(|| promo.text("imageId"))
            .unwrap_or_default();
        return CardContent {
            image: crate::artwork::to_tidal_promo_image_url(image_id),
            title: title.to_string().into(),
            subtitle: promo
                .text("shortSubHeader")
                .unwrap_or_default()
                .to_string()
                .into(),
            eyebrow: short_header.and(header).map(|text| text.to_string().into()),
            shape: CardShape::Promo,
            has_play_button: false,
            ..Default::default()
        };
    }
    let is_artist = item::kind(item, section_type) == ItemKind::Artist;
    let image = if shape == CardShape::Video {
        item.text("imageId")
            .or_else(|| item.text("image"))
            .and_then(|id| crate::artwork::to_tidal_image_url(id, 640))
    } else {
        item::image(item, 320)
    };
    CardContent {
        image,
        title: if is_my_tracks {
            "Loved Tracks".into()
        } else {
            item::title(item).into()
        },
        subtitle: options
            .subtitle
            .clone()
            .unwrap_or_else(|| item::subtitle(item, options.user_id))
            .into(),
        shape,
        is_artist,
        is_explicit: options.is_explicit_shown && item.flag("explicit") == Some(true),
        is_ai: item.flag("ai") == Some(true),
        is_loved_tracks: is_my_tracks,
        has_play_button: !is_my_tracks && item::kind(item, section_type) != ItemKind::Folder,
        is_folder: item::kind(item, section_type) == ItemKind::Folder,
        ..Default::default()
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{
        card_content, count_card_columns, measure_card_width, resolve_card_shape, CardOptions,
    };
    use crate::pages::media_card::CardShape;
    use crate::window_layout::Shell;

    #[test]
    fn a_mobile_row_follows_its_width_like_the_web_breakpoints() {
        let count = |shape, width| count_card_columns(shape, width, Shell::Mobile);
        assert_eq!(count(CardShape::Square, 500.), 2);
        assert_eq!(count(CardShape::Square, 801.), 2);
        assert_eq!(count(CardShape::Square, 802.), 3);
        assert_eq!(count(CardShape::Square, 1300.), 5);
        assert_eq!(count(CardShape::Square, 3000.), 8);
        assert_eq!(count(CardShape::Video, 1000.), 3);
        assert_eq!(count(CardShape::Promo, 500.), 1);
        assert_eq!(count(CardShape::Promo, 1400.), 3);
    }

    #[test]
    fn a_desktop_row_keeps_a_minimum_and_adds_cards_when_they_fit() {
        let count = |shape, width| count_card_columns(shape, width, Shell::Desktop);
        assert_eq!(count(CardShape::Square, 500.), 3);
        assert_eq!(count(CardShape::Square, 801.), 3);
        assert_eq!(count(CardShape::Square, 1016.), 4);
        assert_eq!(count(CardShape::Video, 600.), 3);
        assert_eq!(count(CardShape::Video, 1200.), 4);
        assert_eq!(count(CardShape::Promo, 500.), 2);
        assert_eq!(count(CardShape::Promo, 1400.), 3);
    }

    #[test]
    fn cards_split_the_row_width_minus_the_gaps() {
        assert_eq!(
            measure_card_width(CardShape::Square, 1100., Shell::Desktop),
            (1100. - 3. * 16.) / 4.
        );
    }

    #[test]
    fn a_video_card_shows_the_image_field_of_a_page_video() {
        let options = CardOptions {
            user_id: None,
            subtitle: None,
            is_explicit_shown: false,
        };
        let video = json!({ "_itemType": "VIDEO", "id": 537154263, "type": "Other",
            "title": "The Dark Forest (Visualiser Video)",
            "image": "ddb5ed6d-d21e-464d-9cf3-677a102d6082" });
        let content = card_content(&video, Some("VIDEO_LIST"), &options);
        assert_eq!(
            content.image.as_deref(),
            Some("https://resources.tidal.com/images/ddb5ed6d/d21e/464d/9cf3/677a102d6082/640x640.jpg")
        );
    }

    #[test]
    fn video_and_promo_items_get_their_own_card_shapes() {
        assert_eq!(
            resolve_card_shape(&json!({ "type": "VIDEO" }), None),
            CardShape::Video
        );
        assert_eq!(
            resolve_card_shape(&json!({ "id": 1 }), Some("MULTIPLE_TOP_PROMOTIONS")),
            CardShape::Promo
        );
        assert_eq!(
            resolve_card_shape(&json!({ "id": 1, "cover": "a" }), None),
            CardShape::Square
        );
    }

    #[test]
    fn loved_tracks_shortcuts_render_as_the_gradient_card() {
        let options = CardOptions {
            user_id: None,
            subtitle: None,
            is_explicit_shown: true,
        };
        let content = card_content(
            &json!({ "id": "tidal://my-collection/tracks" }),
            None,
            &options,
        );
        assert!(content.is_loved_tracks);
        assert_eq!(content.title.as_ref(), "Loved Tracks");
        assert!(!content.has_play_button);
    }
}
