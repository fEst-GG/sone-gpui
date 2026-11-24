use std::path::{Path, PathBuf};
use std::sync::Arc;

use sone_core::crypto::{Crypto, SEAL_OVERHEAD};

use super::header::{CHUNK_SIZE, HEADER_SIZE, SEALED_CHUNK_SIZE};
use super::{ChunkWriter, EncryptedReader, FileIdentity};
use crate::OfflineError;

struct Fixture {
    dir: tempfile::TempDir,
    crypto: Arc<Crypto>,
}

impl Fixture {
    fn new() -> Self {
        Self {
            dir: tempfile::tempdir().unwrap(),
            crypto: Arc::new(Crypto::for_tests()),
        }
    }

    fn path(&self) -> PathBuf {
        self.dir.path().join("file")
    }

    fn write(&self, bytes: &[u8]) {
        let mut writer =
            ChunkWriter::create(&self.path(), &make_identity(), self.crypto.clone()).unwrap();
        for part in bytes.chunks(10_000) {
            writer.append(part).unwrap();
        }
        assert_eq!(writer.finish().unwrap(), bytes.len() as u64);
    }

    fn open(&self, identity: &FileIdentity) -> Result<EncryptedReader, OfflineError> {
        EncryptedReader::open(&self.path(), identity, self.crypto.clone())
    }

    fn read_all(&self) -> Result<Vec<u8>, OfflineError> {
        let mut reader = self.open(&make_identity())?;
        let mut bytes = vec![0; reader.size_bytes() as usize];
        reader.read_at(0, &mut bytes)?;
        Ok(bytes)
    }

    fn edit(&self, edit: impl FnOnce(&mut Vec<u8>)) {
        let mut bytes = std::fs::read(self.path()).unwrap();
        edit(&mut bytes);
        std::fs::write(self.path(), bytes).unwrap();
    }
}

fn make_identity() -> FileIdentity {
    FileIdentity {
        user_id: 1,
        track_id: 7,
        file_id: [3; 16],
    }
}

fn make_bytes(size: usize) -> Vec<u8> {
    (0..size as u32)
        .map(|index| (index ^ (index >> 8)) as u8)
        .collect()
}

#[test]
fn every_size_around_a_chunk_boundary_is_read_back() {
    for size in [
        1,
        CHUNK_SIZE - 1,
        CHUNK_SIZE,
        CHUNK_SIZE + 1,
        3 * CHUNK_SIZE,
    ] {
        let fixture = Fixture::new();
        let bytes = make_bytes(size);
        fixture.write(&bytes);
        assert!(fixture.read_all().unwrap() == bytes, "{size}");
    }
}

#[test]
fn a_seek_reads_the_right_bytes() {
    let fixture = Fixture::new();
    let bytes = make_bytes(3 * CHUNK_SIZE + 500);
    fixture.write(&bytes);
    let mut reader = fixture.open(&make_identity()).unwrap();
    for offset in [0, 2 * CHUNK_SIZE - 7, CHUNK_SIZE, 3 * CHUNK_SIZE + 499, 10] {
        let mut buffer = vec![0; 1000];
        let count = reader.read_at(offset as u64, &mut buffer).unwrap();
        let end = bytes.len().min(offset + 1000);
        assert_eq!(buffer[..count], bytes[offset..end]);
    }
    let mut buffer = [0; 8];
    assert_eq!(reader.read_at(bytes.len() as u64, &mut buffer).unwrap(), 0);
}

#[test]
fn the_file_holds_no_plaintext() {
    let fixture = Fixture::new();
    fixture.write(&[0x5A; 2 * CHUNK_SIZE]);
    let stored = std::fs::read(fixture.path()).unwrap();
    assert!(!stored.windows(16).any(|window| window == [0x5A; 16]));
}

#[test]
fn a_changed_byte_is_detected_wherever_it_is() {
    let size = 2 * CHUNK_SIZE + 100;
    let stored_size = HEADER_SIZE + 2 * SEALED_CHUNK_SIZE + 100 + SEAL_OVERHEAD;
    for position in [
        0,
        8,
        9,
        13,
        21,
        29,
        HEADER_SIZE,
        stored_size / 2,
        stored_size - 1,
    ] {
        let fixture = Fixture::new();
        fixture.write(&make_bytes(size));
        fixture.edit(|bytes| bytes[position] ^= 1);
        assert!(
            matches!(fixture.read_all(), Err(OfflineError::Corrupted)),
            "{position}"
        );
    }
}

#[test]
fn a_file_cut_short_is_detected() {
    let size = 3 * CHUNK_SIZE;
    let cuts = [
        0,
        HEADER_SIZE - 1,
        HEADER_SIZE,
        HEADER_SIZE + SEAL_OVERHEAD - 1,
        HEADER_SIZE + 2 * SEALED_CHUNK_SIZE,
        HEADER_SIZE + 2 * SEALED_CHUNK_SIZE + 5000,
        HEADER_SIZE + 3 * SEALED_CHUNK_SIZE - 1,
    ];
    for cut in cuts {
        let fixture = Fixture::new();
        fixture.write(&make_bytes(size));
        fixture.edit(|bytes| bytes.truncate(cut));
        let result = fixture.read_all();
        assert!(matches!(result, Err(OfflineError::Corrupted)), "{cut}");
    }
}

#[test]
fn swapped_and_repeated_chunks_are_detected() {
    let chunk_at = |index: usize| {
        let start = HEADER_SIZE + index * SEALED_CHUNK_SIZE;
        start..start + SEALED_CHUNK_SIZE
    };
    let swap = |bytes: &mut Vec<u8>| {
        let first = bytes[chunk_at(0)].to_vec();
        bytes.copy_within(chunk_at(1), chunk_at(0).start);
        bytes[chunk_at(1)].copy_from_slice(&first);
    };
    let repeat = |bytes: &mut Vec<u8>| {
        let last = bytes[chunk_at(2)].to_vec();
        bytes.extend(last);
    };
    for edit in [&swap as &dyn Fn(&mut Vec<u8>), &repeat] {
        let fixture = Fixture::new();
        fixture.write(&make_bytes(3 * CHUNK_SIZE));
        fixture.edit(edit);
        assert!(matches!(fixture.read_all(), Err(OfflineError::Corrupted)));
    }
}

#[test]
fn a_file_opens_only_for_its_account_track_and_key() {
    let fixture = Fixture::new();
    fixture.write(&make_bytes(100));
    let others = [
        FileIdentity {
            user_id: 2,
            ..make_identity()
        },
        FileIdentity {
            track_id: 8,
            ..make_identity()
        },
        FileIdentity {
            file_id: [4; 16],
            ..make_identity()
        },
    ];
    for identity in others {
        assert!(fixture.open(&identity).is_err());
        let other_header = identity.to_header();
        let path = fixture.path();
        edit_header(&path, &other_header);
        assert!(fixture.open(&identity).is_err());
        edit_header(&path, &make_identity().to_header());
    }
    assert!(fixture.open(&make_identity()).is_ok());
    let other_key = Arc::new(Crypto::for_tests());
    assert!(EncryptedReader::open(&fixture.path(), &make_identity(), other_key).is_err());
}

fn edit_header(path: &Path, header: &[u8]) {
    let mut bytes = std::fs::read(path).unwrap();
    bytes[..HEADER_SIZE].copy_from_slice(header);
    std::fs::write(path, bytes).unwrap();
}

#[test]
fn a_write_is_continued_after_its_last_whole_chunk() {
    let fixture = Fixture::new();
    let bytes = make_bytes(3 * CHUNK_SIZE + 10);
    let path = fixture.path();
    let resume = || ChunkWriter::resume(&path, &make_identity(), fixture.crypto.clone());
    let mut writer = ChunkWriter::create(&path, &make_identity(), fixture.crypto.clone()).unwrap();
    writer.append(&bytes[..2 * CHUNK_SIZE + 50]).unwrap();
    drop(writer);
    fixture.edit(|stored| stored.extend([9; 20]));

    let mut writer = resume().unwrap();
    assert_eq!(writer.position(), 2 * CHUNK_SIZE as u64);
    writer.truncate(CHUNK_SIZE as u64 + 5).unwrap();
    assert_eq!(writer.position(), CHUNK_SIZE as u64);
    writer.append(&bytes[CHUNK_SIZE..]).unwrap();
    writer.finish().unwrap();

    assert!(fixture.read_all().unwrap() == bytes);
}

#[test]
fn a_write_is_continued_before_a_damaged_chunk() {
    let fixture = Fixture::new();
    let path = fixture.path();
    let mut writer = ChunkWriter::create(&path, &make_identity(), fixture.crypto.clone()).unwrap();
    writer.append(&make_bytes(3 * CHUNK_SIZE + 1)).unwrap();
    drop(writer);
    fixture.edit(|stored| stored[HEADER_SIZE + SEALED_CHUNK_SIZE + 5] ^= 1);

    let writer = ChunkWriter::resume(&path, &make_identity(), fixture.crypto.clone()).unwrap();
    assert_eq!(writer.position(), CHUNK_SIZE as u64);
    drop(writer);

    let other_identity = FileIdentity {
        track_id: 8,
        ..make_identity()
    };
    let result = ChunkWriter::resume(&path, &other_identity, fixture.crypto.clone());
    assert!(matches!(result, Err(OfflineError::Corrupted)));
}
