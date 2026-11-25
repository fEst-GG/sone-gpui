//! Watches `theme.json` for external edits, shared by the Tauri and native apps.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use notify::RecursiveMode;
use notify_debouncer_full::{new_debouncer, DebounceEventResult};

use crate::theme_file::{read_theme_file, validate, write_theme_file, ThemeFile};

const DEBOUNCE: Duration = Duration::from_millis(250);

/// Keeps the watcher alive; dropping it stops the watch.
pub struct WatchGuard(#[allow(dead_code)] Box<dyn std::any::Any + Send>);

/// The last theme file content this process wrote, read or reported, so the watcher ignores it.
#[derive(Default)]
pub struct ThemeSync {
    last_known: Mutex<Option<ThemeFile>>,
}

impl ThemeSync {
    pub fn new() -> Self {
        Self::default()
    }

    fn lock(&self) -> MutexGuard<'_, Option<ThemeFile>> {
        self.last_known.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub fn read(&self, path: &Path) -> Result<Option<ThemeFile>, String> {
        let mut last = self.lock();
        let file = read_theme_file(path)?;
        *last = file.clone();
        Ok(file)
    }

    pub fn write(&self, path: &Path, file: &ThemeFile) -> Result<(), String> {
        let normalized = validate(file)?;
        let mut last = self.lock();
        write_theme_file(path, &normalized)?;
        *last = Some(normalized);
        Ok(())
    }
}

/// Records `current` as the on-disk state and returns whether it is news.
///
/// Absence is always news: the app re-creates the file, and that write records the new content.
fn note_disk_state(last: &mut Option<ThemeFile>, current: &Option<ThemeFile>) -> bool {
    if current.is_some() && last == current {
        return false;
    }
    *last = current.clone();
    true
}

/// An atomic write arrives as events on a temporary file followed by a rename onto the theme file,
/// so the watch is on the directory and only the final name counts.
fn event_touches(paths: &[PathBuf], target: &Path) -> bool {
    paths.iter().any(|p| p == target)
}

/// notify 8 also reports opens, so without this the watcher's own read re-triggers it forever.
fn is_content_change(kind: &notify::EventKind) -> bool {
    use notify::EventKind;
    matches!(
        kind,
        EventKind::Create(_) | EventKind::Modify(_) | EventKind::Remove(_)
    )
}

/// Calls `on_change` from the watcher thread with the new content of `path`, or `None` once it
/// is deleted for good. An invalid file is logged and ignored.
pub fn watch_theme_file(
    sync: Arc<ThemeSync>,
    path: PathBuf,
    on_change: impl Fn(Option<ThemeFile>) + Send + 'static,
) -> Result<WatchGuard, String> {
    let dir = path
        .parent()
        .ok_or_else(|| format!("{path:?} has no parent directory"))?
        .to_path_buf();
    let target = path.clone();
    let handler = move |res: DebounceEventResult| {
        let events = match res {
            Ok(events) => events,
            Err(errors) => {
                for e in errors {
                    log::warn!("theme: watch error: {e}");
                }
                return;
            }
        };
        if !events
            .iter()
            .any(|e| is_content_change(&e.kind) && event_touches(&e.paths, &target))
        {
            return;
        }
        let mut last = sync.lock();
        match read_theme_file(&target) {
            Ok(file) => {
                if note_disk_state(&mut last, &file) {
                    drop(last);
                    on_change(file);
                }
            }
            Err(e) => log::warn!("theme: ignoring external change: {e}"),
        }
    };
    let mut debouncer = new_debouncer(DEBOUNCE, Some(DEBOUNCE), handler)
        .map_err(|e| format!("could not start watcher: {e}"))?;
    debouncer
        .watch(&dir, RecursiveMode::NonRecursive)
        .map_err(|e| format!("could not watch {dir:?}: {e}"))?;
    Ok(WatchGuard(Box::new(debouncer)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme_file::ThemeCustom;

    fn custom(accent: &str, background: &str) -> ThemeFile {
        ThemeFile {
            version: Some(1),
            preset: "custom".to_string(),
            custom: ThemeCustom {
                accent: accent.to_string(),
                background: background.to_string(),
            },
        }
    }

    #[test]
    fn event_touches_only_the_theme_file() {
        let target = Path::new("/cfg/sone/theme.json");
        // The MOVED_TO of an atomic write is the event that matters.
        assert!(event_touches(&[target.to_path_buf()], target));
        // The tmp file it was renamed from must not trigger a read.
        assert!(!event_touches(
            &[PathBuf::from("/cfg/sone/theme.json.tmp-1234")],
            target
        ));
        // Neighbours in the same watched directory are ignored.
        assert!(!event_touches(
            &[PathBuf::from("/cfg/sone/settings.json")],
            target
        ));
        assert!(!event_touches(&[], target));
        // A batch containing the target anywhere still counts.
        assert!(event_touches(
            &[
                PathBuf::from("/cfg/sone/settings.json"),
                target.to_path_buf()
            ],
            target
        ));
    }

    /// A directory watch sees the rename of an atomic write; a watch on the file would go deaf.
    #[test]
    fn directory_watch_sees_an_atomic_write() {
        use notify::RecursiveMode;
        use notify_debouncer_full::{new_debouncer, DebounceEventResult};
        use std::sync::mpsc;
        use std::time::Duration;

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("theme.json");

        let (tx, rx) = mpsc::channel();
        let mut debouncer = new_debouncer(
            Duration::from_millis(80),
            None,
            move |res: DebounceEventResult| {
                if let Ok(events) = res {
                    for e in events {
                        let _ = tx.send((e.kind, e.paths.clone()));
                    }
                }
            },
        )
        .unwrap();
        debouncer
            .watch(dir.path(), RecursiveMode::NonRecursive)
            .unwrap();

        write_theme_file(&path, &custom("#3B82F6", "#0E1118")).unwrap();

        // Collect whatever arrives within a generous window, then assert the
        // real file was named at least once.
        let deadline = std::time::Instant::now() + Duration::from_secs(5);
        let mut saw_target = false;
        while std::time::Instant::now() < deadline {
            match rx.recv_timeout(Duration::from_millis(250)) {
                Ok((kind, paths)) => {
                    if is_content_change(&kind) && event_touches(&paths, &path) {
                        saw_target = true;
                        break;
                    }
                }
                Err(mpsc::RecvTimeoutError::Timeout) => continue,
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }
        }
        assert!(
            saw_target,
            "directory watch never reported an event naming theme.json"
        );
    }

    /// A read must not count as a change, or the watcher would re-fire on its own read.
    #[test]
    fn reading_the_file_is_not_a_content_change() {
        use notify::RecursiveMode;
        use notify_debouncer_full::{new_debouncer, DebounceEventResult};
        use std::sync::mpsc;
        use std::time::Duration;

        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("theme.json");
        write_theme_file(&path, &custom("#3B82F6", "#0E1118")).unwrap();

        let (tx, rx) = mpsc::channel();
        let mut debouncer = new_debouncer(
            Duration::from_millis(80),
            None,
            move |res: DebounceEventResult| {
                if let Ok(events) = res {
                    for e in events {
                        let _ = tx.send((e.kind, e.paths.clone()));
                    }
                }
            },
        )
        .unwrap();
        debouncer
            .watch(dir.path(), RecursiveMode::NonRecursive)
            .unwrap();

        read_theme_file(&path).unwrap();

        let mut saw_open = false;
        let deadline = std::time::Instant::now() + Duration::from_millis(600);
        while let Some(left) = deadline.checked_duration_since(std::time::Instant::now()) {
            match rx.recv_timeout(left) {
                Ok((kind, paths)) if event_touches(&paths, &path) => {
                    saw_open |= matches!(kind, notify::EventKind::Access(_));
                    assert!(
                        !is_content_change(&kind),
                        "a read was reported as a content change: {kind:?}"
                    );
                }
                Ok(_) => {}
                Err(_) => break,
            }
        }
        // Not asserted: the open event is backend-specific. Logged so a
        // future notify upgrade that drops it is visible.
        eprintln!("read produced an access event: {saw_open}");
    }

    #[test]
    fn content_change_kinds() {
        use notify::event::{
            AccessKind, AccessMode, CreateKind, DataChange, ModifyKind, RemoveKind, RenameMode,
        };
        use notify::EventKind;

        assert!(!is_content_change(&EventKind::Access(AccessKind::Open(
            AccessMode::Any
        ))));
        assert!(!is_content_change(&EventKind::Access(AccessKind::Close(
            AccessMode::Write
        ))));
        assert!(is_content_change(&EventKind::Create(CreateKind::File)));
        assert!(is_content_change(&EventKind::Modify(ModifyKind::Data(
            DataChange::Any
        ))));
        assert!(is_content_change(&EventKind::Modify(ModifyKind::Name(
            RenameMode::Both
        ))));
        assert!(is_content_change(&EventKind::Remove(RemoveKind::File)));
    }

    #[test]
    fn note_disk_state_reports_only_news() {
        let ocean = Some(custom("#3B82F6", "#0E1118"));
        let forest = Some(custom("#22C55E", "#0E1410"));
        let mut last = None;

        assert!(note_disk_state(&mut last, &ocean));
        // SONE's own write, or a stale read of it, is not news.
        assert!(!note_disk_state(&mut last, &ocean));
        assert!(note_disk_state(&mut last, &forest));
        // A revert to earlier content is a real edit.
        assert!(note_disk_state(&mut last, &ocean));
        // Deletion is always reported, and resets the record.
        assert!(note_disk_state(&mut last, &None));
        assert!(note_disk_state(&mut last, &None));
        assert_eq!(last, None);
        assert!(note_disk_state(&mut last, &ocean));
    }

    fn watch(
        dir: &Path,
    ) -> (
        Arc<ThemeSync>,
        std::sync::mpsc::Receiver<Option<ThemeFile>>,
        WatchGuard,
    ) {
        let sync = Arc::new(ThemeSync::new());
        let (tx, rx) = std::sync::mpsc::channel();
        let guard = watch_theme_file(sync.clone(), dir.join("theme.json"), move |file| {
            let _ = tx.send(file);
        })
        .unwrap();
        (sync, rx, guard)
    }

    #[test]
    fn an_external_edit_is_reported_and_our_own_write_is_not() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("theme.json");
        let (sync, rx, _guard) = watch(dir.path());

        sync.write(&path, &custom("#3B82F6", "#0E1118")).unwrap();
        write_theme_file(&path, &custom("#22C55E", "#0E1410")).unwrap();

        let reported = rx.recv_timeout(Duration::from_secs(5)).unwrap().unwrap();
        assert_eq!(reported.custom.accent, "#22C55E");
        assert!(rx.recv_timeout(Duration::from_millis(600)).is_err());
    }

    #[test]
    fn an_invalid_edit_is_ignored_and_a_deletion_is_reported() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("theme.json");
        let (sync, rx, _guard) = watch(dir.path());
        sync.write(&path, &custom("#3B82F6", "#0E1118")).unwrap();

        std::fs::write(&path, "not json").unwrap();
        assert!(rx.recv_timeout(Duration::from_millis(800)).is_err());

        std::fs::remove_file(&path).unwrap();
        assert_eq!(rx.recv_timeout(Duration::from_secs(5)).unwrap(), None);
    }
}
