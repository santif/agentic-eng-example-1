//! Fail-fast environment variable configuration helpers with secret redaction.

use std::env;
use std::fmt;
use std::str::FromStr;
use std::time::Duration;

use thiserror::Error;

/// Startup configuration error reported before any network listener starts.
#[derive(Debug, Error, PartialEq, Eq)]
pub enum ConfigError {
    #[error("missing required environment variable: {0}")]
    Missing(String),
    #[error("environment variable {key} must not be blank")]
    Blank { key: String },
    #[error("invalid value for environment variable {key}: {detail}")]
    Invalid { key: String, detail: String },
}

/// Wrapper that redacts secret values in `Debug` and `Display` output.
#[derive(Clone, PartialEq, Eq)]
pub struct SecretString(String);

impl SecretString {
    pub fn new(value: impl Into<String>) -> Self {
        Self(value.into())
    }

    pub fn expose(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for SecretString {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("[REDACTED]")
    }
}

impl fmt::Display for SecretString {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("[REDACTED]")
    }
}

/// Reads a required non-blank string environment variable.
pub fn required(key: &str) -> Result<String, ConfigError> {
    required_from(key, |k| env::var(k).ok())
}

pub fn required_from(
    key: &str,
    lookup: impl Fn(&str) -> Option<String>,
) -> Result<String, ConfigError> {
    let raw = lookup(key).ok_or_else(|| ConfigError::Missing(key.to_owned()))?;
    if raw.trim().is_empty() {
        return Err(ConfigError::Blank {
            key: key.to_owned(),
        });
    }
    Ok(raw)
}

/// Reads a required secret string, rejecting blank values.
pub fn required_secret(key: &str) -> Result<SecretString, ConfigError> {
    required(key).map(SecretString::new)
}

/// Reads an optional secret string, treating unset or blank as `None`.
pub fn optional_secret(key: &str) -> Option<SecretString> {
    optional(key).map(SecretString::new)
}

/// Reads an optional non-blank string environment variable.
pub fn optional(key: &str) -> Option<String> {
    optional_from(key, |k| env::var(k).ok())
}

pub fn optional_from(key: &str, lookup: impl Fn(&str) -> Option<String>) -> Option<String> {
    lookup(key).filter(|v| !v.trim().is_empty())
}

/// Reads an optional string variable with a fallback default.
pub fn string_or(key: &str, default: &str) -> String {
    optional(key).unwrap_or_else(|| default.to_owned())
}

/// Reads a required variable and parses it into `T`.
pub fn required_parsed<T>(key: &str) -> Result<T, ConfigError>
where
    T: FromStr,
    T::Err: fmt::Display,
{
    required_parsed_from(key, |k| env::var(k).ok())
}

pub fn required_parsed_from<T>(
    key: &str,
    lookup: impl Fn(&str) -> Option<String>,
) -> Result<T, ConfigError>
where
    T: FromStr,
    T::Err: fmt::Display,
{
    let raw = required_from(key, lookup)?;
    raw.trim().parse::<T>().map_err(|err| ConfigError::Invalid {
        key: key.to_owned(),
        detail: err.to_string(),
    })
}

/// Reads an optional variable and parses it into `T`, falling back to `default` when unset.
pub fn parsed_or<T>(key: &str, default: T) -> Result<T, ConfigError>
where
    T: FromStr,
    T::Err: fmt::Display,
{
    parsed_or_from(key, default, |k| env::var(k).ok())
}

pub fn parsed_or_from<T>(
    key: &str,
    default: T,
    lookup: impl Fn(&str) -> Option<String>,
) -> Result<T, ConfigError>
where
    T: FromStr,
    T::Err: fmt::Display,
{
    match optional_from(key, lookup) {
        None => Ok(default),
        Some(raw) => raw.trim().parse::<T>().map_err(|err| ConfigError::Invalid {
            key: key.to_owned(),
            detail: err.to_string(),
        }),
    }
}

/// Reads an optional boolean flag (`true`/`false`/`1`/`0`/`yes`/`no`).
pub fn bool_or(key: &str, default: bool) -> Result<bool, ConfigError> {
    bool_or_from(key, default, |k| env::var(k).ok())
}

pub fn bool_or_from(
    key: &str,
    default: bool,
    lookup: impl Fn(&str) -> Option<String>,
) -> Result<bool, ConfigError> {
    match optional_from(key, lookup) {
        None => Ok(default),
        Some(raw) => match raw.trim().to_ascii_lowercase().as_str() {
            "true" | "1" | "yes" => Ok(true),
            "false" | "0" | "no" => Ok(false),
            other => Err(ConfigError::Invalid {
                key: key.to_owned(),
                detail: format!("expected boolean, got '{other}'"),
            }),
        },
    }
}

/// Reads an optional millisecond duration with a fallback default.
pub fn duration_ms_or(key: &str, default_ms: u64) -> Result<Duration, ConfigError> {
    let ms = parsed_or(key, default_ms)?;
    Ok(Duration::from_millis(ms))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn secret_never_leaks_in_debug_or_display() {
        let sec = SecretString::new("super-secret-token");
        assert_eq!(format!("{sec:?}"), "[REDACTED]");
        assert_eq!(format!("{sec}"), "[REDACTED]");
        assert_eq!(sec.expose(), "super-secret-token");
    }

    #[test]
    fn parses_defaults_booleans_and_rejects_bad_inputs() {
        assert_eq!(
            required_from("HOST", |_| None),
            Err(ConfigError::Missing("HOST".to_owned()))
        );
        assert_eq!(
            required_from("HOST", |_| Some("   ".to_owned())),
            Err(ConfigError::Blank {
                key: "HOST".to_owned()
            })
        );
        assert_eq!(parsed_or_from("PORT", 8080_u16, |_| None), Ok(8080));
        assert_eq!(
            parsed_or_from("PORT", 8080_u16, |_| Some("9090".to_owned())),
            Ok(9090)
        );
        assert!(parsed_or_from::<u16>("PORT", 8080, |_| Some("abc".to_owned())).is_err());
        assert_eq!(
            bool_or_from("FLAG", false, |_| Some("YES".to_owned())),
            Ok(true)
        );
        assert_eq!(
            bool_or_from("FLAG", true, |_| Some("0".to_owned())),
            Ok(false)
        );
        assert!(bool_or_from("FLAG", false, |_| Some("maybe".to_owned())).is_err());
    }
}
