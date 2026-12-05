use std::rc::Rc;

use gpui_kit::*;
use serde_json::Value;
use tidal_client::save_for_later::{SavedItem, SavedKind};

use super::SaveForLaterView;
use crate::pages::cards::{card_content, resolve_media_target, CardOptions};
use crate::pages::item;
use crate::pages::media_card::{CardShape, MediaCard};
use crate::pages::menu_target::build_menu_target;
use crate::pages::play::play_media;

const REMOVE_LABEL: &str = "Remove from Save for Later";

impl SaveForLaterView {
    pub(super) fn render_card(
        &self,
        item: &SavedItem,
        tracks: &Rc<Vec<Value>>,
        has_eyebrow: bool,
        card_width: f32,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let options = CardOptions {
            user_id: None,
            subtitle: None,
            is_explicit_shown: false,
        };
        let mut content = card_content(&item.raw, None, &options);
        content.shape = CardShape::Square;
        content.image = item::image(&item.raw, 320);
        content.has_play_button = item.kind != SavedKind::Video;
        content.eyebrow = has_eyebrow.then(|| item.kind.eyebrow().into());
        let key = format!("{}:{}", item.reference.kind.as_str(), item.reference.id);
        let mut card = MediaCard::new(SharedString::from(format!("saved-{key}")), content)
            .width(card_width)
            .selector(format!("saved-{key}"))
            .more_button()
            .track_heart()
            .on_click({
                let (item, tracks) = (item.clone(), tracks.clone());
                cx.listener(move |this, _, _, cx| this.activate(&item, &tracks, cx))
            })
            .on_remove(REMOVE_LABEL, {
                let item = item.clone();
                cx.listener(move |this, _, _, cx| this.remove(&item, cx))
            });
        if let Some(target) = build_menu_target(&item.raw, None, cx) {
            card = card.menu(target);
        }
        if item.kind != SavedKind::Video {
            let (item, tracks) = (item.clone(), tracks.clone());
            card = card.on_play(cx.listener(move |this, _, _, cx| {
                match resolve_media_target(&item.raw, None) {
                    Some((target, name)) => play_media(target, name, this.player.clone(), cx),
                    None => this.activate(&item, &tracks, cx),
                }
            }));
        }
        card.into_any_element()
    }
}
