use std::sync::Arc;

use sone_core::sealed_file::{hash_name, write_sealed};
use sone_store::CoverKey;

use super::media::fetch_image;
use crate::cover::{make_cover_url, make_purpose};
use crate::library::OfflineContext;
use crate::OfflineError;

pub(crate) struct CoverDownload {
    pub(crate) context: Arc<OfflineContext>,
    pub(crate) key: CoverKey,
}

pub(crate) struct CoverReport {
    pub(crate) key: CoverKey,
    pub(crate) result: Result<(), OfflineError>,
}

impl CoverDownload {
    pub(crate) async fn run(self) -> CoverReport {
        let result = self.download().await;
        CoverReport {
            key: self.key,
            result,
        }
    }

    async fn download(&self) -> Result<(), OfflineError> {
        let context = &self.context;
        let url = make_cover_url(&context.options.image_base_url, &self.key);
        let bytes = fetch_image(&context.http, &url).await?;
        let name = hash_name(&[&self.key.cover_id, &self.key.size.to_string()]);
        let write_context = context.clone();
        let write_name = name.clone();
        let purpose = make_purpose(&self.key);
        tokio::task::spawn_blocking(move || {
            write_sealed(
                &write_context.crypto,
                write_context.covers.path(),
                &write_name,
                &purpose,
                &bytes,
            )
        })
        .await
        .map_err(|e| OfflineError::Io(std::io::Error::other(e)))??;
        let store = context.collection.store();
        if !store.finish_offline_cover(&self.key, &name)? {
            context.covers.remove(&name);
        }
        Ok(())
    }
}
