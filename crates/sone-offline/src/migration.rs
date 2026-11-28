use std::fs;
use std::io;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};

const STAGING_NAME: &str = ".offline-migrating";

#[derive(Debug, PartialEq, Eq)]
enum MigrationOutcome {
    Absent,
    Moved,
    BothPopulated,
}

pub fn prepare_directory(old: &Path, new: &Path) -> PathBuf {
    match migrate(old, new) {
        Ok(MigrationOutcome::Moved) => {
            log::info!("[offline] downloads moved to {}", new.display());
            new.to_path_buf()
        }
        Ok(MigrationOutcome::BothPopulated) => {
            log::warn!(
                "[offline] {} and {} both hold downloads; using the second, the first is untouched",
                old.display(),
                new.display()
            );
            new.to_path_buf()
        }
        Ok(MigrationOutcome::Absent) => new.to_path_buf(),
        Err(e) => {
            log::error!(
                "[offline] downloads were not moved to {}, using {}: {e}",
                new.display(),
                old.display()
            );
            old.to_path_buf()
        }
    }
}

fn migrate(old: &Path, new: &Path) -> io::Result<MigrationOutcome> {
    if !old.try_exists()? {
        return Ok(MigrationOutcome::Absent);
    }
    if is_populated(new)? {
        return match is_populated(old)? {
            true => Ok(MigrationOutcome::BothPopulated),
            false => Ok(MigrationOutcome::Absent),
        };
    }
    let parent = new
        .parent()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "no parent directory"))?;
    fs::create_dir_all(parent)?;
    match fs::rename(old, new) {
        Ok(()) => sync_parent(parent),
        Err(e) if e.kind() == io::ErrorKind::CrossesDevices => copy_then_remove(old, new)?,
        Err(e) => return Err(e),
    }
    Ok(MigrationOutcome::Moved)
}

fn copy_then_remove(old: &Path, new: &Path) -> io::Result<()> {
    let parent = new
        .parent()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "no parent directory"))?;
    let staging = parent.join(STAGING_NAME);
    match fs::remove_dir_all(&staging) {
        Err(e) if e.kind() != io::ErrorKind::NotFound => return Err(e),
        _ => {}
    }
    let result = copy_tree(old, &staging).and_then(|()| fs::rename(&staging, new));
    if let Err(e) = result {
        let _ = fs::remove_dir_all(&staging);
        return Err(e);
    }
    sync_parent(parent);
    // The copy is complete and durable here; a failure only leaves the old files behind.
    if let Err(e) = fs::remove_dir_all(old) {
        log::warn!("[offline] {} was not removed: {e}", old.display());
    }
    Ok(())
}

fn copy_tree(source: &Path, target: &Path) -> io::Result<()> {
    fs::DirBuilder::new().mode(0o700).create(target)?;
    for entry in fs::read_dir(source)? {
        let entry = entry?;
        let target = target.join(entry.file_name());
        let file_type = entry.file_type()?;
        if file_type.is_dir() {
            copy_tree(&entry.path(), &target)?;
        } else if file_type.is_file() {
            let length = fs::copy(entry.path(), &target)?;
            let copy = fs::File::open(&target)?;
            copy.sync_all()?;
            if copy.metadata()?.len() != length {
                return Err(io::Error::other("a copied file has the wrong size"));
            }
        } else {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                format!("{} is not a regular file", entry.path().display()),
            ));
        }
    }
    sync_directory(target)
}

fn sync_parent(parent: &Path) {
    if let Err(e) = sync_directory(parent) {
        log::warn!("[offline] {} was not synced: {e}", parent.display());
    }
}

fn sync_directory(path: &Path) -> io::Result<()> {
    fs::File::open(path)?.sync_all()
}

fn is_populated(path: &Path) -> io::Result<bool> {
    match fs::read_dir(path) {
        Ok(mut entries) => Ok(entries.next().is_some()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e),
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;

    use super::{copy_then_remove, prepare_directory, STAGING_NAME};

    fn write_downloads(directory: &Path) {
        fs::create_dir_all(directory.join("covers")).unwrap();
        fs::write(directory.join("track"), "audio").unwrap();
        fs::write(directory.join("covers").join("cover"), "image").unwrap();
    }

    fn read_downloads(directory: &Path) -> (String, String) {
        let track = fs::read_to_string(directory.join("track")).unwrap();
        let cover = fs::read_to_string(directory.join("covers").join("cover")).unwrap();
        (track, cover)
    }

    fn expected() -> (String, String) {
        ("audio".into(), "image".into())
    }

    #[test]
    fn a_fresh_install_uses_the_new_directory() {
        let dir = tempfile::tempdir().unwrap();
        let old = dir.path().join("config").join("offline");
        let new = dir.path().join("data").join("offline");

        assert_eq!(prepare_directory(&old, &new), new);
        assert!(!old.exists());
        assert!(!new.exists());
    }

    #[test]
    fn downloads_move_to_the_new_directory() {
        let dir = tempfile::tempdir().unwrap();
        let old = dir.path().join("config").join("offline");
        let new = dir.path().join("data").join("sone").join("offline");
        write_downloads(&old);

        assert_eq!(prepare_directory(&old, &new), new);
        assert_eq!(read_downloads(&new), expected());
        assert!(!old.exists());
    }

    #[test]
    fn an_empty_new_directory_is_replaced_by_the_old_downloads() {
        let dir = tempfile::tempdir().unwrap();
        let old = dir.path().join("config").join("offline");
        let new = dir.path().join("data").join("offline");
        write_downloads(&old);
        fs::create_dir_all(&new).unwrap();

        assert_eq!(prepare_directory(&old, &new), new);
        assert_eq!(read_downloads(&new), expected());
        assert!(!old.exists());
    }

    #[test]
    fn two_populated_directories_keep_the_old_one_untouched() {
        let dir = tempfile::tempdir().unwrap();
        let old = dir.path().join("config").join("offline");
        let new = dir.path().join("data").join("offline");
        write_downloads(&old);
        fs::create_dir_all(&new).unwrap();
        fs::write(new.join("other"), "new").unwrap();

        assert_eq!(prepare_directory(&old, &new), new);
        assert_eq!(read_downloads(&old), expected());
        assert_eq!(fs::read_to_string(new.join("other")).unwrap(), "new");
        assert!(!new.join("track").exists());
    }

    #[test]
    fn a_second_run_changes_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let old = dir.path().join("config").join("offline");
        let new = dir.path().join("data").join("offline");
        write_downloads(&old);

        prepare_directory(&old, &new);
        assert_eq!(prepare_directory(&old, &new), new);
        assert_eq!(read_downloads(&new), expected());
        assert!(!old.exists());
    }

    #[test]
    fn a_failed_move_keeps_the_old_directory_in_use() {
        let dir = tempfile::tempdir().unwrap();
        let old = dir.path().join("config").join("offline");
        let data = dir.path().join("data");
        let new = data.join("offline");
        write_downloads(&old);
        fs::write(&data, "not a directory").unwrap();

        assert_eq!(prepare_directory(&old, &new), old);
        assert!(copy_then_remove(&old, &new).is_err());
        assert_eq!(read_downloads(&old), expected());
        assert!(!new.exists());
    }

    #[test]
    fn a_failed_copy_leaves_no_staging_directory() {
        let dir = tempfile::tempdir().unwrap();
        let old = dir.path().join("config").join("offline");
        let new = dir.path().join("data").join("offline");
        write_downloads(&old);
        fs::create_dir_all(&new).unwrap();
        fs::write(new.join("other"), "x").unwrap();
        let staging = dir.path().join("data").join(STAGING_NAME);

        assert!(copy_then_remove(&old, &new).is_err());
        assert_eq!(read_downloads(&old), expected());
        assert!(!staging.exists());
    }

    #[test]
    fn copying_across_filesystems_ends_with_a_complete_new_directory() {
        let dir = tempfile::tempdir().unwrap();
        let old = dir.path().join("config").join("offline");
        let new = dir.path().join("data").join("offline");
        write_downloads(&old);
        fs::create_dir_all(new.parent().unwrap()).unwrap();
        fs::create_dir_all(new.parent().unwrap().join(STAGING_NAME)).unwrap();

        copy_then_remove(&old, &new).unwrap();

        assert_eq!(read_downloads(&new), expected());
        assert!(!old.exists());
        assert!(!new.parent().unwrap().join(STAGING_NAME).exists());
    }

    #[test]
    fn a_symlink_in_the_old_directory_stops_the_copy() {
        let dir = tempfile::tempdir().unwrap();
        let old = dir.path().join("config").join("offline");
        let new = dir.path().join("data").join("offline");
        write_downloads(&old);
        std::os::unix::fs::symlink("track", old.join("link")).unwrap();
        fs::create_dir_all(new.parent().unwrap()).unwrap();

        assert!(copy_then_remove(&old, &new).is_err());
        assert_eq!(read_downloads(&old), expected());
        assert!(!new.exists());
    }
}
