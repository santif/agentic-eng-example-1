//// Atomic in-transaction idempotent command execution.

import gleam/option.{type Option, None, Some}

/// Uniform command failure separating domain refusals from infrastructure unavailability.
pub type Failure(refusal) {
  Refusal(refusal)
  Unavailable(reason: String)
}

/// Runs an idempotent command decision inside a single atomic transaction/state transition:
/// - If `lookup(state)` finds a recorded `#(stored_fp, stored_outcome)`:
///   - Matching fingerprint -> preserves `state`, emits zero events, replays `stored_outcome`.
///   - Different fingerprint -> refuses with `on_conflict`, preserving `state`.
/// - If `lookup(state)` returns `None`:
///   - Runs `decide(state)`.
///   - On `Error(refusal)` -> preserves `state` without consuming the request identifier.
///   - On `Ok(#(next_state, outcome, events))` -> atomically records `(fingerprint, outcome)`
///     inside `next_state` via `record_outcome` before returning.
pub fn once(
  state: state,
  lookup: fn(state) -> Option(#(String, outcome)),
  fingerprint: String,
  on_conflict: refusal,
  decide: fn(state) -> Result(#(state, outcome, List(event)), refusal),
  record_outcome: fn(state, String, outcome) -> state,
) -> Result(#(state, outcome, List(event)), refusal) {
  case lookup(state) {
    Some(#(stored_fp, stored_outcome)) ->
      case stored_fp == fingerprint {
        True -> Ok(#(state, stored_outcome, []))
        False -> Error(on_conflict)
      }
    None ->
      case decide(state) {
        Error(refusal) -> Error(refusal)
        Ok(#(next_state, outcome, events)) ->
          Ok(#(
            record_outcome(next_state, fingerprint, outcome),
            outcome,
            events,
          ))
      }
  }
}
