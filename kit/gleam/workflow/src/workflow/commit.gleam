//// Optimistic concurrency commit retry loop.

pub type CommitError {
  Conflict
  Unavailable(reason: String)
}

/// Retries an optimistic write operation up to `max_attempts` times on `Conflict`.
/// Surfaces `Unavailable` immediately without retrying.
pub fn attempt(
  max_attempts: Int,
  operation: fn() -> Result(a, CommitError),
) -> Result(a, String) {
  do_attempt(max_attempts, operation)
}

fn do_attempt(
  remaining: Int,
  operation: fn() -> Result(a, CommitError),
) -> Result(a, String) {
  case operation() {
    Ok(value) -> Ok(value)
    Error(Unavailable(reason)) -> Error(reason)
    Error(Conflict) ->
      case remaining <= 1 {
        True -> Error("optimistic concurrency conflict after retries")
        False -> do_attempt(remaining - 1, operation)
      }
  }
}
