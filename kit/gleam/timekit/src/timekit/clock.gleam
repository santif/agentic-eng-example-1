//// Deterministic and adjustable clock abstractions.

import timekit/timestamp.{type Timestamp}

/// Port providing the current UTC timestamp.
pub type Clock {
  Clock(now: fn() -> Timestamp)
}

/// Handle to an in-memory adjustable clock for deterministic tests and dev control.
pub opaque type AdjustableClock {
  AdjustableClock(ref: EtsTable)
}

type EtsTable

@external(erlang, "timekit_ffi", "now_unix_seconds")
fn erlang_now_unix_seconds() -> Int

@external(erlang, "timekit_ffi", "new_ref")
fn new_ref(initial: Timestamp) -> EtsTable

@external(erlang, "timekit_ffi", "get_ref")
fn get_ref(ref: EtsTable) -> Timestamp

@external(erlang, "timekit_ffi", "set_ref")
fn set_ref(ref: EtsTable, value: Timestamp) -> Nil

/// Real system UTC clock.
pub fn system() -> Clock {
  Clock(now: fn() { timestamp.from_unix_seconds(erlang_now_unix_seconds()) })
}

/// Fixed constant clock.
pub fn fixed(ts: Timestamp) -> Clock {
  Clock(now: fn() { ts })
}

/// Creates a mutable in-memory clock initialized to `initial`.
pub fn adjustable(initial: Timestamp) -> AdjustableClock {
  AdjustableClock(ref: new_ref(initial))
}

pub fn as_clock(handle: AdjustableClock) -> Clock {
  Clock(now: fn() { get_ref(handle.ref) })
}

pub fn now(handle: AdjustableClock) -> Timestamp {
  get_ref(handle.ref)
}

pub fn set(handle: AdjustableClock, value: Timestamp) -> Nil {
  set_ref(handle.ref, value)
}

pub fn advance_seconds(handle: AdjustableClock, delta: Int) -> Timestamp {
  let next = timestamp.add_seconds(get_ref(handle.ref), delta)
  set_ref(handle.ref, next)
  next
}
