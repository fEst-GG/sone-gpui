use std::fs::File;
use std::io::ErrorKind;
use std::os::unix::fs::FileExt;
use std::path::Path;
use std::sync::Arc;

use sone_core::crypto::{Crypto, SEAL_OVERHEAD};

use super::header::{
    make_associated_data, FileIdentity, Header, CHUNK_SIZE, HEADER_SIZE, SEALED_CHUNK_SIZE,
};
use crate::OfflineError;

pub struct EncryptedReader {
    crypto: Arc<Crypto>,
    file: File,
    header: Header,
    chunk_count: u64,
    last_chunk_size: usize,
    current_chunk: Option<(u64, Vec<u8>)>,
}

impl EncryptedReader {
    pub fn open(
        path: &Path,
        identity: &FileIdentity,
        crypto: Arc<Crypto>,
    ) -> Result<Self, OfflineError> {
        let file = File::open(path)?;
        let mut stored_header = [0; HEADER_SIZE];
        file.read_exact_at(&mut stored_header, 0)
            .map_err(describe_read_error)?;
        let header = identity.to_header();
        if stored_header != header {
            return Err(OfflineError::Corrupted);
        }
        let sealed_bytes = file.metadata()?.len() - HEADER_SIZE as u64;
        let chunk_count = sealed_bytes.div_ceil(SEALED_CHUNK_SIZE as u64);
        if chunk_count == 0 {
            return Err(OfflineError::Corrupted);
        }
        let last_sealed_size = sealed_bytes - (chunk_count - 1) * SEALED_CHUNK_SIZE as u64;
        let last_chunk_size = (last_sealed_size as usize)
            .checked_sub(SEAL_OVERHEAD)
            .ok_or(OfflineError::Corrupted)?;
        let mut reader = Self {
            crypto,
            file,
            header,
            chunk_count,
            last_chunk_size,
            current_chunk: None,
        };
        reader.load_chunk(chunk_count - 1)?;
        Ok(reader)
    }

    pub fn size_bytes(&self) -> u64 {
        (self.chunk_count - 1) * CHUNK_SIZE as u64 + self.last_chunk_size as u64
    }

    pub fn read_at(&mut self, offset: u64, buffer: &mut [u8]) -> Result<usize, OfflineError> {
        let mut read_bytes = 0;
        while read_bytes < buffer.len() && offset + (read_bytes as u64) < self.size_bytes() {
            let position = offset + read_bytes as u64;
            let chunk = self.load_chunk(position / CHUNK_SIZE as u64)?;
            let rest = &chunk[(position % CHUNK_SIZE as u64) as usize..];
            let count = rest.len().min(buffer.len() - read_bytes);
            buffer[read_bytes..read_bytes + count].copy_from_slice(&rest[..count]);
            read_bytes += count;
        }
        Ok(read_bytes)
    }

    fn load_chunk(&mut self, index: u64) -> Result<&[u8], OfflineError> {
        let is_loaded = matches!(&self.current_chunk, Some((current, _)) if *current == index);
        if !is_loaded {
            let chunk = self.read_chunk(index)?;
            self.current_chunk = Some((index, chunk));
        }
        let chunk = self.current_chunk.as_ref().map(|(_, chunk)| &chunk[..]);
        chunk.ok_or(OfflineError::Corrupted)
    }

    fn read_chunk(&self, index: u64) -> Result<Vec<u8>, OfflineError> {
        let is_last = index + 1 == self.chunk_count;
        let sealed_size = match is_last {
            true => self.last_chunk_size + SEAL_OVERHEAD,
            false => SEALED_CHUNK_SIZE,
        };
        let mut sealed = vec![0; sealed_size];
        let position = HEADER_SIZE as u64 + index * SEALED_CHUNK_SIZE as u64;
        self.file
            .read_exact_at(&mut sealed, position)
            .map_err(describe_read_error)?;
        let associated_data = make_associated_data(&self.header, index, is_last);
        self.crypto
            .open(&sealed, &associated_data)
            .map_err(|_| OfflineError::Corrupted)
    }
}

fn describe_read_error(error: std::io::Error) -> OfflineError {
    match error.kind() {
        ErrorKind::UnexpectedEof => OfflineError::Corrupted,
        _ => OfflineError::Io(error),
    }
}
