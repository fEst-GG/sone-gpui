use std::path::{Path, PathBuf};
use std::sync::{Arc, RwLock};
use std::time::Duration;

use sone_core::crypto::Crypto;
use sone_core::now_secs;
use sone_net::proxy_http::ProxiedHttp;
use sone_store::{OfflineMedia, OfflineState};
use sone_sync::Collection;
use tidal_client::tidal_api::TidalClient;
use tokio::sync::{mpsc, Notify};

use crate::cover::IMAGE_BASE_URL;
use crate::directory::{read_free_bytes, OfflineDirectory};
use crate::event::{OfflineEvent, PauseReason};
use crate::key_check::KeyCheck;
use crate::queue::DownloadQueue;
use crate::reader::OfflineReader;
use crate::{EncryptedReader, FileIdentity, OfflineError};

pub const OFFLINE_LIMIT_SECS: u64 = 30 * 24 * 60 * 60;
const CLOCK_TOLERANCE_SECS: u64 = 24 * 60 * 60;
const COVERS_FOLDER: &str = "covers";

pub type FreeSpaceProbe = Arc<dyn Fn(&Path) -> std::io::Result<u64> + Send + Sync>;

#[derive(Clone)]
pub struct OfflineOptions {
    pub directory: PathBuf,
    pub quality_ceiling: String,
    pub parallel_count: usize,
    pub min_free_bytes: u64,
    pub free_space_probe: FreeSpaceProbe,
    pub network_retry: Duration,
    pub disk_retry: Duration,
    pub track_retry_secs: u64,
    pub image_base_url: String,
}

impl OfflineOptions {
    pub fn new(directory: PathBuf, quality_ceiling: String) -> Self {
        Self {
            directory,
            quality_ceiling,
            parallel_count: 2,
            min_free_bytes: 1 << 30,
            free_space_probe: Arc::new(read_free_bytes),
            network_retry: Duration::from_secs(5),
            disk_retry: Duration::from_secs(60),
            track_retry_secs: 30,
            image_base_url: IMAGE_BASE_URL.into(),
        }
    }
}

pub(crate) struct OfflineContext {
    pub(crate) client: TidalClient,
    pub(crate) http: ProxiedHttp,
    pub(crate) crypto: Arc<Crypto>,
    pub(crate) collection: Collection,
    pub(crate) directory: OfflineDirectory,
    pub(crate) covers: OfflineDirectory,
    pub(crate) options: OfflineOptions,
    pub(crate) wake_signal: Notify,
    pub(crate) key_check: KeyCheck,
    quality_ceiling: RwLock<String>,
    pause_reason: RwLock<Option<PauseReason>>,
    events: mpsc::UnboundedSender<OfflineEvent>,
}

impl OfflineContext {
    pub(crate) fn quality_ceiling(&self) -> String {
        self.quality_ceiling
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }

    pub(crate) fn account_id(&self) -> Result<u64, OfflineError> {
        let account = self.collection.store().account()?;
        account
            .map(|account| account.user_id)
            .filter(|user_id| self.client.user_id() == Some(*user_id))
            .ok_or(OfflineError::SignedOut)
    }

    pub(crate) fn check_key(&self) -> Result<(), OfflineError> {
        self.key_check.verify(&self.crypto, self.collection.store())
    }

    pub(crate) fn check_disk_space(&self) -> Result<(), OfflineError> {
        let free_bytes = (self.options.free_space_probe)(self.directory.path())?;
        match free_bytes < self.options.min_free_bytes {
            true => Err(OfflineError::LowDiskSpace),
            false => Ok(()),
        }
    }

    pub(crate) fn report_progress(&self, track_id: u64, done_count: usize, total_count: usize) {
        self.emit(OfflineEvent::Progress {
            track_id,
            percent: (done_count * 100 / total_count.max(1)) as u8,
        });
    }

    pub(crate) fn emit(&self, event: OfflineEvent) {
        let _ = self.events.send(event);
    }

    pub(crate) fn pause_reason(&self) -> Option<PauseReason> {
        *self.pause_reason.read().unwrap_or_else(|e| e.into_inner())
    }

    pub(crate) fn set_pause(&self, reason: Option<PauseReason>) {
        let mut current = self.pause_reason.write().unwrap_or_else(|e| e.into_inner());
        let is_changed = *current != reason;
        *current = reason;
        drop(current);
        if is_changed {
            self.emit(OfflineEvent::Changed);
        }
    }
}

#[derive(Clone)]
pub struct OfflineLibrary {
    pub(crate) context: Arc<OfflineContext>,
}

impl OfflineLibrary {
    pub fn new(
        collection: Collection,
        http: ProxiedHttp,
        crypto: Arc<Crypto>,
        options: OfflineOptions,
    ) -> (Self, DownloadQueue, mpsc::UnboundedReceiver<OfflineEvent>) {
        let (events, receiver) = mpsc::unbounded_channel();
        let collection_events = collection.subscribe();
        let context = Arc::new(OfflineContext {
            client: collection.client().clone(),
            http,
            crypto,
            collection,
            directory: OfflineDirectory::new(options.directory.clone()),
            covers: OfflineDirectory::new(options.directory.join(COVERS_FOLDER)),
            quality_ceiling: RwLock::new(options.quality_ceiling.clone()),
            options,
            wake_signal: Notify::new(),
            key_check: KeyCheck::default(),
            pause_reason: RwLock::new(None),
            events,
        });
        let queue = DownloadQueue::new(context.clone(), collection_events);
        (Self { context }, queue, receiver)
    }

    pub fn collection(&self) -> &Collection {
        &self.context.collection
    }

    pub fn set_quality_ceiling(&self, quality_ceiling: &str) {
        let mut ceiling = self
            .context
            .quality_ceiling
            .write()
            .unwrap_or_else(|e| e.into_inner());
        *ceiling = quality_ceiling.to_string();
    }

    pub fn quality_ceiling(&self) -> String {
        self.context.quality_ceiling()
    }

    pub fn pause_reason(&self) -> Option<PauseReason> {
        self.context.pause_reason()
    }

    pub fn check_access(&self) -> Result<u64, OfflineError> {
        let user_id = self.context.account_id()?;
        let (from_secs, until_secs) = self.access_period()?;
        match (from_secs..=until_secs).contains(&now_secs()) {
            true => Ok(user_id),
            false => Err(OfflineError::Expired),
        }
    }

    pub(crate) fn access_period(&self) -> Result<(u64, u64), OfflineError> {
        let verified_at_secs = self.collection().store().session_verified_at_secs()?;
        Ok((
            verified_at_secs.saturating_sub(CLOCK_TOLERANCE_SECS),
            verified_at_secs + OFFLINE_LIMIT_SECS,
        ))
    }

    pub fn find(&self, track_id: u64) -> Result<OfflineMedia, OfflineError> {
        self.check_access()?;
        self.context.check_key()?;
        self.find_file(track_id).map(|(_, media)| media)
    }

    fn find_file(&self, track_id: u64) -> Result<(String, OfflineMedia), OfflineError> {
        let track = self.collection().store().offline_track(track_id)?;
        let track = track
            .filter(|track| track.state == OfflineState::Ready)
            .ok_or(OfflineError::NotDownloaded)?;
        let file_id = track.file_id.ok_or(OfflineError::NotDownloaded)?;
        if !self.context.directory.file_path(&file_id).try_exists()? {
            self.discard(track_id, &file_id);
            return Err(OfflineError::NotDownloaded);
        }
        Ok((file_id, track.media))
    }

    pub fn open(&self, track_id: u64) -> Result<OfflineReader, OfflineError> {
        let user_id = self.check_access()?;
        self.context.check_key()?;
        let (file_id, _) = self.find_file(track_id)?;
        let identity = FileIdentity {
            user_id,
            track_id,
            file_id: parse_file_id(&file_id).ok_or(OfflineError::Corrupted)?,
        };
        let path = self.context.directory.file_path(&file_id);
        match EncryptedReader::open(&path, &identity, self.context.crypto.clone()) {
            Ok(reader) => Ok(OfflineReader::new(self.clone(), reader, track_id, file_id)),
            Err(error) => {
                if matches!(error, OfflineError::Corrupted) {
                    self.discard(track_id, &file_id);
                }
                Err(error)
            }
        }
    }

    pub(crate) fn discard(&self, track_id: u64, file_id: &str) {
        match self
            .collection()
            .store()
            .discard_offline_file(track_id, file_id)
        {
            Ok(true) => {
                log::warn!("[offline] the file of track {track_id} is unusable");
                self.context.directory.remove(file_id);
                self.context.emit(OfflineEvent::Changed);
                self.context.wake_signal.notify_one();
            }
            Ok(false) => {}
            Err(e) => log::warn!("[offline] {e}"),
        }
    }
}

pub(crate) fn format_file_id(file_id: &[u8; 16]) -> String {
    format!("{:032x}", u128::from_be_bytes(*file_id))
}

pub(crate) fn parse_file_id(text: &str) -> Option<[u8; 16]> {
    (text.len() == 32)
        .then(|| u128::from_str_radix(text, 16).ok())
        .flatten()
        .map(u128::to_be_bytes)
}
