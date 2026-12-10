import contract_test/json_eq
import contract_test/manifest.{SampleEntry}
import gleam/option.{None}
import gleeunit

pub fn main() -> Nil {
  gleeunit.main()
}

pub fn structural_json_equality_ignores_key_order_and_catches_diffs_test() {
  assert json_eq.equal(
      "{\"b\": 2, \"a\": [1, {\"y\": true, \"x\": null}]}",
      "{\"a\":[1,{\"x\":null,\"y\":true}],\"b\":2}",
    )
    == Ok(Nil)

  let assert Error(_) = json_eq.equal("{\"a\": 1}", "{\"a\": 2}")
  let assert Error(_) =
    json_eq.equal("{\"a\": 1}", "{\"a\": 1, \"extra\": true}")
  let assert Error(_) = json_eq.equal("{\"a\": [1, 2]}", "{\"a\": [2, 1]}")
}

pub fn manifest_coverage_detects_missing_samples_test() {
  let entries = [
    SampleEntry("events/a.json", "event", None, None),
    SampleEntry("http/b.json", "refusal", None, None),
  ]
  assert manifest.check_all_covered(entries, ["events/a.json", "http/b.json"])
    == Ok(Nil)
  assert manifest.check_all_covered(entries, ["events/a.json"])
    == Error(["http/b.json"])
}
