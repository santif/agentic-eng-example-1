//// Atomic in-transaction idempotent event reaction execution.

/// Runs an idempotent event reaction inside a single atomic transaction/state transition:
/// - If `has_handled(state, event_id)` is `True` -> preserves `state`, emits zero events,
///   and returns `empty_out`.
/// - Otherwise -> runs `decide(state)` and atomically marks `event_id` handled inside
///   `next_state` via `mark_handled` before returning.
pub fn once(
  state: state,
  event_id: String,
  has_handled: fn(state, String) -> Bool,
  mark_handled: fn(state, String) -> state,
  empty_out: out,
  decide: fn(state) -> #(state, List(event), out),
) -> #(state, List(event), out) {
  case has_handled(state, event_id) {
    True -> #(state, [], empty_out)
    False -> {
      let #(next_state, events, out) = decide(state)
      #(mark_handled(next_state, event_id), events, out)
    }
  }
}
