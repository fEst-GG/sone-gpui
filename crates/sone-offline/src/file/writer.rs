use std::fs::{File, OpenOptions};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::Path;
use std::sync::Arc;

use sone_core::crypto::Crypto;

use super::header::{
    make_associated_data, FileIdentity, Header, CHUNK_SIZE, HEADER_SIZE, SEALED_CHUNK_SIZE,
};
use crate::OfflineError;

pub(crate) struct ChunkWriter {
    crypto: Arc<Crypto>,
    file: File,
    header: Header,
    chunk_count: u64,
    buffer: Vec<u8>,
}

impl ChunkWriter {
    pub(crate) fn create(
        path: &Path,
        identity: &FileIdentity,
        crypto: Arc<Crypto>,
    ) -> Result<Self, OfflineError> {
        let header = identity.to_header();
        let mut file = open_private(path, true)?;
        file.write_all(&header)?;
        Ok(Self {
            crypto,
            file,
            header,
            chunk_count: 0,
            buffer: Vec::new(),
        })
    }

    pub(crate) fn resume(
        path: &Path,
        identity: &FileIdentity,
        crypto: Arc<Crypto>,
    ) -> Result<Self, OfflineError> {
        let mut file = open_private(path, false)?;
        let mut stored_header = [0; HEADER_SIZE];
        file.read_exact(&mut stored_header)
            .map_err(|_| OfflineError::Corrupted)?;
        let header = identity.to_header();
        if stored_header != header {
            return Err(OfflineError::Corrupted);
        }
        let mut chunk_count = 0;
        let mut sealed = vec![0; SEALED_CHUNK_SIZE];
        while file.read_exact(&mut sealed).is_ok() {
            let associated_data = make_associated_data(&header, chunk_count, false);
            if crypto.open(&sealed, &associated_data).is_err() {
                break;
            }
            chunk_count += 1;
        }
        let mut writer = Self {
            crypto,
            file,
            header,
            chunk_count,
            buffer: Vec::new(),
        };
        writer.truncate(u64::MAX)?;
        Ok(writer)
    }

    pub(crate) fn truncate(&mut self, max_bytes: u64) -> Result<(), OfflineError> {
        self.buffer.clear();
        self.chunk_count = self.chunk_count.min(max_bytes / CHUNK_SIZE as u64);
        let file_size = HEADER_SIZE as u64 + self.chunk_count * SEALED_CHUNK_SIZE as u64;
        self.file.set_len(file_size)?;
        self.file.seek(SeekFrom::Start(file_size))?;
        Ok(())
    }

    pub(crate) fn position(&self) -> u64 {
        self.chunk_count * CHUNK_SIZE as u64 + self.buffer.len() as u64
    }

    pub(crate) fn append(&mut self, bytes: &[u8]) -> Result<(), OfflineError> {
        self.buffer.extend_from_slice(bytes);
        let mut written_bytes = 0;
        // The last chunk is sealed as the last one, so a full buffer waits for more data.
        while self.buffer.len() - written_bytes > CHUNK_SIZE {
            let chunk = &self.buffer[written_bytes..written_bytes + CHUNK_SIZE];
            let sealed = self.seal(chunk, false)?;
            self.file.write_all(&sealed)?;
            self.chunk_count += 1;
            written_bytes += CHUNK_SIZE;
        }
        self.buffer.drain(..written_bytes);
        Ok(())
    }

    fn seal(&self, chunk: &[u8], is_last: bool) -> Result<Vec<u8>, OfflineError> {
        let associated_data = make_associated_data(&self.header, self.chunk_count, is_last);
        Ok(self.crypto.seal(chunk, &associated_data)?)
    }

    pub(crate) fn finish(mut self) -> Result<u64, OfflineError> {
        let size_bytes = self.position();
        let sealed = self.seal(&self.buffer, true)?;
        self.file.write_all(&sealed)?;
        self.file.sync_all()?;
        Ok(size_bytes)
    }
}

fn open_private(path: &Path, is_new: bool) -> std::io::Result<File> {
    use std::os::unix::fs::OpenOptionsExt;
    OpenOptions::new()
        .read(true)
        .write(true)
        .create(is_new)
        .truncate(is_new)
        .mode(0o600)
        .open(path)
}
