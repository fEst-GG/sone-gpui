use aes_gcm::aead::{Aead, Generate, Nonce, Payload};
use aes_gcm::{Aes256Gcm, KeyInit};
use std::fs;
use std::path::Path;
use zeroize::Zeroize;

use crate::SoneError;

const MAGIC: &[u8; 4] = b"SONE";
const VERSION: u8 = 1;
/// 4 (magic) + 1 (version) + 12 (nonce) = 17 bytes header before ciphertext.
const HEADER_LEN: usize = 4 + 1 + 12;
const NONCE_LEN: usize = 12;
const TAG_LEN: usize = 16;
pub const SEAL_OVERHEAD: usize = NONCE_LEN + TAG_LEN;

pub struct Crypto {
    cipher: Aes256Gcm,
}

impl Crypto {
    /// Load or generate the master key and construct the cipher.
    ///
    /// Key sources (in order):
    /// 1. OS keyring (service "sone", entry "master-key")
    /// 2. File fallback at `config_dir/sone.key` (created with 0600 perms)
    pub fn new(config_dir: &Path) -> Result<Self, SoneError> {
        let mut raw_key = load_or_generate_key(config_dir)?;
        let cipher =
            Aes256Gcm::new_from_slice(&raw_key).map_err(|e| SoneError::Crypto(e.to_string()))?;
        raw_key.zeroize();
        Ok(Self { cipher })
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn for_tests() -> Self {
        Self {
            cipher: Aes256Gcm::new(&aes_gcm::Key::<Aes256Gcm>::generate()),
        }
    }

    /// Encrypt plaintext. Returns `[magic][version][nonce][ciphertext+tag]`.
    pub fn encrypt(&self, plaintext: &[u8]) -> Result<Vec<u8>, SoneError> {
        let nonce = Nonce::<Aes256Gcm>::generate();
        let ciphertext = self
            .cipher
            .encrypt(&nonce, plaintext)
            .map_err(|e| SoneError::Crypto(e.to_string()))?;

        let mut out = Vec::with_capacity(HEADER_LEN + ciphertext.len());
        out.extend_from_slice(MAGIC);
        out.push(VERSION);
        out.extend_from_slice(&nonce);
        out.extend_from_slice(&ciphertext);
        Ok(out)
    }

    /// Decrypt data. If the magic header is absent, the data is assumed to be
    /// unencrypted plaintext (transparent migration) and returned as-is.
    pub fn decrypt(&self, data: &[u8]) -> Result<Vec<u8>, SoneError> {
        if !is_encrypted(data) {
            return Ok(data.to_vec());
        }

        if data.len() < HEADER_LEN {
            return Err(SoneError::Crypto("encrypted data too short".into()));
        }

        let _version = data[4];
        let nonce = Nonce::<Aes256Gcm>::try_from(&data[5..17])
            .map_err(|_| SoneError::Crypto("encrypted data too short".into()))?;
        let ciphertext = &data[HEADER_LEN..];

        self.cipher
            .decrypt(&nonce, ciphertext)
            .map_err(|e| SoneError::Crypto(e.to_string()))
    }
}

impl Crypto {
    pub fn seal(&self, plaintext: &[u8], associated_data: &[u8]) -> Result<Vec<u8>, SoneError> {
        let nonce = Nonce::<Aes256Gcm>::generate();
        let payload = Payload {
            msg: plaintext,
            aad: associated_data,
        };
        let ciphertext = self
            .cipher
            .encrypt(&nonce, payload)
            .map_err(|e| SoneError::Crypto(e.to_string()))?;
        let mut sealed = Vec::with_capacity(NONCE_LEN + ciphertext.len());
        sealed.extend_from_slice(&nonce);
        sealed.extend_from_slice(&ciphertext);
        Ok(sealed)
    }

    pub fn open(&self, sealed: &[u8], associated_data: &[u8]) -> Result<Vec<u8>, SoneError> {
        if sealed.len() < SEAL_OVERHEAD {
            return Err(SoneError::Crypto("sealed data too short".into()));
        }
        let (nonce, ciphertext) = sealed.split_at(NONCE_LEN);
        let nonce = Nonce::<Aes256Gcm>::try_from(nonce)
            .map_err(|_| SoneError::Crypto("sealed data too short".into()))?;
        let payload = Payload {
            msg: ciphertext,
            aad: associated_data,
        };
        self.cipher
            .decrypt(&nonce, payload)
            .map_err(|e| SoneError::Crypto(e.to_string()))
    }
}

pub fn generate_bytes<const LEN: usize>() -> [u8; LEN] {
    <[u8; LEN]>::generate()
}

/// Check whether the data starts with the SONE magic header.
pub fn is_encrypted(data: &[u8]) -> bool {
    data.len() >= 4 && &data[..4] == MAGIC
}

// ---------------------------------------------------------------------------
// Key management
// ---------------------------------------------------------------------------

fn load_or_generate_key(config_dir: &Path) -> Result<[u8; 32], SoneError> {
    // 1. Try OS keyring
    match load_key_from_keyring() {
        Ok(key) => return Ok(key),
        Err(e) => log::debug!("Keyring load failed (will try file): {e}"),
    }

    // 2. Try file fallback
    let key_path = config_dir.join("sone.key");
    if let Ok(key) = load_key_from_file(&key_path) {
        // Also try to store in keyring for next time
        if let Err(e) = store_key_in_keyring(&key) {
            log::debug!("Could not store key in keyring: {e}");
        }
        return Ok(key);
    }

    // 3. Generate new key
    log::info!("Generating new encryption master key");
    let key = generate_bytes::<32>();

    // Always write file backup — keyring may be unreachable on next launch
    // (e.g. AppImage with different D-Bus session)
    store_key_in_file(&key_path, &key)?;

    match store_key_in_keyring(&key) {
        Ok(()) => log::info!("Master key stored in OS keyring + file backup"),
        Err(e) => log::info!("Keyring unavailable ({e}), using file-based key"),
    }

    Ok(key)
}

fn load_key_from_keyring() -> Result<[u8; 32], String> {
    let entry = keyring::Entry::new("sone", "master-key").map_err(|e| e.to_string())?;
    let secret = match entry.get_secret() {
        // The lookup matches on the service and user alone, while the item keyring 3 wrote also
        // carries `target = default`, so a second item under those names makes it ambiguous.
        Err(keyring::Error::Ambiguous(entries)) => {
            let targets = entries
                .iter()
                .map(|entry| {
                    entry
                        .get_attributes()
                        .map(|attributes| attributes.get("target").cloned())
                })
                .collect::<Result<Vec<_>, _>>()
                .map_err(|e| e.to_string())?;
            let Some(index) = find_default_target(&targets) else {
                return Err(format!(
                    "{} keyring items match the master key",
                    entries.len()
                ));
            };
            entries[index].get_secret().map_err(|e| e.to_string())?
        }
        secret => secret.map_err(|e| e.to_string())?,
    };
    if secret.len() != 32 {
        return Err(format!("keyring key wrong length: {}", secret.len()));
    }
    let mut key = [0u8; 32];
    key.copy_from_slice(&secret);
    Ok(key)
}

fn find_default_target(targets: &[Option<String>]) -> Option<usize> {
    let mut defaults = targets
        .iter()
        .enumerate()
        .filter(|(_, target)| target.as_deref() == Some("default"));
    match (defaults.next(), defaults.next()) {
        (Some((index, _)), None) => Some(index),
        _ => None,
    }
}

fn store_key_in_keyring(key: &[u8; 32]) -> Result<(), String> {
    let entry = keyring::Entry::new("sone", "master-key").map_err(|e| e.to_string())?;
    entry.set_secret(key).map_err(|e| e.to_string())
}

fn load_key_from_file(path: &Path) -> Result<[u8; 32], SoneError> {
    let data = fs::read(path)?;
    if data.len() != 32 {
        return Err(SoneError::Crypto(format!(
            "key file wrong length: {}",
            data.len()
        )));
    }
    let mut key = [0u8; 32];
    key.copy_from_slice(&data);
    Ok(key)
}

fn store_key_in_file(path: &Path, key: &[u8; 32]) -> Result<(), SoneError> {
    fs::write(path, key)?;

    // Set 0600 permissions on Unix
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o600))?;
    }

    let path_display = path.display();
    log::info!("Master key stored at {path_display} (mode 0600)");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{find_default_target, Aes256Gcm, Crypto, KeyInit, SEAL_OVERHEAD};

    const ENCRYPTED_SETTINGS: &str = "534f4e4501c622111897cd4b39f8b17e8c60a73c5d4ec563f92fc495a0283b5668c83ad20e22263e031c5cdec66028";
    const SEALED_TRACK: &str = "af4feb3bc7fc21236d7edfd0443f37baee2fa368d8145b3ed393752ab5d7f4e852";

    fn decode_hex(hex: &str) -> Vec<u8> {
        (0..hex.len())
            .step_by(2)
            .map(|index| u8::from_str_radix(&hex[index..index + 2], 16).unwrap())
            .collect()
    }

    #[test]
    fn only_a_single_default_target_settles_an_ambiguous_lookup() {
        let make_target = |value: &str| Some(value.to_string());
        let cases = [
            (vec![None, make_target("default")], Some(1)),
            (vec![make_target("default"), make_target("other")], Some(0)),
            (vec![make_target("default"), make_target("default")], None),
            (vec![None, make_target("other")], None),
        ];
        for (targets, expected) in cases {
            assert_eq!(find_default_target(&targets), expected, "{targets:?}");
        }
    }

    #[test]
    fn data_written_by_earlier_releases_still_opens() {
        let key: [u8; 32] = std::array::from_fn(|index| index as u8);
        let crypto = Crypto {
            cipher: Aes256Gcm::new_from_slice(&key).unwrap(),
        };

        let settings = crypto.decrypt(&decode_hex(ENCRYPTED_SETTINGS)).unwrap();
        let track = crypto
            .open(&decode_hex(SEALED_TRACK), b"offline/track")
            .unwrap();

        assert_eq!(settings, br#"{"volume":0.5}"#);
        assert_eq!(track, b"music");
    }

    #[test]
    fn sealed_data_opens_only_unchanged_and_with_its_associated_data() {
        let crypto = Crypto::for_tests();
        let sealed = crypto.seal(b"music", b"track 1").unwrap();
        assert_eq!(sealed.len(), "music".len() + SEAL_OVERHEAD);
        assert_eq!(crypto.open(&sealed, b"track 1").unwrap(), b"music");

        assert!(crypto.open(&sealed, b"track 2").is_err());
        assert!(Crypto::for_tests().open(&sealed, b"track 1").is_err());
        assert!(crypto.open(b"music", b"track 1").is_err());
        for index in 0..sealed.len() {
            let mut changed = sealed.clone();
            changed[index] ^= 1;
            assert!(crypto.open(&changed, b"track 1").is_err());
        }
        assert_ne!(crypto.seal(b"music", b"track 1").unwrap(), sealed);
    }
}
