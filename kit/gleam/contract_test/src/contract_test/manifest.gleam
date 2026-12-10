//// Golden sample manifest loader, coverage checker, and fixture file reader.

import gleam/dynamic/decode
import gleam/json
import gleam/list
import gleam/option.{type Option, None}
import gleam/set
import simplifile

pub type SampleEntry {
  SampleEntry(
    file: String,
    kind: String,
    schema: Option(String),
    spec: Option(String),
  )
}

pub fn load_manifest(path: String) -> Result(List(SampleEntry), String) {
  case simplifile.read(path) {
    Error(_) -> Error("failed to read manifest: " <> path)
    Ok(raw) -> {
      let entry_decoder = {
        use file <- decode.field("file", decode.string)
        use kind <- decode.field("kind", decode.string)
        use schema <- decode.optional_field(
          "schema",
          None,
          decode.optional(decode.string),
        )
        use spec <- decode.optional_field(
          "spec",
          None,
          decode.optional(decode.string),
        )
        decode.success(SampleEntry(file:, kind:, schema:, spec:))
      }
      let root = {
        use samples <- decode.field("samples", decode.list(entry_decoder))
        decode.success(samples)
      }
      case json.parse(raw, root) {
        Ok(entries) -> Ok(entries)
        Error(_) -> Error("invalid manifest JSON: " <> path)
      }
    }
  }
}

/// Checks that every sample file declared in `entries` appears in `verified_files`.
pub fn check_all_covered(
  entries: List(SampleEntry),
  verified_files: List(String),
) -> Result(Nil, List(String)) {
  let covered = set.from_list(verified_files)
  let missing =
    entries
    |> list.map(fn(e) { e.file })
    |> list.filter(fn(f) { !set.contains(covered, f) })
  case missing {
    [] -> Ok(Nil)
    _ -> Error(missing)
  }
}

pub fn read_file(path: String) -> Result(String, String) {
  case simplifile.read(path) {
    Ok(content) -> Ok(content)
    Error(_) -> Error("failed to read file: " <> path)
  }
}
