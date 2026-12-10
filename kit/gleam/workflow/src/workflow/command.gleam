//// Idempotent command execution backed by a requester/request-identifier journal.

import gleam/option.{type Option, None, Some}
import workflow/commit

/// Uniform command failure separating domain refusals from infrastructure unavailability.
pub type Failure(refusal) {
  Refusal(refusal)
  Unavailable(reason: String)
}

/// Persisted outcome for a committed idempotent command.
pub type RecordedOutcome {
  RecordedOutcome(fingerprint: String, response_json: String)
}

/// Port to inspect and persist idempotent command outcomes.
pub type Journal {
  Journal(
    lookup: fn(String, String) -> Result(Option(RecordedOutcome), String),
    record: fn(String, String, RecordedOutcome) ->
      Result(Nil, commit.CommitError),
  )
}

/// Outcome of checking an incoming command against the request journal.
pub type IdempotenceCheck {
  Fresh
  Replay(response_json: String)
  FingerprintConflict
}

/// Checks whether `(requester, request_id)` has already committed with the same or a conflicting fingerprint.
pub fn check(
  journal: Journal,
  requester: String,
  request_id: String,
  fingerprint: String,
) -> Result(IdempotenceCheck, String) {
  case journal.lookup(requester, request_id) {
    Error(reason) -> Error(reason)
    Ok(None) -> Ok(Fresh)
    Ok(Some(recorded)) ->
      case recorded.fingerprint == fingerprint {
        True -> Ok(Replay(recorded.response_json))
        False -> Ok(FingerprintConflict)
      }
  }
}

/// Runs an idempotent command: replays identical retries, maps fingerprint mismatches
/// to `on_conflict`, and otherwise runs `execute`.
pub fn once(
  journal: Journal,
  requester: String,
  request_id: String,
  fingerprint: String,
  on_conflict: refusal,
  decode_replay: fn(String) -> Result(outcome, String),
  execute: fn() -> Result(outcome, Failure(refusal)),
) -> Result(outcome, Failure(refusal)) {
  case check(journal, requester, request_id, fingerprint) {
    Error(reason) -> Error(Unavailable(reason))
    Ok(FingerprintConflict) -> Error(Refusal(on_conflict))
    Ok(Replay(payload)) ->
      case decode_replay(payload) {
        Ok(outcome) -> Ok(outcome)
        Error(reason) -> Error(Unavailable(reason))
      }
    Ok(Fresh) -> execute()
  }
}
