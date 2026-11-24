use std::future::Future;
use std::sync::Arc;

use sone_core::crypto::{generate_bytes, Crypto};
use sone_core::now_secs;
use sone_store::{Normalization, OfflineMedia, OfflineTrack, PartialFile};
use tidal_client::tidal_api::TrackManifest;
use tokio::sync::watch;

use super::media::{check_init_segment, fetch_segment};
use super::plan::{parse_plan, DownloadPlan};
use crate::file::{ChunkWriter, FileIdentity};
use crate::library::{format_file_id, parse_file_id, OfflineContext};
use crate::OfflineError;

pub(crate) struct TrackDownload {
    pub(crate) context: Arc<OfflineContext>,
    pub(crate) track: OfflineTrack,
    pub(crate) user_id: u64,
    pub(crate) cancel_signal: watch::Receiver<bool>,
}

pub(crate) struct DownloadReport {
    pub(crate) track_id: u64,
    pub(crate) file_id: Option<String>,
    pub(crate) result: Result<(), OfflineError>,
}

struct OpenFile {
    writer: ChunkWriter,
    partial_file: PartialFile,
}

impl TrackDownload {
    pub(crate) async fn run(mut self) -> DownloadReport {
        let mut file_id = self.track.file_id.clone();
        let result = self.download(&mut file_id).await;
        DownloadReport {
            track_id: self.track.track_id,
            file_id,
            result,
        }
    }

    async fn download(&mut self, file_id: &mut Option<String>) -> Result<(), OfflineError> {
        let manifest = self.read_manifest().await?;
        let plan = parse_plan(&manifest.decode()?)?;
        let file = self.open_file(&plan).await?;
        *file_id = Some(file.partial_file.file_id.clone());
        let file = self.download_segments(&plan, file).await?;
        self.finish(file, &manifest, &plan).await
    }

    async fn read_manifest(&mut self) -> Result<TrackManifest, OfflineError> {
        let context = self.context.clone();
        let quality_ceiling = context.quality_ceiling();
        let request = context
            .client
            .get_download_manifest(self.track.track_id, &quality_ceiling);
        let manifest = until_cancelled(&mut self.cancel_signal, request).await??;
        if manifest.is_protected {
            return Err(OfflineError::Protected);
        }
        if manifest.is_preview {
            return Err(OfflineError::Preview);
        }
        Ok(manifest)
    }

    fn identify(&self, file_id: [u8; 16]) -> FileIdentity {
        FileIdentity {
            user_id: self.user_id,
            track_id: self.track.track_id,
            file_id,
        }
    }

    async fn open_file(&self, plan: &DownloadPlan) -> Result<OpenFile, OfflineError> {
        let directory = self.context.directory.clone();
        let crypto = self.context.crypto.clone();
        let stored_file = self.track.partial_file.clone();
        if let Some(file) = stored_file.filter(|file| file.fingerprint == plan.fingerprint) {
            if let Some(file_id) = parse_file_id(&file.file_id) {
                let identity = self.identify(file_id);
                let crypto = crypto.clone();
                let path = directory.partial_path(&file.file_id);
                let stored_bytes = file.segment_sizes.iter().sum();
                let opened = run_blocking(move || {
                    let mut writer = ChunkWriter::resume(&path, &identity, crypto)?;
                    if writer.position() > stored_bytes {
                        writer.truncate(stored_bytes)?;
                    }
                    Ok(writer)
                })
                .await;
                if let Ok(writer) = opened {
                    return Ok(OpenFile {
                        writer,
                        partial_file: file,
                    });
                }
            }
        }
        if let Some(file_id) = &self.track.file_id {
            directory.remove(file_id);
        }
        self.create_file(plan, crypto).await
    }

    async fn create_file(
        &self,
        plan: &DownloadPlan,
        crypto: Arc<Crypto>,
    ) -> Result<OpenFile, OfflineError> {
        let file_id = generate_bytes();
        let identity = self.identify(file_id);
        let partial_file = PartialFile {
            file_id: format_file_id(&file_id),
            fingerprint: plan.fingerprint.clone(),
            segment_sizes: Vec::new(),
        };
        if !self.save(&partial_file)? {
            return Err(OfflineError::Cancelled);
        }
        let path = self.context.directory.partial_path(&partial_file.file_id);
        let writer = run_blocking(move || ChunkWriter::create(&path, &identity, crypto)).await?;
        Ok(OpenFile {
            writer,
            partial_file,
        })
    }

    fn save(&self, partial_file: &PartialFile) -> Result<bool, OfflineError> {
        let store = self.context.collection.store();
        Ok(store.save_partial_file(self.track.track_id, partial_file)?)
    }

    async fn download_segments(
        &mut self,
        plan: &DownloadPlan,
        file: OpenFile,
    ) -> Result<OpenFile, OfflineError> {
        let OpenFile {
            mut writer,
            mut partial_file,
        } = file;
        let mut offset = 0;
        for (index, url) in plan.urls.iter().enumerate() {
            let position = writer.position();
            let known_size = partial_file.segment_sizes.get(index).copied();
            if let Some(size) = known_size.filter(|size| offset + size <= position) {
                offset += size;
                continue;
            }
            let bytes = self.fetch(url).await?;
            if index == 0 {
                check_init_segment(&bytes)?;
            }
            let size = bytes.len() as u64;
            if known_size.is_some_and(|known_size| known_size != size) {
                return Err(OfflineError::Corrupted);
            }
            let skipped_bytes = (position - offset) as usize;
            writer = run_blocking(move || {
                writer.append(&bytes[skipped_bytes..])?;
                Ok(writer)
            })
            .await?;
            offset += size;
            if known_size.is_none() {
                partial_file.segment_sizes.push(size);
            }
            if !self.save(&partial_file)? {
                return Err(OfflineError::Cancelled);
            }
            self.context
                .report_progress(self.track.track_id, index + 1, plan.urls.len());
        }
        Ok(OpenFile {
            writer,
            partial_file,
        })
    }

    async fn fetch(&mut self, url: &str) -> Result<Vec<u8>, OfflineError> {
        self.context.check_disk_space()?;
        if let Some(retry_secs) = self.context.client.gate().cooling_down() {
            return Err(OfflineError::RateLimited { retry_secs });
        }
        let context = self.context.clone();
        let request = fetch_segment(&context.http, url);
        until_cancelled(&mut self.cancel_signal, request).await?
    }

    async fn finish(
        &self,
        file: OpenFile,
        manifest: &TrackManifest,
        plan: &DownloadPlan,
    ) -> Result<(), OfflineError> {
        let file_id = file.partial_file.file_id;
        let writer = file.writer;
        let directory = self.context.directory.clone();
        let published_id = file_id.clone();
        let size_bytes = run_blocking(move || {
            let size_bytes = writer.finish()?;
            directory.publish(&published_id)?;
            Ok(size_bytes)
        })
        .await?;
        let media = OfflineMedia {
            size_bytes,
            quality: manifest.quality.clone(),
            codec: plan.codec.clone(),
            bit_depth: plan.bit_depth,
            sample_rate: plan.sample_rate,
            normalization: Normalization {
                track_replay_gain: manifest.track_replay_gain,
                track_peak_amplitude: manifest.track_peak_amplitude,
                album_replay_gain: manifest.album_replay_gain,
                album_peak_amplitude: manifest.album_peak_amplitude,
            },
        };
        let store = self.context.collection.store();
        let is_wanted =
            store.finish_offline_track(self.track.track_id, &file_id, &media, now_secs())?;
        match is_wanted {
            true => Ok(()),
            false => Err(OfflineError::Cancelled),
        }
    }
}

async fn run_blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, OfflineError> + Send + 'static,
) -> Result<T, OfflineError> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|e| OfflineError::Io(std::io::Error::other(e)))?
}

async fn until_cancelled<T>(
    cancel_signal: &mut watch::Receiver<bool>,
    work: impl Future<Output = T>,
) -> Result<T, OfflineError> {
    tokio::select! {
        biased;
        _ = cancel_signal.wait_for(|is_cancelled| *is_cancelled) => Err(OfflineError::Cancelled),
        value = work => Ok(value),
    }
}
