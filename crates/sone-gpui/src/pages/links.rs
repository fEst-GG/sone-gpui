use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use serde_json::Value;

use super::json::JsonExt;
use crate::appearance::DerivedTheme;
use crate::navigation::{AppView, ViewSelected};

const SHRINK_STEP: f32 = 1000.;

#[derive(Debug, Clone, PartialEq)]
pub struct ArtistRef {
    pub id: u64,
    pub name: String,
}

pub fn parse_artist_refs(item: &Value) -> Vec<ArtistRef> {
    let read = |artist: &Value| {
        Some(ArtistRef {
            id: artist.count("id")?,
            name: artist.text("name").unwrap_or_default().to_string(),
        })
    };
    let artists = item.list("artists");
    if !artists.is_empty() {
        return artists.iter().filter_map(read).collect();
    }
    item.get("artist").and_then(read).into_iter().collect()
}

pub fn render_artist_links<V: EventEmitter<ViewSelected> + 'static>(
    key: impl Into<ElementId>,
    artists: &[ArtistRef],
    fallback: &'static str,
    theme: &DerivedTheme,
    cx: &mut Context<V>,
) -> Div {
    let key: ElementId = key.into();
    let links = div().flex().min_w_0().overflow_hidden().whitespace_nowrap();
    if artists.is_empty() {
        return links.child(fallback);
    }
    let hover_text = theme.text_primary;
    links.children(artists.iter().enumerate().map(|(position, artist)| {
        let view = AppView::Artist {
            artist_id: artist.id,
            name: artist.name.clone(),
        };
        let mut item = div()
            .flex()
            .min_w_0()
            .overflow_hidden()
            .when(position > 0, |this| this.child(", "))
            .child(
                div()
                    .min_w_0()
                    .overflow_hidden()
                    .text_ellipsis()
                    .id(ElementId::NamedInteger(
                        format!("{key:?}-artist").into(),
                        position as u64,
                    ))
                    .debug_selector(|| format!("artist-link-{}-{position}", artist.id))
                    .cursor_pointer()
                    .hover(move |style| style.text_color(hover_text).underline())
                    .child(artist.name.clone())
                    .on_click(cx.listener(move |_, _, _, cx| {
                        cx.stop_propagation();
                        cx.emit(ViewSelected(view.clone()));
                    })),
            );
        item.style().flex_shrink = Some(SHRINK_STEP.powi(position as i32));
        item
    }))
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{parse_artist_refs, ArtistRef};

    #[test]
    fn the_artists_list_wins_over_the_single_artist() {
        let item = json!({
            "artist": { "id": 1, "name": "Main" },
            "artists": [{ "id": 1, "name": "Main" }, { "id": 2, "name": "Guest" }]
        });
        assert_eq!(parse_artist_refs(&item).len(), 2);
        let single = json!({ "artist": { "id": 3, "name": "Solo" } });
        assert_eq!(
            parse_artist_refs(&single),
            vec![ArtistRef {
                id: 3,
                name: "Solo".into()
            }]
        );
        assert!(parse_artist_refs(&json!({})).is_empty());
    }
}
