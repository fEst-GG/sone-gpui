use std::io::ErrorKind;

use sone_core::sealed_file::read_sealed;
use sone_store::CoverKey;

use crate::OfflineLibrary;

pub const IMAGE_BASE_URL: &str = "https://resources.tidal.com/images";

pub(crate) fn make_purpose(key: &CoverKey) -> String {
    format!("offline-cover/{}/{}", key.cover_id, key.size)
}

pub fn make_cover_url(base_url: &str, key: &CoverKey) -> String {
    let CoverKey { cover_id, size } = key;
    format!(
        "{base_url}/{}/{size}x{size}.jpg",
        cover_id.replace('-', "/")
    )
}

pub fn parse_cover_url(base_url: &str, url: &str) -> Option<CoverKey> {
    let path = url.strip_prefix(base_url)?.strip_prefix('/')?;
    let (cover_path, file_name) = path.rsplit_once('/')?;
    let (width, height) = file_name.strip_suffix(".jpg")?.split_once('x')?;
    let size: u32 = width.parse().ok().filter(|_| width == height)?;
    let is_path = cover_path
        .split('/')
        .all(|part| !part.is_empty() && part.chars().all(|c| c.is_ascii_alphanumeric()));
    is_path.then(|| CoverKey {
        cover_id: cover_path.replace('/', "-"),
        size,
    })
}

impl OfflineLibrary {
    pub fn image_base_url(&self) -> &str {
        &self.context.options.image_base_url
    }

    pub fn read_cover(&self, key: &CoverKey) -> Option<Vec<u8>> {
        let store = self.collection().store();
        let file_id = store.offline_cover_file(key).ok().flatten()?;
        let directory = &self.context.covers;
        let purpose = make_purpose(key);
        match read_sealed(&self.context.crypto, directory.path(), &file_id, &purpose) {
            Ok(bytes) => Some(bytes),
            Err(error) => {
                log::warn!("[offline] a cover file is unusable: {error}");
                let is_gone = matches!(error.kind(), ErrorKind::InvalidData | ErrorKind::NotFound);
                if is_gone && self.context.check_key().is_ok() {
                    directory.remove(&file_id);
                    let is_discarded = store.discard_offline_cover_file(key, &file_id);
                    if is_discarded.unwrap_or(false) {
                        self.context.wake_signal.notify_one();
                    }
                }
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use sone_store::CoverKey;

    use super::{make_cover_url, parse_cover_url, IMAGE_BASE_URL};

    #[test]
    fn a_cover_url_round_trips_for_every_size() {
        for size in [160, 320, 640, 1280] {
            let key = CoverKey {
                cover_id: "ab-cd-ef".into(),
                size,
            };
            let url = make_cover_url(IMAGE_BASE_URL, &key);
            assert_eq!(parse_cover_url(IMAGE_BASE_URL, &url), Some(key));
        }
        assert_eq!(
            make_cover_url(
                IMAGE_BASE_URL,
                &CoverKey {
                    cover_id: "ab-cd".into(),
                    size: 160
                }
            ),
            "https://resources.tidal.com/images/ab/cd/160x160.jpg"
        );
    }

    #[test]
    fn other_urls_are_no_cover_urls() {
        for url in [
            "https://example.com/images/ab/cd/160x160.jpg",
            "https://resources.tidal.com/images/ab/cd/160x320.jpg",
            "https://resources.tidal.com/images/ab/cd/160x160.png",
            "https://resources.tidal.com/images/160x160.jpg",
            "https://resources.tidal.com/images/ab//160x160.jpg",
            "https://resources.tidal.com/images/a.b/cd/160x160.jpg",
            "https://resources.tidal.com/imagesab/cd/160x160.jpg",
        ] {
            assert_eq!(parse_cover_url(IMAGE_BASE_URL, url), None, "{url}");
        }
    }
}
