//! Named profile configuration (`~/.config/the-shop/config.toml`) and token storage paths.
//! @implements ADR-0015, ADR-0016

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use shop_api_client::GatewayEndpoints;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum ConfigError {
    #[error("failed to read config file {path}: {source}")]
    Read {
        path: String,
        source: std::io::Error,
    },
    #[error("failed to write config file {path}: {source}")]
    Write {
        path: String,
        source: std::io::Error,
    },
    #[error("invalid TOML in config file {path}: {source}")]
    Parse {
        path: String,
        source: toml::de::Error,
    },
    #[error("profile '{0}' not found in configuration")]
    ProfileNotFound(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfileConfig {
    pub issuer_url: String,
    pub client_id: String,
    #[serde(default = "default_role_claim")]
    pub role_claim: String,
    #[serde(default = "default_scopes")]
    pub scopes: Vec<String>,
    #[serde(default)]
    pub endpoints: GatewayEndpoints,
}

fn default_role_claim() -> String {
    "roles".to_owned()
}

fn default_scopes() -> Vec<String> {
    vec![
        "openid".to_owned(),
        "profile".to_owned(),
        "email".to_owned(),
    ]
}

impl Default for ProfileConfig {
    fn default() -> Self {
        Self {
            issuer_url: "http://127.0.0.1:8085/realms/the-shop".to_owned(),
            client_id: "shop-cli".to_owned(),
            role_claim: default_role_claim(),
            scopes: default_scopes(),
            endpoints: GatewayEndpoints::default(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppConfig {
    #[serde(default = "default_profile_name")]
    pub active_profile: String,
    #[serde(default)]
    pub profiles: BTreeMap<String, ProfileConfig>,
}

fn default_profile_name() -> String {
    "local".to_owned()
}

impl Default for AppConfig {
    fn default() -> Self {
        let mut profiles = BTreeMap::new();
        profiles.insert("local".to_owned(), ProfileConfig::default());
        Self {
            active_profile: "local".to_owned(),
            profiles,
        }
    }
}

impl AppConfig {
    pub fn default_config_path() -> PathBuf {
        if let Ok(explicit) = std::env::var("THE_SHOP_CONFIG")
            && !explicit.trim().is_empty()
        {
            return PathBuf::from(explicit);
        }
        if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME")
            && !xdg.trim().is_empty()
        {
            return PathBuf::from(xdg).join("the-shop").join("config.toml");
        }
        if let Ok(home) = std::env::var("HOME")
            && !home.trim().is_empty()
        {
            return PathBuf::from(home)
                .join(".config")
                .join("the-shop")
                .join("config.toml");
        }
        PathBuf::from(".the-shop-config.toml")
    }

    pub fn token_store_dir(config_path: &Path) -> PathBuf {
        config_path
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .join("tokens")
    }

    pub fn load(path: &Path) -> Result<Self, ConfigError> {
        if !path.is_file() {
            return Ok(Self::default());
        }
        let raw = fs::read_to_string(path).map_err(|source| ConfigError::Read {
            path: path.display().to_string(),
            source,
        })?;
        let mut cfg: AppConfig = toml::from_str(&raw).map_err(|source| ConfigError::Parse {
            path: path.display().to_string(),
            source,
        })?;
        if cfg.profiles.is_empty() {
            cfg.profiles
                .insert(cfg.active_profile.clone(), ProfileConfig::default());
        }
        Ok(cfg)
    }

    pub fn save(&self, path: &Path) -> Result<(), ConfigError> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(|source| ConfigError::Write {
                path: path.display().to_string(),
                source,
            })?;
        }
        let serialized = toml::to_string_pretty(self).unwrap_or_default();
        fs::write(path, serialized).map_err(|source| ConfigError::Write {
            path: path.display().to_string(),
            source,
        })
    }

    pub fn resolve_profile(
        &self,
        requested: Option<&str>,
    ) -> Result<(String, ProfileConfig), ConfigError> {
        let name = requested
            .map(ToOwned::to_owned)
            .unwrap_or_else(|| self.active_profile.clone());
        let profile = self
            .profiles
            .get(&name)
            .cloned()
            .ok_or_else(|| ConfigError::ProfileNotFound(name.clone()))?;
        Ok((name, profile))
    }
}
