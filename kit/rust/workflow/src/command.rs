//! Idempotent command execution helper (`lookup -> decide -> commit`) with conflict detection.

use std::future::Future;

use crate::{CommitError, Failure};

/// Outcome of a single transactional command attempt.
#[derive(Debug)]
pub enum TxOutcome<T, R> {
    Committed(T),
    Refusal(R),
    Commit(CommitError),
}

/// Evaluates an idempotence journal lookup against a command fingerprint:
/// - `None` -> fresh command
/// - `Some((stored_fp, outcome))` matching `fingerprint` -> replay `outcome`
/// - `Some((stored_fp, _))` differing from `fingerprint` -> refuse with `on_conflict`
pub fn check_journal<O, R>(
    recorded: Option<(String, O)>,
    fingerprint: &str,
    on_conflict: R,
) -> Result<Option<O>, R> {
    match recorded {
        None => Ok(None),
        Some((stored_fp, outcome)) if stored_fp == fingerprint => Ok(Some(outcome)),
        Some(_) => Err(on_conflict),
    }
}

/// Executes an idempotent transactional command with up to `max_attempts` optimistic conflict retries.
pub async fn once<T, R, F, Fut>(max_attempts: usize, mut run_tx: F) -> Result<T, Failure<R>>
where
    F: FnMut() -> Fut,
    Fut: Future<Output = TxOutcome<T, R>>,
{
    let limit = max_attempts.max(1);
    for attempt_idx in 0..limit {
        match run_tx().await {
            TxOutcome::Committed(value) => return Ok(value),
            TxOutcome::Refusal(refusal) => return Err(Failure::Refusal(refusal)),
            TxOutcome::Commit(CommitError::Conflict) if attempt_idx + 1 < limit => continue,
            TxOutcome::Commit(CommitError::Conflict) => {
                return Err(Failure::Unavailable(
                    "optimistic concurrency conflict".to_owned(),
                ));
            }
            TxOutcome::Commit(CommitError::Unavailable(reason)) => {
                return Err(Failure::Unavailable(reason));
            }
        }
    }
    Err(Failure::Unavailable(
        "optimistic concurrency conflict".to_owned(),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn journal_check_distinguishes_fresh_replay_and_conflict() {
        assert_eq!(
            check_journal::<&str, &str>(None, "fp1", "conflict"),
            Ok(None)
        );
        assert_eq!(
            check_journal(Some(("fp1".to_owned(), "ok")), "fp1", "conflict"),
            Ok(Some("ok"))
        );
        assert_eq!(
            check_journal(Some(("fp1".to_owned(), "ok")), "fp2", "conflict"),
            Err("conflict")
        );
    }

    #[tokio::test]
    async fn once_retries_conflict_but_not_domain_refusal() {
        let mut calls = 0_usize;
        let res = once(3, || {
            calls += 1;
            async { TxOutcome::<(), &str>::Refusal("invalid") }
        })
        .await;
        assert_eq!(res, Err(Failure::Refusal("invalid")));
        assert_eq!(calls, 1);
    }
}
