use std::collections::HashSet;
use std::ffi::CString;
use std::fs;
use std::io;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};

use sone_core::sealed_file::PARTIAL_SUFFIX;

#[derive(Debug, Clone)]
pub(crate) struct OfflineDirectory {
    path: PathBuf,
}

impl OfflineDirectory {
    pub(crate) fn new(path: PathBuf) -> Self {
        Self { path }
    }

    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    pub(crate) fn create(&self) -> io::Result<()> {
        fs::DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&self.path)
    }

    pub(crate) fn file_path(&self, file_id: &str) -> PathBuf {
        self.path.join(file_id)
    }

    pub(crate) fn partial_path(&self, file_id: &str) -> PathBuf {
        self.path.join(format!("{file_id}{PARTIAL_SUFFIX}"))
    }

    pub(crate) fn publish(&self, file_id: &str) -> io::Result<()> {
        fs::rename(self.partial_path(file_id), self.file_path(file_id))?;
        fs::File::open(&self.path)?.sync_all()
    }

    pub(crate) fn remove(&self, file_id: &str) {
        for path in [self.file_path(file_id), self.partial_path(file_id)] {
            match fs::remove_file(&path) {
                Err(e) if e.kind() != io::ErrorKind::NotFound => {
                    log::warn!("[offline] {} was not deleted: {e}", path.display());
                }
                _ => {}
            }
        }
    }

    pub(crate) fn list_file_ids(&self) -> io::Result<HashSet<String>> {
        let mut file_ids = HashSet::new();
        for entry in fs::read_dir(&self.path)? {
            let entry = entry?;
            if entry.file_type()?.is_dir() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            let file_id = name.strip_suffix(PARTIAL_SUFFIX).unwrap_or(&name);
            file_ids.insert(file_id.to_string());
        }
        Ok(file_ids)
    }
}

pub(crate) fn read_free_bytes(path: &Path) -> io::Result<u64> {
    let path = CString::new(path.as_os_str().as_bytes())?;
    let mut stats = std::mem::MaybeUninit::<libc::statvfs>::uninit();
    // SAFETY: the path is NUL-terminated and statvfs fills the struct when it returns 0.
    let stats = unsafe {
        if libc::statvfs(path.as_ptr(), stats.as_mut_ptr()) != 0 {
            return Err(io::Error::last_os_error());
        }
        stats.assume_init()
    };
    Ok(stats.f_bavail as u64 * stats.f_frsize as u64)
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::{read_free_bytes, OfflineDirectory};

    #[test]
    fn finished_and_partial_files_are_listed_and_removed() {
        let dir = tempfile::tempdir().unwrap();
        let directory = OfflineDirectory::new(dir.path().join("offline"));
        directory.create().unwrap();
        for name in ["first", "second.part"] {
            fs::write(directory.path().join(name), "x").unwrap();
        }
        let file_ids = ["first".to_string(), "second".to_string()].into();
        assert_eq!(directory.list_file_ids().unwrap(), file_ids);

        directory.publish("second").unwrap();
        assert!(directory.file_path("second").exists());
        directory.remove("first");
        directory.remove("second");
        assert!(directory.list_file_ids().unwrap().is_empty());
        assert!(read_free_bytes(directory.path()).unwrap() > 0);
    }

    #[test]
    fn a_folder_inside_the_directory_is_not_a_file() {
        let dir = tempfile::tempdir().unwrap();
        let directory = OfflineDirectory::new(dir.path().to_path_buf());
        fs::create_dir(directory.path().join("covers")).unwrap();
        fs::write(directory.path().join("file"), "x").unwrap();

        assert_eq!(
            directory.list_file_ids().unwrap(),
            ["file".to_string()].into()
        );
    }
}
