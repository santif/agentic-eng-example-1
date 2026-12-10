//// Idempotent event reaction execution backed by a handled-event ledger.

/// Port checking whether a given event identifier has already been committed.
pub type HandledLedger {
  HandledLedger(has_handled: fn(String) -> Result(Bool, String))
}

/// Skips `execute` if `event_id` is already recorded in `ledger`; otherwise runs `execute`.
pub fn once(
  ledger: HandledLedger,
  event_id: String,
  execute: fn() -> Result(Nil, String),
) -> Result(Nil, String) {
  case ledger.has_handled(event_id) {
    Error(reason) -> Error(reason)
    Ok(True) -> Ok(Nil)
    Ok(False) -> execute()
  }
}
