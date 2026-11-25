use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;

use crate::crypto::{generate_bytes, Crypto};

pub const PARTIAL_SUFFIX: &str = ".part";

pub fn hash_name(parts: &[&str]) -> String {
    let [high, low] = [0xcbf2_9ce4_8422_2325_u64, 0x8422_2325_cbf2_9ce4].map(|seed| {
        let hash = parts.iter().fold(seed, |hash, part| {
            let bytes = part.bytes().chain([0xff]);
            bytes.fold(hash, |hash, byte| {
                (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3)
            })
        });
        hash
    });
    format!("{high:016x}{low:016x}")
}

pub fn write_sealed(
    crypto: &Crypto,
    directory: &Path,
    name: &str,
    purpose: &str,
    bytes: &[u8],
) -> io::Result<()> {
    let sealed = crypto
        .seal(bytes, &make_associated_data(purpose, name))
        .map_err(io::Error::other)?;
    let suffix = u64::from_le_bytes(generate_bytes());
    let partial_path = directory.join(format!("{name}.{suffix:016x}{PARTIAL_SUFFIX}"));
    let write = || -> io::Result<()> {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&partial_path)?;
        file.write_all(&sealed)?;
        file.sync_all()?;
        let path = directory.join(name);
        fs::rename(&partial_path, &path)?;
        File::open(directory)
            .and_then(|directory| directory.sync_all())
            .inspect_err(|_| {
                let _ = fs::remove_file(&path);
            })
    };
    write().inspect_err(|_| {
        let _ = fs::remove_file(&partial_path);
    })
}

pub fn read_sealed(
    crypto: &Crypto,
    directory: &Path,
    name: &str,
    purpose: &str,
) -> io::Result<Vec<u8>> {
    let sealed = fs::read(directory.join(name))?;
    crypto
        .open(&sealed, &make_associated_data(purpose, name))
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))
}

fn make_associated_data(purpose: &str, name: &str) -> Vec<u8> {
    format!("{purpose}/{name}").into_bytes()
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::io::ErrorKind;

    use super::{hash_name, read_sealed, write_sealed, PARTIAL_SUFFIX};
    use crate::crypto::Crypto;

    #[test]
    fn a_sealed_file_reads_back_and_leaves_no_partial_file() {
        let dir = tempfile::tempdir().unwrap();
        let crypto = Crypto::for_tests();

        write_sealed(&crypto, dir.path(), "name", "cover", b"image").unwrap();

        assert_eq!(
            read_sealed(&crypto, dir.path(), "name", "cover").unwrap(),
            b"image"
        );
        let names: Vec<_> = fs::read_dir(dir.path())
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        assert_eq!(names, ["name"]);
        assert!(!names[0].ends_with(PARTIAL_SUFFIX));
    }

    #[test]
    fn a_sealed_file_is_rejected_under_another_name_purpose_or_key() {
        let dir = tempfile::tempdir().unwrap();
        let crypto = Crypto::for_tests();
        write_sealed(&crypto, dir.path(), "name", "cover", b"image").unwrap();
        fs::copy(dir.path().join("name"), dir.path().join("other")).unwrap();

        for result in [
            read_sealed(&crypto, dir.path(), "other", "cover"),
            read_sealed(&crypto, dir.path(), "name", "cache"),
            read_sealed(&Crypto::for_tests(), dir.path(), "name", "cover"),
        ] {
            assert_eq!(result.unwrap_err().kind(), ErrorKind::InvalidData);
        }
    }

    #[test]
    fn a_missing_or_cut_file_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let crypto = Crypto::for_tests();
        write_sealed(&crypto, dir.path(), "name", "cover", b"image").unwrap();
        let sealed = fs::read(dir.path().join("name")).unwrap();
        fs::write(dir.path().join("name"), &sealed[..sealed.len() - 1]).unwrap();

        let cut = read_sealed(&crypto, dir.path(), "name", "cover");
        let missing = read_sealed(&crypto, dir.path(), "none", "cover");

        assert_eq!(cut.unwrap_err().kind(), ErrorKind::InvalidData);
        assert_eq!(missing.unwrap_err().kind(), ErrorKind::NotFound);
    }

    #[test]
    fn a_name_depends_on_every_part_and_keeps_its_boundaries() {
        assert_eq!(hash_name(&["ab", "160"]), hash_name(&["ab", "160"]));
        assert_eq!(hash_name(&["ab", "160"]).len(), 32);
        assert_ne!(hash_name(&["ab", "160"]), hash_name(&["ab", "320"]));
        assert_ne!(hash_name(&["a", "b160"]), hash_name(&["ab", "160"]));
        assert_eq!(
            hash_name(&["ab", "160"]),
            "c12ab3e826a34499801d1c188efe014e"
        );
    }
}
