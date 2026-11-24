use sone_core::crypto::SEAL_OVERHEAD;

pub(crate) const CHUNK_SIZE: usize = 64 * 1024;
pub(crate) const SEALED_CHUNK_SIZE: usize = CHUNK_SIZE + SEAL_OVERHEAD;
pub(crate) const HEADER_SIZE: usize = 45;
const MAGIC: &[u8; 8] = b"SONEOFFL";
const VERSION: u8 = 1;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileIdentity {
    pub user_id: u64,
    pub track_id: u64,
    pub file_id: [u8; 16],
}

pub(crate) type Header = [u8; HEADER_SIZE];

impl FileIdentity {
    pub(crate) fn to_header(&self) -> Header {
        let mut header = [0; HEADER_SIZE];
        header[..8].copy_from_slice(MAGIC);
        header[8] = VERSION;
        header[9..13].copy_from_slice(&(CHUNK_SIZE as u32).to_le_bytes());
        header[13..21].copy_from_slice(&self.user_id.to_le_bytes());
        header[21..29].copy_from_slice(&self.track_id.to_le_bytes());
        header[29..].copy_from_slice(&self.file_id);
        header
    }
}

pub(crate) fn make_associated_data(header: &Header, chunk_index: u64, is_last: bool) -> Vec<u8> {
    let mut data = header.to_vec();
    data.extend_from_slice(&chunk_index.to_le_bytes());
    data.push(u8::from(is_last));
    data
}
