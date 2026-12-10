//! Idempotent event reaction execution helper with optimistic concurrency retries.

use std::future::Future;

use crate::CommitError;

/// Runs a transactional idempotent event reaction with up to `max_attempts` optimistic conflict retries.
pub async fn once<T, F, Fut>(max_attempts: usize, run_tx: F) -> Result<T, CommitError>
where
    F: FnMut() -> Fut,
    Fut: Future<Output = Result<T, CommitError>>,
{
    crate::commit::attempt(max_attempts, run_tx).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn executes_idempotent_reaction_helper() {
        let res = once(3, || async { Ok::<_, CommitError>(42_u32) }).await;
        assert_eq!(res, Ok(42));
    }
}
