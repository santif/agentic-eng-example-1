use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// OAuth2/OIDC token bundle stored per named profile.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenSet {
    pub access_token: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub refresh_token: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id_token: Option<String>,
    #[serde(default = "default_bearer")]
    pub token_type: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires_at_epoch_secs: Option<u64>,
}

fn default_bearer() -> String {
    "Bearer".to_owned()
}

impl TokenSet {
    /// Returns `true` if `expires_at_epoch_secs` is present and within `skew_secs` of `now_epoch_secs`.
    pub fn is_expired_at(&self, now_epoch_secs: u64, skew_secs: u64) -> bool {
        self.expires_at_epoch_secs
            .is_some_and(|exp| now_epoch_secs.saturating_add(skew_secs) >= exp)
    }

    /// Returns `true` if the token is expired (or expiring within `skew_secs`) against current system time.
    pub fn is_expired_now(&self, skew_secs: u64) -> bool {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_secs())
            .unwrap_or(0);
        self.is_expired_at(now, skew_secs)
    }
}

#[derive(Debug, Error)]
pub enum TokenStoreError {
    #[error("token store I/O error: {0}")]
    Io(String),
    #[error("token serialization error: {0}")]
    Serialization(String),
    #[error("keyring error: {0}")]
    Keyring(String),
}

/// Pluggable persistence backend for OIDC token sets keyed by profile name.
pub trait TokenStore: Send + Sync {
    fn load(&self, profile: &str) -> Result<Option<TokenSet>, TokenStoreError>;
    fn save(&self, profile: &str, tokens: &TokenSet) -> Result<(), TokenStoreError>;
    fn delete(&self, profile: &str) -> Result<(), TokenStoreError>;
}

/// Ephemeral in-memory token store for tests and `--no-persist` runs.
#[derive(Debug, Default)]
pub struct MemoryTokenStore {
    entries: Mutex<HashMap<String, TokenSet>>,
}

impl MemoryTokenStore {
    pub fn new() -> Self {
        Self::default()
    }
}

impl TokenStore for MemoryTokenStore {
    fn load(&self, profile: &str) -> Result<Option<TokenSet>, TokenStoreError> {
        let guard = self
            .entries
            .lock()
            .map_err(|_| TokenStoreError::Io("mutex poisoned".to_owned()))?;
        Ok(guard.get(profile).cloned())
    }

    fn save(&self, profile: &str, tokens: &TokenSet) -> Result<(), TokenStoreError> {
        let mut guard = self
            .entries
            .lock()
            .map_err(|_| TokenStoreError::Io("mutex poisoned".to_owned()))?;
        guard.insert(profile.to_owned(), tokens.clone());
        Ok(())
    }

    fn delete(&self, profile: &str) -> Result<(), TokenStoreError> {
        let mut guard = self
            .entries
            .lock()
            .map_err(|_| TokenStoreError::Io("mutex poisoned".to_owned()))?;
        guard.remove(profile);
        Ok(())
    }
}

/// File-backed token store storing one JSON file per profile with owner-only `0600` permissions on Unix.
#[derive(Debug, Clone)]
pub struct FileTokenStore {
    dir: PathBuf,
}

impl FileTokenStore {
    pub fn new(dir: impl Into<PathBuf>) -> Self {
        Self { dir: dir.into() }
    }

    pub fn token_path(&self, profile: &str) -> PathBuf {
        let sanitized: String = profile
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || matches!(c, '-' | '_') {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        let stem = if sanitized.is_empty() {
            "default".to_owned()
        } else {
            sanitized
        };
        self.dir.join(format!("{stem}.tokens.json"))
    }

    fn set_owner_only_permissions(path: &Path) -> Result<(), TokenStoreError> {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let perms = fs::Permissions::from_mode(0o600);
            fs::set_permissions(path, perms).map_err(|e| TokenStoreError::Io(e.to_string()))?;
        }
        #[cfg(not(unix))]
        let _ = path;
        Ok(())
    }

    fn ensure_dir(&self) -> Result<(), TokenStoreError> {
        fs::create_dir_all(&self.dir).map_err(|e| TokenStoreError::Io(e.to_string()))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&self.dir, fs::Permissions::from_mode(0o700));
        }
        Ok(())
    }
}

impl TokenStore for FileTokenStore {
    fn load(&self, profile: &str) -> Result<Option<TokenSet>, TokenStoreError> {
        let path = self.token_path(profile);
        if !path.is_file() {
            return Ok(None);
        }
        let raw = fs::read_to_string(&path).map_err(|e| TokenStoreError::Io(e.to_string()))?;
        let tokens = serde_json::from_str(&raw)
            .map_err(|e| TokenStoreError::Serialization(e.to_string()))?;
        Ok(Some(tokens))
    }

    fn save(&self, profile: &str, tokens: &TokenSet) -> Result<(), TokenStoreError> {
        self.ensure_dir()?;
        let path = self.token_path(profile);
        let tmp_path = self.dir.join(format!(
            ".{}.tmp",
            path.file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("tokens")
        ));
        let payload = serde_json::to_string_pretty(tokens)
            .map_err(|e| TokenStoreError::Serialization(e.to_string()))?;
        fs::write(&tmp_path, payload).map_err(|e| TokenStoreError::Io(e.to_string()))?;
        Self::set_owner_only_permissions(&tmp_path)?;
        fs::rename(&tmp_path, &path).map_err(|e| TokenStoreError::Io(e.to_string()))?;
        Self::set_owner_only_permissions(&path)?;
        Ok(())
    }

    fn delete(&self, profile: &str) -> Result<(), TokenStoreError> {
        let path = self.token_path(profile);
        if path.is_file() {
            fs::remove_file(&path).map_err(|e| TokenStoreError::Io(e.to_string()))?;
        }
        Ok(())
    }
}

/// OS-native keyring token store (macOS Keychain, Windows Credential Manager, Linux Secret Service).
#[cfg(feature = "os-keyring")]
#[derive(Debug, Clone)]
pub struct KeyringTokenStore {
    service_name: String,
}

#[cfg(feature = "os-keyring")]
impl KeyringTokenStore {
    pub fn new(service_name: impl Into<String>) -> Self {
        Self {
            service_name: service_name.into(),
        }
    }
}

#[cfg(feature = "os-keyring")]
impl TokenStore for KeyringTokenStore {
    fn load(&self, profile: &str) -> Result<Option<TokenSet>, TokenStoreError> {
        let entry = keyring::Entry::new(&self.service_name, profile)
            .map_err(|e| TokenStoreError::Keyring(e.to_string()))?;
        match entry.get_password() {
            Ok(raw) => {
                let tokens = serde_json::from_str(&raw)
                    .map_err(|e| TokenStoreError::Serialization(e.to_string()))?;
                Ok(Some(tokens))
            }
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(err) => Err(TokenStoreError::Keyring(err.to_string())),
        }
    }

    fn save(&self, profile: &str, tokens: &TokenSet) -> Result<(), TokenStoreError> {
        let entry = keyring::Entry::new(&self.service_name, profile)
            .map_err(|e| TokenStoreError::Keyring(e.to_string()))?;
        let payload = serde_json::to_string(tokens)
            .map_err(|e| TokenStoreError::Serialization(e.to_string()))?;
        entry
            .set_password(&payload)
            .map_err(|e| TokenStoreError::Keyring(e.to_string()))
    }

    fn delete(&self, profile: &str) -> Result<(), TokenStoreError> {
        let entry = keyring::Entry::new(&self.service_name, profile)
            .map_err(|e| TokenStoreError::Keyring(e.to_string()))?;
        match entry.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(err) => Err(TokenStoreError::Keyring(err.to_string())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn file_token_store_round_trips_with_strict_permissions() {
        let dir = std::env::temp_dir().join(format!(
            "oidckit-store-test-{}-{}",
            std::process::id(),
            crate::pkce::random_urlsafe_token(6)
        ));
        let store = FileTokenStore::new(&dir);
        assert_eq!(store.load("dev").unwrap(), None);

        let tokens = TokenSet {
            access_token: "acc-123".to_owned(),
            refresh_token: Some("ref-456".to_owned()),
            id_token: None,
            token_type: "Bearer".to_owned(),
            expires_at_epoch_secs: Some(1_900_000_000),
        };
        store.save("dev", &tokens).unwrap();
        assert_eq!(store.load("dev").unwrap(), Some(tokens.clone()));

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(store.token_path("dev"))
                .unwrap()
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(mode, 0o600, "token file must be owner-read/write only");
        }

        store.delete("dev").unwrap();
        assert_eq!(store.load("dev").unwrap(), None);
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn token_expiry_respects_skew() {
        let tokens = TokenSet {
            access_token: "a".to_owned(),
            refresh_token: None,
            id_token: None,
            token_type: "Bearer".to_owned(),
            expires_at_epoch_secs: Some(1000),
        };
        assert!(!tokens.is_expired_at(950, 30));
        assert!(tokens.is_expired_at(970, 30));
        assert!(tokens.is_expired_at(1000, 0));
    }
}
