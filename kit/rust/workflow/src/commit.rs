//! Optimistic concurrency retry helper.

use std::future::Future;

use crate::CommitError;

/// Retries an async operation up to `max_attempts` times when it returns `CommitError::Conflict`.
pub async fn attempt<T, F, Fut>(max_attempts: usize, mut operation: F) -> Result<T, CommitError>
where
    F: FnMut() -> Fut,
    Fut: Future<Output = Result<T, CommitError>>,
{
    let limit = max_attempts.max(1);
    for attempt_idx in 0..limit {
        match operation().await {
            Ok(value) => return Ok(value),
            Err(CommitError::Conflict) if attempt_idx + 1 < limit => continue,
            Err(err) => return Err(err),
        }
    }
    Err(CommitError::Conflict)
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use super::*;

    #[tokio::test]
    async fn retries_conflicts_until_success_or_limit() {
        let count = AtomicUsize::new(0);
        let res = attempt(3, || {
            let n = count.fetch_add(1, Ordering::SeqCst);
            async move {
                if n < 2 {
                    Err(CommitError::Conflict)
                } else {
                    Ok("committed")
                }
            }
        })
        .await;
        assert_eq!(res, Ok("committed"));
        assert_eq!(count.load(Ordering::SeqCst), 3);

        let fail = attempt::<(), _, _>(2, || async { Err(CommitError::Conflict) }).await;
        assert_eq!(fail, Err(CommitError::Conflict));
    }
}
