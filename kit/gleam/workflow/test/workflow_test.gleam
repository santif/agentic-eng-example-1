import gleam/option.{None, Some}
import gleeunit
import workflow/command
import workflow/commit
import workflow/fingerprint.{IntVal, ListVal, ObjVal, StrVal}
import workflow/reaction
import workflow/validation

pub fn main() -> Nil {
  gleeunit.main()
}

pub fn commit_retries_on_conflict_and_stops_on_unavailable_test() {
  assert commit.attempt(3, fn() { Ok(42) }) == Ok(42)
  assert commit.attempt(3, fn() { Error(commit.Unavailable("db down")) })
    == Error("db down")
  assert commit.attempt(2, fn() { Error(commit.Conflict) })
    == Error("optimistic concurrency conflict after retries")
}

pub fn fingerprint_sorts_object_keys_and_preserves_list_order_test() {
  let d1 =
    fingerprint.digest("cmd", [
      #("b", IntVal(2)),
      #("a", StrVal("x")),
      #("items", ListVal([StrVal("first"), StrVal("second")])),
    ])
  let d2 =
    fingerprint.digest("cmd", [
      #("items", ListVal([StrVal("first"), StrVal("second")])),
      #("a", StrVal("x")),
      #("b", IntVal(2)),
    ])
  let d3 =
    fingerprint.digest("cmd", [
      #("a", StrVal("x")),
      #("b", IntVal(2)),
      #("items", ListVal([StrVal("second"), StrVal("first")])),
    ])
  assert d1 == d2
  assert d1 != d3
  assert fingerprint.encode_canonical(
      ObjVal([#("z", IntVal(1)), #("a", IntVal(2))]),
    )
    == "{\"a\":2,\"z\":1}"
}

pub fn command_and_reaction_idempotence_test() {
  let journal_hit =
    command.Journal(
      lookup: fn(_, _) {
        Ok(
          Some(command.RecordedOutcome(fingerprint: "fp1", response_json: "ok")),
        )
      },
      record: fn(_, _, _) { Ok(Nil) },
    )
  assert command.check(journal_hit, "u1", "k1", "fp1")
    == Ok(command.Replay("ok"))
  assert command.check(journal_hit, "u1", "k1", "fp2")
    == Ok(command.FingerprintConflict)

  let journal_miss =
    command.Journal(lookup: fn(_, _) { Ok(None) }, record: fn(_, _, _) {
      Ok(Nil)
    })
  assert command.check(journal_miss, "u1", "k1", "fp1") == Ok(command.Fresh)

  let seen = reaction.HandledLedger(has_handled: fn(_) { Ok(True) })
  assert reaction.once(seen, "ev-1", fn() { Error("must not run") }) == Ok(Nil)
}

pub fn validation_accumulates_all_errors_test() {
  let combined =
    validation.map2(Error(["e1"]), Error(["e2", "e3"]), fn(a, b) { #(a, b) })
  assert combined == Error(["e1", "e2", "e3"])
  assert validation.all([Ok(1), Error(["a"]), Ok(2), Error(["b"])])
    == Error(["a", "b"])
  assert validation.all([Ok(1), Ok(2)]) == Ok([1, 2])
}
