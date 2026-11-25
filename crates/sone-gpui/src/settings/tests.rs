use std::os::unix::fs::PermissionsExt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use serde_json::{json, Value};
use sone_core::crypto::Crypto;
use tidal_client::settings::Settings;
use tidal_client::tidal_api::AuthTokens;

use super::SettingsFile;

struct Fixture {
    _directory: tempfile::TempDir,
    path: std::path::PathBuf,
    crypto: Arc<Crypto>,
}

impl Fixture {
    fn new() -> Self {
        let directory = tempfile::tempdir().unwrap();
        Self {
            path: directory.path().join("settings.json"),
            _directory: directory,
            crypto: Arc::new(Crypto::for_tests()),
        }
    }

    fn open(&self) -> SettingsFile {
        SettingsFile::new(self.path.clone(), self.crypto.clone()).0
    }

    fn write_raw(&self, value: Value) {
        let sealed = self.crypto.encrypt(value.to_string().as_bytes()).unwrap();
        std::fs::write(&self.path, sealed).unwrap();
    }

    fn read_raw(&self) -> Value {
        let plain = self
            .crypto
            .decrypt(&std::fs::read(&self.path).unwrap())
            .unwrap();
        serde_json::from_slice(&plain).unwrap()
    }
}

fn make_tokens(access_token: &str) -> AuthTokens {
    AuthTokens {
        access_token: access_token.into(),
        refresh_token: "refresh".into(),
        expires_in: 3600,
        token_type: "Bearer".into(),
        user_id: Some(1),
        issued_at_secs: None,
    }
}

#[test]
fn a_missing_file_starts_from_the_defaults() {
    let fixture = Fixture::new();
    let file = fixture.open();

    let change = file.update(|settings| settings.volume = 0.5).unwrap();

    assert_eq!(change.keys, ["volume"]);
    assert_eq!(file.load().unwrap().volume, 0.5);
    assert_eq!(
        file.load().unwrap().max_quality,
        Settings::default().max_quality
    );
}

#[test]
fn fields_this_build_does_not_know_survive_a_save() {
    let fixture = Fixture::new();
    fixture.write_raw(json!({ "volume": 0.3, "future_setting": { "nested": [1, 2] } }));

    fixture
        .open()
        .update(|settings| settings.gapless = false)
        .unwrap();

    let raw = fixture.read_raw();
    assert_eq!(raw["future_setting"], json!({ "nested": [1, 2] }));
    assert_eq!(raw["gapless"], false);
    assert_eq!(raw["volume"], 0.3);
}

#[test]
fn a_save_never_overwrites_tokens_another_writer_refreshed_meanwhile() {
    let fixture = Fixture::new();
    let setter = fixture.open();
    let token_writer = fixture.open();
    setter
        .update(|settings| settings.auth_tokens = Some(make_tokens("old")))
        .unwrap();
    let stale_view = setter.load().unwrap();

    token_writer
        .update(|settings| settings.auth_tokens = Some(make_tokens("refreshed")))
        .unwrap();
    setter.update(|settings| settings.volume = 0.2).unwrap();

    assert_eq!(stale_view.auth_tokens.unwrap().access_token, "old");
    let stored = fixture.open().load().unwrap();
    assert_eq!(stored.auth_tokens.unwrap().access_token, "refreshed");
    assert_eq!(stored.volume, 0.2);
}

#[test]
fn saving_what_is_already_stored_writes_nothing_and_announces_nothing() {
    let fixture = Fixture::new();
    let (file, mut changes) = SettingsFile::new(fixture.path.clone(), fixture.crypto.clone());
    file.update(|settings| settings.volume = 0.4).unwrap();
    changes.try_recv().unwrap();
    let before = std::fs::read(&fixture.path).unwrap();

    let change = file.update(|settings| settings.volume = 0.4).unwrap();

    assert!(change.keys.is_empty());
    assert_eq!(std::fs::read(&fixture.path).unwrap(), before);
    assert!(changes.try_recv().is_err());
}

#[test]
fn a_change_is_announced_with_its_keys_and_the_merged_settings() {
    let fixture = Fixture::new();
    fixture.write_raw(json!({ "discord_status_text": "listening" }));
    let (file, mut changes) = SettingsFile::new(fixture.path.clone(), fixture.crypto.clone());

    file.update(|settings| {
        settings.volume = 0.7;
        settings.exclusive_mode = true;
    })
    .unwrap();

    let change = changes.try_recv().unwrap();
    let mut keys = change.keys.clone();
    keys.sort();
    assert_eq!(keys, ["exclusive_mode", "volume"]);
    assert_eq!(change.settings.discord_status_text, "listening");
    assert!(change.settings.exclusive_mode);
}

#[test]
fn a_file_that_cannot_be_read_is_not_written_over() {
    let fixture = Fixture::new();
    std::fs::write(&fixture.path, b"SONE\x01 not a real file").unwrap();

    let result = fixture.open().update(|settings| settings.volume = 0.1);

    assert!(result.unwrap_err().contains("was not written over"));
    assert_eq!(
        std::fs::read(&fixture.path).unwrap(),
        b"SONE\x01 not a real file"
    );
}

#[test]
fn two_writers_on_one_file_lose_no_update() {
    let fixture = Fixture::new();
    let rounds = 150u64;
    let spawn_counter = |bump: fn(&mut Settings)| {
        let file = fixture.open();
        std::thread::spawn(move || {
            for _ in 0..rounds {
                file.update(bump).unwrap();
            }
        })
    };

    let first = spawn_counter(|settings| {
        settings.last_track_id = Some(settings.last_track_id.unwrap_or(0) + 1)
    });
    let second = spawn_counter(|settings| settings.mcp_port += 1);
    first.join().unwrap();
    second.join().unwrap();

    let stored = fixture.open().load().unwrap();
    assert_eq!(stored.last_track_id, Some(rounds));
    assert_eq!(u64::from(stored.mcp_port), 5577 + rounds);
}

#[test]
fn a_reader_never_sees_a_half_written_file() {
    let fixture = Fixture::new();
    let writer = fixture.open();
    writer.update(|settings| settings.volume = 0.1).unwrap();
    let is_done = Arc::new(AtomicBool::new(false));
    let reader = {
        let (reader, is_done) = (fixture.open(), is_done.clone());
        std::thread::spawn(move || {
            let mut reads = 0u32;
            while !is_done.load(Ordering::SeqCst) {
                reader.load().expect("the file was read half written");
                reads += 1;
            }
            reads
        })
    };

    for step in 0..300u32 {
        writer
            .update(|settings| settings.volume = step as f32 / 1000.)
            .unwrap();
    }
    is_done.store(true, Ordering::SeqCst);

    assert!(reader.join().unwrap() > 0);
}

fn mode_of(path: &std::path::Path) -> u32 {
    std::fs::metadata(path).unwrap().permissions().mode() & 0o777
}

#[test]
fn files_the_engine_creates_are_readable_by_the_owner_only() {
    let fixture = Fixture::new();
    let lock = fixture.path.with_extension("json.lock");
    std::fs::write(&lock, b"").unwrap();
    std::fs::set_permissions(&lock, std::fs::Permissions::from_mode(0o644)).unwrap();
    let file = fixture.open();

    file.update(|settings| settings.volume = 0.5).unwrap();

    assert_eq!(mode_of(&fixture.path), 0o600);
    assert_eq!(mode_of(&lock), 0o600);
}

#[test]
fn a_looser_file_is_tightened_by_the_next_save() {
    let fixture = Fixture::new();
    fixture.write_raw(json!({"volume": 0.1}));
    std::fs::set_permissions(&fixture.path, std::fs::Permissions::from_mode(0o644)).unwrap();

    fixture
        .open()
        .update(|settings| settings.volume = 0.5)
        .unwrap();

    assert_eq!(mode_of(&fixture.path), 0o600);
}

#[test]
fn a_stale_temporary_file_with_a_loose_mode_does_not_leak_into_the_save() {
    let fixture = Fixture::new();
    let stale = fixture.path.with_extension("json.tmp");
    std::fs::write(&stale, b"old").unwrap();
    std::fs::set_permissions(&stale, std::fs::Permissions::from_mode(0o666)).unwrap();

    fixture
        .open()
        .update(|settings| settings.volume = 0.5)
        .unwrap();

    assert_eq!(mode_of(&fixture.path), 0o600);
}
