use serde_json::Value;
use sone_core::SoneError;

use super::conditional::Conditional;
use super::TidalClient;

const FOLDER_PAGE_SIZE: &str = "50";

impl TidalClient {
    pub async fn get_playlist_folder_page(
        &self,
        folder_id: &str,
        offset: u32,
        cursor: Option<&str>,
        etag: Option<&str>,
    ) -> Result<Conditional<Value>, SoneError> {
        let url = format!("{}/my-collection/playlists/folders", self.base_urls.api_v2);
        let offset_text = offset.to_string();
        let mut query = vec![
            ("folderId", folder_id),
            ("offset", offset_text.as_str()),
            ("limit", FOLDER_PAGE_SIZE),
            ("order", "DATE_UPDATED"),
            ("orderDirection", "DESC"),
        ];
        query.extend(cursor.map(|cursor| ("cursor", cursor)));
        match self.get_conditional(&url, &query, etag).await? {
            Conditional::NotModified => Ok(Conditional::NotModified),
            Conditional::Modified { value, etag } => Ok(Conditional::Modified {
                value: serde_json::from_str(&value)?,
                etag,
            }),
        }
    }
}
