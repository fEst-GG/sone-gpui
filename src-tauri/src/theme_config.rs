//! External theme configuration — `<config_sone_dir>/theme.json`.
//!
//! File shape:
//! ```json
//! {
//!     "version": 1,
//!     "preset": "custom",
//!     "custom": { "accent": "#3B82F6", "background": "#0E1118" }
//! }
//! ```

use sone_core::theme_file::{read_theme_file, validate, write_theme_file, ThemeFile};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

use std::fs;

fn config_sone_dir() -> Result<PathBuf, String> {
    let dir = dirs::config_dir()
        .ok_or_else(|| "config directory is unresolvable".to_string())?
        .join("sone");
    fs::create_dir_all(&dir).map_err(|e| format!("failed to create {dir:?}: {e}"))?;
    Ok(dir)
}

// ---------------------------------------------------------------------------
// Tauri commands
// ---------------------------------------------------------------------------

/// Last `theme.json` content SONE wrote, read or reported to the frontend.
///
/// The watcher sees SONE's own writes, and a read taken just before a write
/// lands can be reported after it, carrying the old file. Holding this lock
/// across both the write and the watcher's read-and-compare means the watcher
/// only reports content that differs from what SONE last wrote, read or
/// reported.
static LAST_KNOWN: Mutex<Option<ThemeFile>> = Mutex::new(None);

fn last_known() -> MutexGuard<'static, Option<ThemeFile>> {
    LAST_KNOWN.lock().unwrap_or_else(|e| e.into_inner())
}

/// Record `current` as the on-disk state and return whether it is news.
///
/// Absence is always news: the frontend re-creates the file, and that write
/// records the new content.
fn note_disk_state(last: &mut Option<ThemeFile>, current: &Option<ThemeFile>) -> bool {
    if current.is_some() && last == current {
        return false;
    }
    *last = current.clone();
    true
}

#[tauri::command]
pub fn theme_file_get() -> Result<Option<ThemeFile>, String> {
    let dir = config_sone_dir()?;
    let mut last = last_known();
    let file = read_theme_file(&dir.join("theme.json"))?;
    *last = file.clone();
    Ok(file)
}

#[tauri::command]
pub fn theme_file_set(file: ThemeFile) -> Result<(), String> {
    let dir = config_sone_dir()?;
    let normalized = validate(&file)?;
    let mut last = last_known();
    write_theme_file(&dir.join("theme.json"), &normalized)?;
    *last = Some(normalized);
    Ok(())
}

// ---------------------------------------------------------------------------
// External change watcher
// ---------------------------------------------------------------------------

/// Emitted to the frontend when `theme.json` changes on disk.
pub const THEME_FILE_CHANGED_EVENT: &str = "theme-file-changed";

/// Holds the debouncer for the process lifetime. Dropping it stops the watch,
/// so this lives in Tauri state rather than in a local. The `Mutex` is only
/// here to satisfy Tauri's `Sync` bound on managed state -- nothing locks it.
pub struct ThemeWatcher(#[allow(dead_code)] std::sync::Mutex<Box<dyn std::any::Any + Send>>);

/// True if `paths` mentions the file we care about.
///
/// An atomic write arrives as CREATE/MODIFY/CLOSE_WRITE on `theme.json.tmp-*`
/// followed by MOVED_TO on `theme.json`. Only the last one names the real file,
/// which is why the watch is on the directory and the filter is on the name.
fn event_touches(paths: &[PathBuf], target: &Path) -> bool {
    paths.iter().any(|p| p == target)
}

/// True for events that can change the file's content.
///
/// notify 8 also reports opens, so without this the watcher's own read of
/// `theme.json` re-triggers it every debounce period, forever.
fn is_content_change(kind: &notify::EventKind) -> bool {
    use notify::EventKind;
    matches!(
        kind,
        EventKind::Create(_) | EventKind::Modify(_) | EventKind::Remove(_)
    )
}

/// Watch `theme.json` and emit [`THEME_FILE_CHANGED_EVENT`] when it changes.
///
/// Non-fatal: on any failure the app keeps working, it just stops noticing
/// external edits until the next launch.
pub fn spawn_theme_watcher(app: tauri::AppHandle) {
    use notify::RecursiveMode;
    use notify_debouncer_full::{new_debouncer, DebounceEventResult};
    use std::time::Duration;

    let dir = match config_sone_dir() {
        Ok(d) => d,
        Err(e) => {
            log::warn!("theme: not watching theme.json: {e}");
            return;
        }
    };
    let path = dir.join("theme.json");

    let handler = {
        let path = path.clone();
        let app = app.clone();
        move |res: DebounceEventResult| {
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
                .any(|e| is_content_change(&e.kind) && event_touches(&e.paths, &path))
            {
                return;
            }
            let mut last = last_known();
            match read_theme_file(&path) {
                // `None` means the file is gone, and the frontend re-creates it
                // from the live theme. Debouncing means a delete-then-rewrite
                // still reads as `Some` -- only a lasting deletion gets here.
                Ok(file) => {
                    if note_disk_state(&mut last, &file) {
                        drop(last);
                        let _ = tauri::Emitter::emit(&app, THEME_FILE_CHANGED_EVENT, file);
                    }
                }
                Err(e) => log::warn!("theme: ignoring external change: {e}"),
            }
        }
    };

    // Debounce coalesces the tmp-file churn of a single atomic write, and any
    // editor that saves more than once in quick succession.
    let mut debouncer = match new_debouncer(Duration::from_millis(250), None, handler) {
        Ok(d) => d,
        Err(e) => {
            log::warn!("theme: could not start watcher: {e}");
            return;
        }
    };
    // NonRecursive: the config dir has subdirectories (logs, cache) we do not
    // want events from.
    if let Err(e) = debouncer.watch(&dir, RecursiveMode::NonRecursive) {
        log::warn!("theme: could not watch {dir:?}: {e}");
        return;
    }
    log::info!("theme: watching {path:?} for external changes");
    tauri::Manager::manage(
        &app,
        ThemeWatcher(std::sync::Mutex::new(Box::new(debouncer))),
    );
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use sone_core::theme_file::ThemeCustom;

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

    /// The watcher's core assumption: `write_theme_file` replaces the file by
    /// rename, so a watch bound to the file path would go deaf after the first
    /// write. Watching the directory sees the rename as an event naming
    /// `theme.json`, which is what `event_touches` filters on.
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

    /// The watcher reads `theme.json` after every event, and notify 8 reports
    /// that open. If a read counted as a change, the watcher would re-fire
    /// every debounce period and push stale content over in-app changes.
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
}
