use std::path::Path;
use std::sync::Arc;

use sone_core::crypto::Crypto;
use tidal_client::settings::generate_client_unique_key;

use crate::settings::SettingsFile;

pub fn load_client_unique_key(path: &Path, crypto: Arc<Crypto>) -> String {
    let (file, _) = SettingsFile::new(path.to_path_buf(), crypto);
    let result = file.update(|stored_settings| {
        if stored_settings.client_unique_key.is_empty() {
            stored_settings.client_unique_key = generate_client_unique_key();
        }
    });
    match result {
        Ok(change) => change.settings.client_unique_key,
        Err(message) => {
            log::warn!("[auth] the client key was not saved: {message}");
            generate_client_unique_key()
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::sync::Arc;

    use sone_core::crypto::Crypto;

    use super::load_client_unique_key;
    use crate::settings::SettingsFile;

    #[test]
    fn the_client_key_is_made_once_and_kept_in_the_settings_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        let crypto = Arc::new(Crypto::for_tests());
        let file = SettingsFile::new(path.clone(), crypto.clone()).0;
        file.update(|stored| stored.volume = 0.25).unwrap();

        let first = load_client_unique_key(&path, crypto.clone());
        let second = load_client_unique_key(&path, crypto);

        assert!(first.starts_with("SONE_"), "{first}");
        assert_eq!(first, second);
        let stored_settings = file.load().unwrap();
        assert_eq!(stored_settings.client_unique_key, first);
        assert_eq!(stored_settings.volume, 0.25);
    }

    #[test]
    fn an_unreadable_settings_file_keeps_its_bytes_and_the_app_still_gets_a_key() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        let foreign_bytes = Crypto::for_tests().encrypt(b"{}").unwrap();
        fs::write(&path, &foreign_bytes).unwrap();

        let key = load_client_unique_key(&path, Arc::new(Crypto::for_tests()));

        assert!(key.starts_with("SONE_"), "{key}");
        assert_eq!(fs::read(&path).unwrap(), foreign_bytes);
    }
}
