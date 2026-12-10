//// Serialized in-memory transactional state cell with fault and conflict injection.

pub opaque type Store(state) {
  Store(pid: CellPid)
}

type CellPid

type Inner(state) {
  Inner(state: state, available: Bool, conflicts_remaining: Int)
}

pub type TxError(err) {
  DomainError(err)
  Conflict
  Unavailable(reason: String)
}

@external(erlang, "memstore_ffi", "start_cell")
fn start_cell(initial: Inner(state)) -> CellPid

@external(erlang, "memstore_ffi", "call_cell")
fn call_cell(
  pid: CellPid,
  fun: fn(Inner(state)) -> #(Inner(state), reply),
) -> reply

@external(erlang, "memstore_ffi", "stop_cell")
fn stop_cell(pid: CellPid) -> Nil

/// Creates a new in-memory transactional store initialized with `initial`.
pub fn new(initial: state) -> Store(state) {
  Store(
    pid: start_cell(Inner(
      state: initial,
      available: True,
      conflicts_remaining: 0,
    )),
  )
}

/// Stops the underlying BEAM process cell cleanly.
pub fn stop(store: Store(state)) -> Nil {
  stop_cell(store.pid)
}

/// Reads a snapshot of the state if the store is currently available.
pub fn read(store: Store(state), reader: fn(state) -> a) -> Result(a, String) {
  call_cell(store.pid, fn(inner) {
    case inner.available {
      False -> #(inner, Error("store unavailable"))
      True -> #(inner, Ok(reader(inner.state)))
    }
  })
}

/// Returns the raw current state regardless of simulated unavailability (for tests/inspection).
pub fn snapshot(store: Store(state)) -> state {
  call_cell(store.pid, fn(inner) { #(inner, inner.state) })
}

/// Runs an atomic read-modify-write transaction on the store.
pub fn transact(
  store: Store(state),
  tx: fn(state) -> Result(#(state, out), err),
) -> Result(out, TxError(err)) {
  call_cell(store.pid, fn(inner) {
    case inner.available {
      False -> #(inner, Error(Unavailable("store unavailable")))
      True ->
        case inner.conflicts_remaining > 0 {
          True -> #(
            Inner(..inner, conflicts_remaining: inner.conflicts_remaining - 1),
            Error(Conflict),
          )
          False ->
            case tx(inner.state) {
              Ok(#(next_state, out)) -> #(
                Inner(..inner, state: next_state),
                Ok(out),
              )
              Error(err) -> #(inner, Error(DomainError(err)))
            }
        }
    }
  })
}

/// Toggles simulated store availability (`False` triggers `Unavailable`).
pub fn set_available(store: Store(state), available: Bool) -> Nil {
  call_cell(store.pid, fn(inner) { #(Inner(..inner, available:), Nil) })
}

/// Forces the next `count` transactions to fail with `Conflict` to test retry loops.
pub fn inject_conflicts(store: Store(state), count: Int) -> Nil {
  call_cell(store.pid, fn(inner) {
    #(Inner(..inner, conflicts_remaining: count), Nil)
  })
}
