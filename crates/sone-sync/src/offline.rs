use sone_core::now_secs;
use sone_store::{ItemChanges, OfflineCollection};

use crate::event::CollectionKind;
use crate::pass::SyncScope;
use crate::schedule::SyncTrigger;
use crate::{Collection, CollectionError};

impl Collection {
    pub fn enable_offline(&self, collection: &OfflineCollection) -> Result<(), CollectionError> {
        self.ensure_account(self.user_id()?)?;
        self.store.enable_offline(collection, now_secs())?;
        self.emit_changes(
            CollectionKind::TrackLists,
            ItemChanges {
                added_ids: vec![collection.id()],
                ..ItemChanges::default()
            },
        );
        if *collection != OfflineCollection::LovedTracks {
            self.requester
                .request(SyncTrigger::EditSettled(SyncScope::TrackLists));
        }
        Ok(())
    }

    pub fn disable_offline(&self, collection: &OfflineCollection) -> Result<(), CollectionError> {
        self.store.disable_offline(collection)?;
        self.emit_removal(vec![collection.id()]);
        Ok(())
    }

    pub fn disable_all_offline(&self) -> Result<(), CollectionError> {
        let collections = self.store.offline_collections()?;
        self.store.disable_all_offline()?;
        self.emit_removal(collections.iter().map(OfflineCollection::id).collect());
        Ok(())
    }

    pub(crate) fn emit_removal(&self, removed_ids: Vec<String>) {
        self.emit_changes(
            CollectionKind::TrackLists,
            ItemChanges {
                removed_ids,
                ..ItemChanges::default()
            },
        );
    }

    pub fn has_pending_favorites(&self) -> bool {
        let marker = self.pending_edits.marker();
        self.pending_edits.has_favorite_edits(marker)
    }

    pub fn record_verified_session(&self, user_id: u64) {
        if let Err(e) = self.store.record_verified_session(user_id, now_secs()) {
            log::warn!("[sync] {e}");
        }
    }
}
