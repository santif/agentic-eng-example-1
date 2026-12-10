//// Dynamic KB-to-code `@implements` traceability verifier and JSON report generator.

import architecture_guard/layers
import gleam/dict
import gleam/json
import gleam/list
import gleam/option.{type Option, None, Some}
import gleam/set
import gleam/string
import simplifile

pub type TraceabilityConfig {
  TraceabilityConfig(
    src_dir: String,
    kb_rules_dir: String,
    kb_use_cases_dir: String,
    kb_reactions_dir: String,
    kb_requirements_dir: String,
    kb_decisions_dir: String,
    output_json_path: Option(String),
  )
}

pub type TraceabilityReport {
  TraceabilityReport(
    /// Source modules lacking any `//// @implements` annotation.
    missing_implements: List(String),
    /// `#(module, id)` pairs citing an identifier not declared anywhere in the KB.
    unknown_ids: List(#(String, String)),
    /// Required KB IDs (rules, use cases, reactions) not implemented by any module.
    uncovered_ids: List(String),
    /// Count of discovered required KB IDs (computed dynamically, never hardcoded).
    required_count: Int,
  )
}

pub fn check(config: TraceabilityConfig) -> Result(TraceabilityReport, String) {
  case layers.walk_gleam_files(config.src_dir) {
    Error(e) -> Error(e)
    Ok(files) -> {
      let prefix_len = string.length(config.src_dir) + 1
      let kb_rules = collect_frontmatter_ids(config.kb_rules_dir)
      let kb_ucs = collect_frontmatter_ids(config.kb_use_cases_dir)
      let kb_reactions = collect_reaction_ids(config.kb_reactions_dir)
      let kb_reqs = collect_requirement_ids(config.kb_requirements_dir)
      let kb_adrs = collect_frontmatter_ids(config.kb_decisions_dir)

      let required_ids = list.flatten([kb_rules, kb_ucs, kb_reactions])
      let all_valid_ids =
        list.flatten([required_ids, kb_reqs, kb_adrs]) |> set.from_list

      let #(entries, missing_rev) =
        list.fold(files, #([], []), fn(acc, path) {
          let #(mods, miss) = acc
          let module =
            path |> string.drop_start(prefix_len) |> string.drop_end(6)
          case simplifile.read(path) {
            Error(_) -> #(mods, [module, ..miss])
            Ok(source) ->
              case extract_implements(source) {
                [] -> #(mods, [module, ..miss])
                ids -> #([#(module, ids), ..mods], miss)
              }
          }
        })

      let entries_sorted =
        list.sort(entries, fn(a, b) { string.compare(a.0, b.0) })

      let unknown_ids =
        list.flat_map(entries_sorted, fn(entry) {
          let #(module, ids) = entry
          list.filter_map(ids, fn(id) {
            case set.contains(all_valid_ids, id) {
              True -> Error(Nil)
              False -> Ok(#(module, id))
            }
          })
        })

      let implemented =
        entries_sorted
        |> list.flat_map(fn(e) { e.1 })
        |> set.from_list

      let uncovered_ids =
        list.filter(required_ids, fn(id) { !set.contains(implemented, id) })

      case config.output_json_path {
        None -> Nil
        Some(out_path) -> {
          let by_module =
            list.map(entries_sorted, fn(e) {
              #(e.0, json.array(e.1, json.string))
            })
          let by_id =
            entries_sorted
            |> list.fold(dict.new(), fn(acc, entry) {
              let #(module, ids) = entry
              list.fold(ids, acc, fn(m, id) {
                let cur = case dict.get(m, id) {
                  Ok(xs) -> xs
                  Error(Nil) -> []
                }
                dict.insert(m, id, list.append(cur, [module]))
              })
            })
            |> dict.to_list
            |> list.sort(fn(a, b) { string.compare(a.0, b.0) })
            |> list.map(fn(pair) { #(pair.0, json.array(pair.1, json.string)) })
          let payload =
            json.object([
              #("version", json.string("1.0")),
              #("modules", json.object(by_module)),
              #("by_id", json.object(by_id)),
            ])
            |> json.to_string
          let _ = simplifile.write(out_path, payload)
          Nil
        }
      }

      Ok(TraceabilityReport(
        missing_implements: list.reverse(missing_rev),
        unknown_ids:,
        uncovered_ids:,
        required_count: list.length(required_ids),
      ))
    }
  }
}

pub fn extract_implements(source: String) -> List(String) {
  source
  |> string.split("\n")
  |> list.flat_map(fn(line) {
    case string.split_once(line, "@implements") {
      Ok(#(_, rest)) ->
        rest
        |> string.split(",")
        |> list.map(string.trim)
        |> list.filter(fn(s) { !string.is_empty(s) })
      Error(Nil) -> []
    }
  })
}

fn collect_frontmatter_ids(dir: String) -> List(String) {
  case simplifile.read_directory(dir) {
    Error(_) -> []
    Ok(entries) ->
      entries
      |> list.sort(string.compare)
      |> list.filter(fn(f) { string.ends_with(f, ".md") && f != "index.md" })
      |> list.filter_map(fn(f) {
        case simplifile.read(dir <> "/" <> f) {
          Error(_) -> Error(Nil)
          Ok(src) ->
            src
            |> string.split("\n")
            |> list.find_map(fn(line) {
              case string.split_once(line, "-id:") {
                Ok(#(prefix, rest)) ->
                  case string.starts_with(string.trim(prefix), "x-") {
                    True -> Ok(string.trim(rest))
                    False -> Error(Nil)
                  }
                Error(Nil) -> Error(Nil)
              }
            })
        }
      })
  }
}

fn collect_reaction_ids(dir: String) -> List(String) {
  case simplifile.read_directory(dir) {
    Error(_) -> []
    Ok(entries) ->
      entries
      |> list.sort(string.compare)
      |> list.filter(fn(f) { string.ends_with(f, ".md") && f != "index.md" })
      |> list.flat_map(fn(f) {
        case simplifile.read(dir <> "/" <> f) {
          Error(_) -> []
          Ok(src) ->
            src
            |> string.split("\n")
            |> list.filter_map(fn(line) {
              case line {
                "## " <> rest -> {
                  let assert [code, ..] = string.split(rest, " ")
                  case string.contains(code, "-R") {
                    True -> Ok(code)
                    False -> Error(Nil)
                  }
                }
                _ -> Error(Nil)
              }
            })
        }
      })
  }
}

fn collect_requirement_ids(dir: String) -> List(String) {
  case simplifile.read_directory(dir) {
    Error(_) -> []
    Ok(entries) ->
      entries
      |> list.sort(string.compare)
      |> list.filter(fn(f) { string.ends_with(f, ".md") && f != "index.md" })
      |> list.flat_map(fn(f) {
        case simplifile.read(dir <> "/" <> f) {
          Error(_) -> []
          Ok(src) ->
            src
            |> string.split("\n")
            |> list.filter_map(fn(line) {
              let trimmed = string.trim(line)
              case string.starts_with(trimmed, "|") {
                False -> Error(Nil)
                True -> {
                  let cells =
                    trimmed
                    |> string.split("|")
                    |> list.map(string.trim)
                    |> list.filter(fn(c) { !string.is_empty(c) })
                  case cells {
                    [first, ..] ->
                      case string.starts_with(first, "FR-") {
                        True -> Ok(first)
                        False -> Error(Nil)
                      }
                    _ -> Error(Nil)
                  }
                }
              }
            })
        }
      })
  }
}
