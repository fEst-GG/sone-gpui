use sone_store::OfflineState;

use super::DownloadQueue;
use crate::OfflineError;

impl DownloadQueue {
    pub(super) fn remove_orphans(&self) -> Result<(), OfflineError> {
        let directory = &self.context.directory;
        // A download stores its file id before it creates the file, so files listed
        // before the ids are read are never mistaken for orphans.
        let file_ids = directory.list_file_ids()?;
        let known_ids = self.context.collection.store().offline_file_ids()?;
        let orphans = file_ids.difference(&known_ids);
        orphans.for_each(|file_id| directory.remove(file_id));
        Ok(())
    }

    pub(super) fn remove_orphan_covers(&self) -> Result<(), OfflineError> {
        let directory = &self.context.covers;
        let file_ids = directory.list_file_ids()?;
        let known_ids = self.context.collection.store().offline_cover_file_ids()?;
        file_ids
            .difference(&known_ids)
            .for_each(|file_id| directory.remove(file_id));
        Ok(())
    }

    pub(super) fn discard_missing_covers(&self) -> Result<(), OfflineError> {
        let store = self.context.collection.store();
        for (key, file_id) in store.offline_cover_files()? {
            if !self.context.covers.file_path(&file_id).try_exists()? {
                store.discard_offline_cover_file(&key, &file_id)?;
            }
        }
        Ok(())
    }

    pub(super) fn discard_missing_files(&self) -> Result<(), OfflineError> {
        let store = self.context.collection.store();
        for track in store.offline_tracks()? {
            let file_id = track.file_id.filter(|_| track.state == OfflineState::Ready);
            let Some(file_id) = file_id else {
                continue;
            };
            if !self.context.directory.file_path(&file_id).try_exists()? {
                store.discard_offline_file(track.track_id, &file_id)?;
            }
        }
        Ok(())
    }
}
