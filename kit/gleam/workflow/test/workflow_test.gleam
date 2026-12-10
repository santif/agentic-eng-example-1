import gleam/dict
import gleam/list
import gleam/option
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

pub fn command_once_records_atomically_replays_and_rejects_conflicts_test() {
  let initial = #(0, dict.new())
  let lookup = fn(st: #(Int, dict.Dict(String, #(String, Int)))) {
    dict.get(st.1, "k1") |> option.from_result
  }
  let record = fn(
    st: #(Int, dict.Dict(String, #(String, Int))),
    fp: String,
    out: Int,
  ) {
    #(st.0, dict.insert(st.1, "k1", #(fp, out)))
  }

  // Fresh execution mutates state AND records journal atomically
  let assert Ok(#(s1, 1, ["ev-1"])) =
    command.once(
      initial,
      lookup,
      "fp1",
      "conflict",
      fn(st) { Ok(#(#(st.0 + 1, st.1), st.0 + 1, ["ev-1"])) },
      record,
    )
  assert s1.0 == 1
  assert dict.get(s1.1, "k1") == Ok(#("fp1", 1))

  // Identical retry replays without mutating state or emitting events
  let assert Ok(#(s2, 1, [])) =
    command.once(
      s1,
      lookup,
      "fp1",
      "conflict",
      fn(_) { Error("must not run") },
      record,
    )
  assert s2 == s1

  // Conflicting fingerprint refuses
  assert command.once(
      s1,
      lookup,
      "fp2",
      "conflict",
      fn(_) { Ok(#(s1, 99, [])) },
      record,
    )
    == Error("conflict")

  // Domain refusal does not consume the key
  assert command.once(
      initial,
      lookup,
      "fp1",
      "conflict",
      fn(_) { Error("domain-refusal") },
      record,
    )
    == Error("domain-refusal")
}

pub fn reaction_once_marks_handled_atomically_and_skips_duplicates_test() {
  let initial = #(0, [])
  let has = fn(st: #(Int, List(String)), id: String) { list.contains(st.1, id) }
  let mark = fn(st: #(Int, List(String)), id: String) { #(st.0, [id, ..st.1]) }

  let #(s1, evts1, out1) =
    reaction.once(initial, "e-1", has, mark, Nil, fn(st) {
      #(#(st.0 + 1, st.1), ["emitted"], Nil)
    })
  assert s1 == #(1, ["e-1"])
  assert evts1 == ["emitted"]
  assert out1 == Nil

  // Duplicate event is skipped cleanly
  let #(s2, evts2, _) =
    reaction.once(s1, "e-1", has, mark, Nil, fn(st) {
      #(#(st.0 + 100, st.1), ["must-not-emit"], Nil)
    })
  assert s2 == s1
  assert evts2 == []
}

pub fn validation_accumulates_all_errors_test() {
  let combined =
    validation.map2(Error(["e1"]), Error(["e2", "e3"]), fn(a, b) { #(a, b) })
  assert combined == Error(["e1", "e2", "e3"])
  assert validation.all([Ok(1), Error(["a"]), Ok(2), Error(["b"])])
    == Error(["a", "b"])
  assert validation.all([Ok(1), Ok(2)]) == Ok([1, 2])
}
