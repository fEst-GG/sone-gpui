use crate::{EncryptedReader, OfflineError, OfflineLibrary};

pub struct OfflineReader {
    library: OfflineLibrary,
    reader: EncryptedReader,
    track_id: u64,
    file_id: String,
}

impl OfflineReader {
    pub(crate) fn new(
        library: OfflineLibrary,
        reader: EncryptedReader,
        track_id: u64,
        file_id: String,
    ) -> Self {
        Self {
            library,
            reader,
            track_id,
            file_id,
        }
    }

    pub fn size_bytes(&self) -> u64 {
        self.reader.size_bytes()
    }

    pub fn read_at(&mut self, offset: u64, buffer: &mut [u8]) -> Result<usize, OfflineError> {
        let result = self.reader.read_at(offset, buffer);
        if matches!(result, Err(OfflineError::Corrupted)) {
            self.library.discard(self.track_id, &self.file_id);
        }
        result
    }
}
