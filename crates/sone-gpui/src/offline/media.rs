use sone_audio::local_media::{MediaOpener, MediaReader};
use sone_offline::{OfflineLibrary, OfflineReader};

pub struct OfflineOpener {
    library: OfflineLibrary,
}

struct OfflineMediaReader(OfflineReader);

impl OfflineOpener {
    pub fn new(library: OfflineLibrary) -> Self {
        Self { library }
    }
}

impl MediaOpener for OfflineOpener {
    fn open(&self, media_id: &str) -> Result<Box<dyn MediaReader>, String> {
        let track_id = media_id.parse().map_err(|_| "not a track id".to_string())?;
        let reader = self.library.open(track_id).map_err(|e| e.to_string())?;
        Ok(Box::new(OfflineMediaReader(reader)))
    }
}

impl MediaReader for OfflineMediaReader {
    fn size_bytes(&self) -> u64 {
        self.0.size_bytes()
    }

    fn read_at(&mut self, offset: u64, buffer: &mut [u8]) -> Result<usize, String> {
        self.0.read_at(offset, buffer).map_err(|e| e.to_string())
    }
}
