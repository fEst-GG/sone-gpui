use std::sync::Arc;

use sone_services::tidal_report::{OutboxPlay, OutboxProgress, PlayOutbox, SourceType, StoredPlay};
use sone_store::{LibraryStore, OfflinePlay, PlayProgress, StoredOfflinePlay};

pub struct StoreOutbox(Arc<LibraryStore>);

impl StoreOutbox {
    pub fn new(store: Arc<LibraryStore>) -> Self {
        Self(store)
    }
}

impl PlayOutbox for StoreOutbox {
    fn begin(&self, play: &OutboxPlay) -> Option<u64> {
        let row = OfflinePlay {
            session_id: play.session_id.clone(),
            track_id: play.track_id,
            actual_track_id: play.actual_track_id,
            source_type: play
                .source
                .as_ref()
                .map(|(kind, _)| kind.as_tidal().to_string()),
            source_id: play.source.as_ref().map(|(_, id)| id.clone()),
            quality: play.quality.clone(),
            audio_mode: play.audio_mode.clone(),
            presentation: play.presentation.clone(),
            duration_secs: play.duration_secs,
            started_at_secs: to_secs(play.started_at_ms),
        };
        match self.0.begin_offline_play(&row) {
            Ok(id) => Some(id),
            Err(e) => {
                log::warn!("[reports] an offline play was not recorded: {e}");
                None
            }
        }
    }

    fn update(&self, row: u64, progress: &OutboxProgress) {
        let progress = PlayProgress {
            played_secs: progress.played_secs,
            end_position_secs: progress.end_position_secs,
            ended_at_secs: to_secs(progress.ended_at_ms),
        };
        if let Err(e) = self.0.update_offline_play(row, &progress) {
            log::warn!("[reports] an offline play was not updated: {e}");
        }
    }

    fn discard(&self, row: u64) {
        if let Err(e) = self.0.remove_offline_play(row) {
            log::warn!("[reports] an offline play was not removed: {e}");
        }
    }

    fn list_pending(&self, except_row: Option<u64>, user_id: Option<u64>) -> Vec<StoredPlay> {
        let account = self.0.account().ok().flatten();
        let owner = account.map(|account| account.user_id);
        if owner.is_none() || owner != user_id {
            return Vec::new();
        }
        match self.0.offline_plays() {
            Ok(rows) => rows
                .into_iter()
                .filter(|row| Some(row.id) != except_row)
                .map(to_stored_play)
                .collect(),
            Err(e) => {
                log::warn!("[reports] the offline plays were not read: {e}");
                Vec::new()
            }
        }
    }
}

fn to_secs(millis: i64) -> u64 {
    u64::try_from(millis / 1000).unwrap_or(0)
}

fn to_stored_play(row: StoredOfflinePlay) -> StoredPlay {
    let StoredOfflinePlay { id, play, progress } = row;
    let source = play.source_id.map(|id| {
        let kind = play.source_type.as_deref().and_then(SourceType::from_tidal);
        (kind.unwrap_or(SourceType::Item), id)
    });
    StoredPlay {
        row: id,
        play: OutboxPlay {
            session_id: play.session_id,
            track_id: play.track_id,
            actual_track_id: play.actual_track_id,
            source,
            quality: play.quality,
            audio_mode: play.audio_mode,
            presentation: play.presentation,
            duration_secs: play.duration_secs,
            started_at_ms: play.started_at_secs as i64 * 1000,
        },
        progress: OutboxProgress {
            played_secs: progress.played_secs,
            end_position_secs: progress.end_position_secs,
            ended_at_ms: progress.ended_at_secs as i64 * 1000,
        },
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use sone_services::tidal_report::{OutboxPlay, OutboxProgress, PlayOutbox, SourceType};
    use sone_store::{Account, LibraryStore};

    use super::StoreOutbox;

    fn open_outbox() -> StoreOutbox {
        let store = LibraryStore::open_in_memory().unwrap();
        let account = Account {
            user_id: 1,
            country_code: "DE".into(),
        };
        store.set_account(&account).unwrap();
        StoreOutbox::new(Arc::new(store))
    }

    fn make_play(source: Option<(SourceType, String)>) -> OutboxPlay {
        OutboxPlay {
            session_id: "session".into(),
            track_id: 5,
            actual_track_id: Some(6),
            source,
            quality: "HI_RES_LOSSLESS".into(),
            audio_mode: "STEREO".into(),
            presentation: "FULL".into(),
            duration_secs: 200,
            started_at_ms: 1_700_000_000_000,
        }
    }

    #[test]
    fn a_stored_play_comes_back_as_it_was_written() {
        let outbox = open_outbox();
        let play = make_play(Some((SourceType::Playlist, "uuid".into())));
        let row = outbox.begin(&play).unwrap();
        let progress = OutboxProgress {
            played_secs: 61.,
            end_position_secs: 62.,
            ended_at_ms: 1_700_000_062_000,
        };
        outbox.update(row, &progress);

        let claimed = outbox.list_pending(None, Some(1));

        assert_eq!(claimed.len(), 1);
        assert_eq!(claimed[0].row, row);
        assert_eq!(claimed[0].play, play);
        assert_eq!(claimed[0].progress, progress);
    }

    #[test]
    fn a_play_without_a_source_stays_without_one() {
        let outbox = open_outbox();
        outbox.begin(&make_play(None)).unwrap();

        assert_eq!(outbox.list_pending(None, Some(1))[0].play.source, None);
    }

    #[test]
    fn the_plays_of_another_account_are_not_listed() {
        let outbox = open_outbox();
        outbox.begin(&make_play(None)).unwrap();

        assert!(outbox.list_pending(None, Some(2)).is_empty());
        assert!(outbox.list_pending(None, None).is_empty());
        assert_eq!(outbox.list_pending(None, Some(1)).len(), 1);
    }
}
