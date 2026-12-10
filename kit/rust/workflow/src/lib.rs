//! Project-agnostic workflow primitives: canonical SHA-256 fingerprinting,
//! optimistic concurrency retries, idempotent commands, and idempotent event reactions.

pub mod command;
pub mod commit;
pub mod fingerprint;
pub mod reaction;

use thiserror::Error;

/// Storage commit error distinguishing retryable conflicts from infrastructure outages.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum CommitError {
    #[error("optimistic concurrency or uniqueness conflict")]
    Conflict,
    #[error("backing store unavailable: {0}")]
    Unavailable(String),
}

/// Uniform application-layer failure separating domain refusals from infrastructure unavailability.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum Failure<R> {
    #[error("domain refusal")]
    Refusal(R),
    #[error("dependency unavailable: {0}")]
    Unavailable(String),
}

impl<R> Failure<R> {
    pub fn map_refusal<R2>(self, f: impl FnOnce(R) -> R2) -> Failure<R2> {
        match self {
            Self::Refusal(r) => Failure::Refusal(f(r)),
            Self::Unavailable(msg) => Failure::Unavailable(msg),
        }
    }
}
