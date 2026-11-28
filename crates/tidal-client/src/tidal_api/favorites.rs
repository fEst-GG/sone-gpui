use std::collections::HashMap;

use serde::Deserialize;
use serde_json::Value;
use sone_core::SoneError;

use super::conditional::Conditional;
use super::transport::check_status;
use super::{check_id, TidalClient};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum FavoriteKind {
    Track,
    Album,
    Artist,
    Playlist,
    Video,
    Mix,
}

impl FavoriteKind {
    pub const ALL: [Self; 6] = [
        Self::Track,
        Self::Album,
        Self::Artist,
        Self::Playlist,
        Self::Video,
        Self::Mix,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Track => "tracks",
            Self::Album => "albums",
            Self::Artist => "artists",
            Self::Playlist => "playlists",
            Self::Video => "videos",
            Self::Mix => "mixes",
        }
    }

    fn ids_key(self) -> Option<&'static str> {
        match self {
            Self::Track => Some("TRACK"),
            Self::Album => Some("ALBUM"),
            Self::Artist => Some("ARTIST"),
            Self::Playlist => Some("PLAYLIST"),
            Self::Video => Some("VIDEO"),
            Self::Mix => None,
        }
    }

    fn form_key(self) -> &'static str {
        match self {
            Self::Track => "trackId",
            Self::Album => "albumId",
            Self::Artist => "artistId",
            Self::Playlist => "uuid",
            Self::Video => "videoIds",
            Self::Mix => "mixIds",
        }
    }

    pub fn max_page_size(self) -> u32 {
        match self {
            Self::Video | Self::Mix => 50,
            _ => 1000,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct FavoriteEntry {
    pub id: String,
    pub added_at: String,
    pub item: Value,
}

#[derive(Debug, Clone, PartialEq)]
pub struct FavoritesPage {
    pub entries: Vec<FavoriteEntry>,
    pub item_count: u32,
    pub total_number_of_items: Option<u32>,
    pub cursor: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct FavoritesBody {
    items: Vec<Value>,
    #[serde(default)]
    total_number_of_items: Option<u32>,
    #[serde(default)]
    cursor: Option<String>,
}

fn read_text(value: &Value, key: &str) -> Option<String> {
    value.get(key).and_then(Value::as_str).map(str::to_string)
}

fn read_id(item: &Value) -> Option<String> {
    read_text(item, "uuid")
        .or_else(|| read_text(item, "id"))
        .or_else(|| {
            item.get("id")
                .and_then(Value::as_u64)
                .map(|id| id.to_string())
        })
}

fn parse_entry(kind: FavoriteKind, entry: Value) -> Option<FavoriteEntry> {
    if kind == FavoriteKind::Mix {
        return Some(FavoriteEntry {
            id: read_id(&entry)?,
            added_at: read_text(&entry, "dateAdded").unwrap_or_default(),
            item: entry,
        });
    }
    let item = entry.get("item")?.clone();
    Some(FavoriteEntry {
        id: read_id(&item)?,
        added_at: read_text(&entry, "created").unwrap_or_default(),
        item,
    })
}

impl TidalClient {
    pub async fn get_favorite_ids(
        &self,
        user_id: u64,
        etag: Option<&str>,
    ) -> Result<Conditional<HashMap<FavoriteKind, Vec<String>>>, SoneError> {
        let url = format!("{}/users/{user_id}/favorites/ids", self.base_urls.api_v1);
        let (body, etag) = match self.get_conditional(&url, &[], etag).await? {
            Conditional::NotModified => return Ok(Conditional::NotModified),
            Conditional::Modified { value, etag } => (value, etag),
        };
        let mut ids_by_key: HashMap<String, Vec<String>> = serde_json::from_str(&body)?;
        let value = FavoriteKind::ALL
            .into_iter()
            .filter_map(|kind| Some((kind, ids_by_key.remove(kind.ids_key()?)?)))
            .collect();
        Ok(Conditional::Modified { value, etag })
    }

    pub async fn get_favorites_page(
        &self,
        user_id: u64,
        kind: FavoriteKind,
        offset: u32,
        cursor: Option<&str>,
    ) -> Result<FavoritesPage, SoneError> {
        let url = match kind {
            FavoriteKind::Mix => format!("{}/favorites/mixes", self.base_urls.api_v2),
            _ => format!(
                "{}/users/{user_id}/favorites/{}",
                self.base_urls.api_v1,
                kind.as_str()
            ),
        };
        let offset_text = offset.to_string();
        let limit_text = kind.max_page_size().to_string();
        let mut query = vec![
            ("offset", offset_text.as_str()),
            ("limit", limit_text.as_str()),
            ("order", "DATE"),
            ("orderDirection", "DESC"),
        ];
        query.extend(cursor.map(|cursor| ("cursor", cursor)));
        let body = match self.get_conditional(&url, &query, None).await? {
            Conditional::Modified { value, .. } => value,
            Conditional::NotModified => {
                return Err(SoneError::Parse("304 to an unconditional request".into()))
            }
        };
        let body: FavoritesBody = serde_json::from_str(&body)?;
        Ok(FavoritesPage {
            item_count: body.items.len() as u32,
            entries: body
                .items
                .into_iter()
                .filter_map(|entry| parse_entry(kind, entry))
                .collect(),
            total_number_of_items: body.total_number_of_items,
            cursor: body.cursor.filter(|cursor| !cursor.is_empty()),
        })
    }

    pub async fn set_favorite(
        &self,
        user_id: u64,
        kind: FavoriteKind,
        id: &str,
        is_favorite: bool,
    ) -> Result<(), SoneError> {
        let id = check_id(id)?;
        if kind == FavoriteKind::Mix {
            return match is_favorite {
                true => self.add_favorite_mix(id).await,
                false => self.remove_favorite_mix(id).await,
            };
        }
        let url = format!(
            "{}/users/{user_id}/favorites/{}",
            self.base_urls.api_v1,
            kind.as_str()
        );
        let country_code = self.country_code();
        let response = self
            .execute(|client| {
                let request = if is_favorite {
                    let mut form = vec![(kind.form_key(), id)];
                    if kind == FavoriteKind::Video {
                        form.push(("onArtifactNotFound", "FAIL"));
                    }
                    client.post(&url).form(&form)
                } else {
                    client.delete(format!("{url}/{id}"))
                };
                request.query(&[("countryCode", country_code.as_str())])
            })
            .await?;
        check_status(response).await.map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use fake_tidal::FakeTidal;

    use super::super::test_support::{connect, USER_ID};
    use super::super::Conditional;
    use super::FavoriteKind;

    #[tokio::test]
    async fn every_kind_can_be_liked_listed_and_unliked() {
        let server = FakeTidal::start().await;
        server.state().add_playlist("7", "Road", &[]);
        let client = connect(&server, "token-0");
        for kind in FavoriteKind::ALL {
            client.set_favorite(USER_ID, kind, "7", true).await.unwrap();
            let page = client
                .get_favorites_page(USER_ID, kind, 0, None)
                .await
                .unwrap();
            assert_eq!(page.entries[0].id, "7", "{kind:?}");
            assert!(!page.entries[0].added_at.is_empty(), "{kind:?}");
            client
                .set_favorite(USER_ID, kind, "7", false)
                .await
                .unwrap();
            let page = client
                .get_favorites_page(USER_ID, kind, 0, None)
                .await
                .unwrap();
            assert!(page.entries.is_empty(), "{kind:?}");
        }
    }

    #[tokio::test]
    async fn unchanged_ids_are_not_sent_twice() {
        let server = FakeTidal::start().await;
        server.state().like("tracks", 7);
        let client = connect(&server, "token-0");

        let Conditional::Modified { value, etag } =
            client.get_favorite_ids(USER_ID, None).await.unwrap()
        else {
            panic!("the first answer carries the ids");
        };
        assert_eq!(value[&FavoriteKind::Track], vec!["7"]);
        let etag = etag.unwrap();

        let unchanged_ids = client.get_favorite_ids(USER_ID, Some(&etag)).await.unwrap();
        assert_eq!(unchanged_ids, Conditional::NotModified);

        server.state().unlike("tracks", 7);
        let changed_ids = client.get_favorite_ids(USER_ID, Some(&etag)).await.unwrap();
        assert!(matches!(changed_ids, Conditional::Modified { .. }));
    }
}
