//// Canonical SHA-256 request fingerprinting with deterministic key ordering.

import gleam/int
import gleam/list
import gleam/string

/// Canonical JSON-like value used to build deterministic SHA-256 fingerprints.
pub type CanonicalValue {
  NullVal
  BoolVal(Bool)
  IntVal(Int)
  StrVal(String)
  ListVal(List(CanonicalValue))
  ObjVal(List(#(String, CanonicalValue)))
}

@external(erlang, "workflow_ffi", "sha256_hex")
pub fn sha256_hex(input: String) -> String

/// Serializes a `CanonicalValue` deterministically (object keys sorted lexicographically;
/// list order preserved as supplied by the caller).
pub fn encode_canonical(value: CanonicalValue) -> String {
  case value {
    NullVal -> "null"
    BoolVal(True) -> "true"
    BoolVal(False) -> "false"
    IntVal(n) -> int.to_string(n)
    StrVal(s) -> "\"" <> escape_string(s) <> "\""
    ListVal(items) ->
      "[" <> { items |> list.map(encode_canonical) |> string.join(",") } <> "]"
    ObjVal(entries) -> {
      let sorted =
        entries
        |> list.sort(fn(a, b) { string.compare(a.0, b.0) })
        |> list.map(fn(pair) {
          "\"" <> escape_string(pair.0) <> "\":" <> encode_canonical(pair.1)
        })
      "{" <> string.join(sorted, ",") <> "}"
    }
  }
}

/// Computes the lowercase hex SHA-256 digest of a command kind and its canonical fields.
pub fn digest(
  command_kind: String,
  fields: List(#(String, CanonicalValue)),
) -> String {
  let payload =
    encode_canonical(
      ObjVal([#("kind", StrVal(command_kind)), #("fields", ObjVal(fields))]),
    )
  sha256_hex(payload)
}

fn escape_string(s: String) -> String {
  s
  |> string.replace("\\", "\\\\")
  |> string.replace("\"", "\\\"")
  |> string.replace("\n", "\\n")
  |> string.replace("\r", "\\r")
  |> string.replace("\t", "\\t")
}
