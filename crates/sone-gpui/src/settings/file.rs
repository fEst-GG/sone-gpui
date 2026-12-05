use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde_json::{Map, Value};
use sone_core::crypto::Crypto;
use tidal_client::settings::Settings;
use tokio::sync::mpsc::{unbounded_channel, UnboundedReceiver, UnboundedSender};

#[derive(Debug, Clone)]
pub struct SettingsChange {
    pub keys: Vec<String>,
    pub settings: Settings,
}

#[derive(Clone)]
pub struct SettingsFile {
    path: Arc<PathBuf>,
    crypto: Arc<Crypto>,
    process_mutex: Arc<Mutex<()>>,
    changes: UnboundedSender<SettingsChange>,
}

impl SettingsFile {
    pub fn new(path: PathBuf, crypto: Arc<Crypto>) -> (Self, UnboundedReceiver<SettingsChange>) {
        let (changes, receiver) = unbounded_channel();
        let file = Self {
            path: Arc::new(path),
            crypto,
            process_mutex: Arc::default(),
            changes,
        };
        (file, receiver)
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn load(&self) -> Result<Settings, String> {
        let raw = self.read_raw()?;
        parse(&raw)
    }

    pub fn update(&self, edit: impl FnOnce(&mut Settings)) -> Result<SettingsChange, String> {
        let _process_guard = self.process_mutex.lock().unwrap_or_else(|e| e.into_inner());
        let lock = self.acquire_lock()?;
        let mut raw = self.read_raw()?;
        let mut settings = parse(&raw)?;
        let before = to_object(&settings)?;
        edit(&mut settings);
        let after = to_object(&settings)?;
        let keys: Vec<String> = after
            .iter()
            .filter(|(key, value)| before.get(*key) != Some(value))
            .map(|(key, _)| key.clone())
            .collect();
        for key in &keys {
            raw.insert(key.clone(), after[key].clone());
        }
        if !keys.is_empty() {
            self.write_raw(&raw)?;
        }
        let change = SettingsChange { keys, settings };
        if !change.keys.is_empty() {
            let _ = self.changes.send(change.clone());
        }
        drop(lock);
        Ok(change)
    }

    pub fn set_aside(&self) -> Result<Option<PathBuf>, String> {
        let _process_guard = self.process_mutex.lock().unwrap_or_else(|e| e.into_inner());
        let _lock = self.acquire_lock()?;
        let backup = self.sibling_path(&format!("broken-{}", sone_core::now_secs()));
        match fs::rename(&*self.path, &backup) {
            Ok(()) => Ok(Some(backup)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(format!(
                "{} could not be set aside: {e}",
                self.path.display()
            )),
        }
    }

    fn acquire_lock(&self) -> Result<File, String> {
        let lock_path = self.sibling_path("lock");
        let lock = OpenOptions::new()
            .create(true)
            .truncate(false)
            .write(true)
            .mode(0o600)
            .open(&lock_path)
            .map_err(|e| format!("{} could not be opened: {e}", lock_path.display()))?;
        lock.set_permissions(fs::Permissions::from_mode(0o600))
            .map_err(|e| format!("{} could not be secured: {e}", lock_path.display()))?;
        lock.lock()
            .map_err(|e| format!("{} could not be locked: {e}", lock_path.display()))?;
        Ok(lock)
    }

    fn read_raw(&self) -> Result<Map<String, Value>, String> {
        let data = match fs::read(&*self.path) {
            Ok(data) => data,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Map::new()),
            Err(e) => return Err(self.describe_unreadable(&e.to_string())),
        };
        let plain = self
            .crypto
            .decrypt(&data)
            .map_err(|e| self.describe_unreadable(&e.to_string()))?;
        match serde_json::from_slice(&plain) {
            Ok(Value::Object(raw)) => Ok(raw),
            Ok(_) => Err(self.describe_unreadable("it is not a JSON object")),
            Err(e) => Err(self.describe_unreadable(&e.to_string())),
        }
    }

    fn write_raw(&self, raw: &Map<String, Value>) -> Result<(), String> {
        let json = serde_json::to_string_pretty(raw).map_err(|e| e.to_string())?;
        let sealed = self
            .crypto
            .encrypt(json.as_bytes())
            .map_err(|e| e.to_string())?;
        let temporary = self.sibling_path("tmp");
        let write = || -> std::io::Result<()> {
            let mut file = OpenOptions::new()
                .create(true)
                .truncate(true)
                .write(true)
                .mode(0o600)
                .open(&temporary)?;
            file.set_permissions(fs::Permissions::from_mode(0o600))?;
            file.write_all(&sealed)?;
            file.sync_all()?;
            fs::rename(&temporary, &*self.path)?;
            if let Some(directory) = self.path.parent().filter(|p| !p.as_os_str().is_empty()) {
                let _ = File::open(directory).and_then(|directory| directory.sync_all());
            }
            Ok(())
        };
        write().map_err(|e| {
            let _ = fs::remove_file(&temporary);
            format!("{} could not be written: {e}", self.path.display())
        })
    }

    fn sibling_path(&self, extension: &str) -> PathBuf {
        let mut name = self.path.as_os_str().to_owned();
        name.push(".");
        name.push(extension);
        PathBuf::from(name)
    }

    fn describe_unreadable(&self, reason: &str) -> String {
        let path: &Path = &self.path;
        format!(
            "{} could not be read, so it was not written over: {reason}",
            path.display()
        )
    }
}

fn parse(raw: &Map<String, Value>) -> Result<Settings, String> {
    serde_json::from_value(Value::Object(raw.clone())).map_err(|e| e.to_string())
}

fn to_object(settings: &Settings) -> Result<Map<String, Value>, String> {
    match serde_json::to_value(settings) {
        Ok(Value::Object(object)) => Ok(object),
        Ok(_) => Err("the settings are not an object".into()),
        Err(e) => Err(e.to_string()),
    }
}
