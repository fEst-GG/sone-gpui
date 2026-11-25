use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

use super::{PlayedTrack, QueueEntry, QueueModel, SourceList, MAX_HISTORY};
use std::sync::Arc;

fn deserialize_lenient<'de, D, T>(deserializer: D) -> Result<Vec<T>, D::Error>
where
    D: Deserializer<'de>,
    T: for<'a> Deserialize<'a>,
{
    let values = Vec::<Value>::deserialize(deserializer)?;
    Ok(values
        .into_iter()
        .filter_map(|value| serde_json::from_value(value).ok())
        .collect())
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct QueueSnapshot {
    pub user_id: u64,
    #[serde(default)]
    pub current: Option<QueueEntry>,
    #[serde(default, deserialize_with = "deserialize_lenient")]
    pub manual: Vec<QueueEntry>,
    #[serde(default, deserialize_with = "deserialize_lenient")]
    pub context: Vec<QueueEntry>,
    #[serde(default, deserialize_with = "deserialize_lenient")]
    pub history: Vec<QueueEntry>,
    #[serde(default)]
    pub original: Option<Vec<QueueEntry>>,
    #[serde(default)]
    pub source: Option<SourceList>,
    #[serde(default)]
    pub context_source: Option<SourceList>,
    #[serde(default)]
    pub uses_track_gain: bool,
}

impl QueueModel {
    pub fn snapshot(&self, user_id: u64) -> QueueSnapshot {
        let start = self.history.len().saturating_sub(MAX_HISTORY);
        QueueSnapshot {
            user_id,
            current: self.current().cloned(),
            manual: self.manual.clone(),
            context: self.context.clone(),
            history: self.history[start..]
                .iter()
                .map(|played| played.entry.clone())
                .collect(),
            original: self.original.clone(),
            source: self.source.as_deref().cloned(),
            context_source: self.context_source.as_deref().cloned(),
            uses_track_gain: self.uses_track_gain,
        }
    }

    pub fn restore(&mut self, snapshot: QueueSnapshot) {
        let content_prefs = self.content_prefs;
        let keep = |entries: Vec<QueueEntry>| -> Vec<QueueEntry> {
            entries
                .into_iter()
                .filter(|entry| !content_prefs.blocks(&entry.track))
                .collect()
        };
        let keep_source = |list: SourceList| SourceList {
            tracks: keep(list.tracks),
            ..list
        };
        let max_qid = snapshot
            .current
            .iter()
            .chain(&snapshot.manual)
            .chain(&snapshot.context)
            .chain(&snapshot.history)
            .chain(snapshot.original.iter().flatten())
            .chain(snapshot.source.iter().flat_map(|list| &list.tracks))
            .chain(snapshot.context_source.iter().flat_map(|list| &list.tracks))
            .map(|entry| entry.qid)
            .max()
            .unwrap_or_default();
        self.next_qid = self.next_qid.max(max_qid);
        self.current = snapshot
            .current
            .filter(|entry| !content_prefs.blocks(&entry.track))
            .map(|entry| PlayedTrack {
                entry,
                source: None,
                context_source: None,
                has_failed: false,
                has_source: false,
            });
        self.manual = keep(snapshot.manual);
        self.context = keep(snapshot.context);
        self.history = keep(snapshot.history)
            .into_iter()
            .map(|entry| PlayedTrack {
                entry,
                source: None,
                context_source: None,
                has_failed: false,
                has_source: false,
            })
            .collect();
        self.original = snapshot.original.map(keep);
        self.source = snapshot.source.map(|list| Arc::new(keep_source(list)));
        self.context_source = snapshot
            .context_source
            .map(|list| Arc::new(keep_source(list)));
        self.uses_track_gain = snapshot.uses_track_gain;
        if let Some(played) = self.current.as_mut() {
            played.source = self.source.clone();
            played.context_source = self.context_source.clone();
        }
    }
}
