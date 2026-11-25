use super::model::{feed_subtitle, FeedEntry};
use crate::menu::{MediaTarget, MenuTarget};
use crate::navigation::{AppView, MixInfo};
use crate::pages::item;
use crate::pages::json::JsonExt;

pub fn resolve_entry_view(entry: &FeedEntry) -> Option<AppView> {
    let title = item::title(&entry.item);
    match entry.kind.as_str() {
        "mix" => Some(AppView::Mix {
            mix_id: item::id_text(&entry.item),
            info: Some(MixInfo {
                title,
                image: item::image(&entry.item, 160).map(|url| url.to_string()),
                subtitle: Some(feed_subtitle(entry)).filter(|text| !text.is_empty()),
                mix_type: entry.item.text("mixType").map(str::to_string),
                ..Default::default()
            }),
        }),
        "album" => entry
            .item
            .count("id")
            .map(|album_id| AppView::Album { album_id, title }),
        _ => None,
    }
}

pub fn build_entry_menu_target(entry: &FeedEntry) -> Option<MenuTarget> {
    match resolve_entry_view(entry)? {
        AppView::Mix {
            mix_id,
            info: Some(info),
        } => Some(MenuTarget::Media(MediaTarget::Mix { mix_id, info })),
        AppView::Album { album_id, title } => {
            Some(MenuTarget::Media(MediaTarget::Album { album_id, title }))
        }
        _ => None,
    }
}
