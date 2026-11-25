use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::Duration;

use tempfile::TempDir;
use tokio::runtime::{Handle, Runtime};

use crate::runtime::build_runtime;

const PARENT_PREFIX: &str = "sone-gpui-tests-";
const SHUTDOWN_TIMEOUT: Duration = Duration::from_secs(5);

static PROCESS_FOLDER: OnceLock<PathBuf> = OnceLock::new();

thread_local! {
    static SCOPES: RefCell<Vec<Scope>> = const { RefCell::new(Vec::new()) };
}

struct Scope {
    runtime: Option<Runtime>,
    _folder: TempDir,
}

impl Drop for Scope {
    fn drop(&mut self) {
        if let Some(runtime) = self.runtime.take() {
            runtime.shutdown_timeout(SHUTDOWN_TIMEOUT);
        }
    }
}

extern "C" {
    fn atexit(callback: extern "C" fn()) -> i32;
}

extern "C" fn remove_process_folder() {
    if let Some(folder) = PROCESS_FOLDER.get() {
        let _ = std::fs::remove_dir_all(folder);
    }
}

pub fn open() -> (Handle, PathBuf) {
    let folder = tempfile::tempdir_in(process_folder()).expect("no temporary directory");
    let runtime = build_runtime().expect("tokio runtime failed to start");
    let handle = runtime.handle().clone();
    let path = folder.path().to_path_buf();
    SCOPES.with(|scopes| {
        scopes.borrow_mut().push(Scope {
            runtime: Some(runtime),
            _folder: folder,
        })
    });
    (handle, path)
}

fn process_folder() -> &'static Path {
    PROCESS_FOLDER.get_or_init(|| {
        let base = std::env::temp_dir();
        remove_folders_of_dead_processes(&base);
        let folder = base.join(format!("{PARENT_PREFIX}{}", std::process::id()));
        std::fs::create_dir_all(&folder).expect("no temporary directory");
        unsafe { atexit(remove_process_folder) };
        folder
    })
}

fn remove_folders_of_dead_processes(base: &Path) {
    if !Path::new("/proc/self").exists() {
        return;
    }
    let Ok(entries) = std::fs::read_dir(base) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let Some(id) = name.to_str().and_then(|n| n.strip_prefix(PARENT_PREFIX)) else {
            continue;
        };
        if id.parse::<u32>().is_ok() && !Path::new("/proc").join(id).exists() {
            let _ = std::fs::remove_dir_all(entry.path());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folders_of_dead_processes_go_and_the_rest_stays() {
        let base = tempfile::tempdir().unwrap();
        let dead = base.path().join(format!("{PARENT_PREFIX}{}", u32::MAX));
        let alive = base
            .path()
            .join(format!("{PARENT_PREFIX}{}", std::process::id()));
        let unrelated = base.path().join("something-else");
        let user_folder = base.path().join(format!("{PARENT_PREFIX}notes"));
        for folder in [&dead, &alive, &unrelated, &user_folder] {
            std::fs::create_dir(folder).unwrap();
            std::fs::write(folder.join("file"), b"x").unwrap();
        }

        remove_folders_of_dead_processes(base.path());

        assert!(!dead.exists());
        assert!(alive.exists() && unrelated.exists() && user_folder.exists());
    }

    #[test]
    fn a_process_leaves_nothing_in_the_temp_folder() {
        const CHILD: &str = "SONE_TEST_SCOPE_CHILD";
        if std::env::var_os(CHILD).is_some() {
            std::mem::forget(crate::backend::AppState::for_tests());
            return;
        }
        let temp = tempfile::tempdir().unwrap();
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--exact",
                "test_scope::tests::a_process_leaves_nothing_in_the_temp_folder",
            ])
            .env(CHILD, "1")
            .env("TMPDIR", temp.path())
            .status()
            .unwrap();
        assert!(status.success());
        assert_eq!(std::fs::read_dir(temp.path()).unwrap().count(), 0);
    }
}
