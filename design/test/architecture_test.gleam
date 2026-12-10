//// Static architecture boundary enforcement and KB-to-design @implements traceability check.

import gleam/dict
import gleam/json
import gleam/list
import gleam/set
import gleam/string
import simplifile

const contexts = ["ordering", "billing", "shipping", "notifications"]

pub fn layer_and_context_boundaries_test() {
  let files = walk_gleam_files("src")
  assert files != []

  let violations =
    list.flat_map(files, fn(path) {
      let module = path |> string.drop_start(4) |> string.drop_end(6)
      let assert Ok(source) = simplifile.read(path)
      imports(source)
      |> list.filter(fn(imported) { !allowed(module, imported) })
      |> list.map(fn(imported) { module <> " must not import " <> imported })
    })

  assert violations == []
}

pub fn traceability_and_kb_coverage_test() {
  let files = walk_gleam_files("src")

  // Collect module -> implemented IDs from `//// @implements ...` headers
  let entries =
    list.filter_map(files, fn(path) {
      let module = path |> string.drop_start(4) |> string.drop_end(6)
      let assert Ok(source) = simplifile.read(path)
      let ids = extract_implements(source)
      case ids {
        [] -> Error(Nil)
        _ -> Ok(#(module, ids))
      }
    })

  let implemented =
    entries
    |> list.flat_map(fn(e) { e.1 })
    |> set.from_list

  // Collect all normative BR-*, UC-*, and *-R* IDs from ../kb/
  let kb_rules = collect_frontmatter_ids("../kb/rules")
  let kb_ucs = collect_frontmatter_ids("../kb/use-cases")
  let kb_reactions = collect_reaction_ids("../kb/reactions")
  let required_ids = list.flatten([kb_rules, kb_ucs, kb_reactions])
  assert list.length(kb_rules) == 54
  assert list.length(kb_ucs) == 13
  assert list.length(kb_reactions) == 24

  let missing =
    list.filter(required_ids, fn(id) { !set.contains(implemented, id) })
  assert missing == []

  // Emit build/traceability.json (gitignored artifact for downstream tooling)
  let by_module =
    entries
    |> list.sort(fn(a, b) { string.compare(a.0, b.0) })
    |> list.map(fn(e) { #(e.0, json.array(e.1, json.string)) })

  let by_id =
    entries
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

  let assert Ok(Nil) = simplifile.write("build/traceability.json", payload)
}

fn allowed(module: String, imported: String) -> Bool {
  let within = fn(prefix) { string.starts_with(imported, prefix <> "/") }
  let is_stdlib_pure =
    string.starts_with(imported, "gleam/") && imported != "gleam/json"
  let is_time_pure =
    imported == "timekit/timestamp" || imported == "timekit/calendar"
  let is_time_any = string.starts_with(imported, "timekit/")
  let is_workflow = string.starts_with(imported, "workflow/")
  let is_memstore = string.starts_with(imported, "memstore/")
  let is_httpkit = string.starts_with(imported, "httpkit/")
  let other_context = fn(ctx) {
    let assert [first, ..] = string.split(imported, "/")
    first != ctx && list.contains(contexts, first)
  }

  case string.split(module, "/") {
    ["shop"] -> True
    ["shop", ..] -> !other_context("")
    [ctx] -> list.contains(contexts, ctx) && !other_context(ctx)
    [ctx, "domain", ..] ->
      list.contains(contexts, ctx)
      && {
        is_stdlib_pure
        || is_time_pure
        || imported == "workflow/validation"
        || within(ctx <> "/domain")
      }
    [ctx, "application", ..] ->
      list.contains(contexts, ctx)
      && {
        is_stdlib_pure
        || is_time_any
        || is_workflow
        || within(ctx <> "/domain")
        || within(ctx <> "/application")
      }
    [ctx, "infra", ..] ->
      list.contains(contexts, ctx)
      && !other_context(ctx)
      && !within(ctx <> "/presentation")
      && !is_httpkit
      && imported != ctx
    [ctx, "presentation", ..] ->
      list.contains(contexts, ctx)
      && !other_context(ctx)
      && !within(ctx <> "/infra")
      && !is_memstore
      && !string.starts_with(imported, "shop/")
      && imported != "shop"
      && imported != ctx
    _ -> False
  }
}

fn imports(source: String) -> List(String) {
  source
  |> string.split("\n")
  |> list.filter_map(fn(line) {
    case line {
      "import " <> rest -> {
        let assert [name, ..] = string.split(rest, " ")
        let assert [name, ..] = string.split(name, ".")
        Ok(name)
      }
      _ -> Error(Nil)
    }
  })
}

fn extract_implements(source: String) -> List(String) {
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
  let assert Ok(entries) = simplifile.read_directory(dir)
  entries
  |> list.filter(fn(f) { string.ends_with(f, ".md") && f != "index.md" })
  |> list.filter_map(fn(f) {
    let assert Ok(src) = simplifile.read(dir <> "/" <> f)
    src
    |> string.split("\n")
    |> list.find_map(fn(line) {
      case line {
        "x-spec-id: " <> rest -> Ok(string.trim(rest))
        _ -> Error(Nil)
      }
    })
  })
}

fn collect_reaction_ids(dir: String) -> List(String) {
  let assert Ok(entries) = simplifile.read_directory(dir)
  entries
  |> list.filter(fn(f) { string.ends_with(f, ".md") && f != "index.md" })
  |> list.flat_map(fn(f) {
    let assert Ok(src) = simplifile.read(dir <> "/" <> f)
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
  })
}

fn walk_gleam_files(dir: String) -> List(String) {
  let assert Ok(entries) = simplifile.read_directory(dir)
  entries
  |> list.sort(string.compare)
  |> list.flat_map(fn(name) {
    let full = dir <> "/" <> name
    case simplifile.is_directory(full) {
      Ok(True) -> walk_gleam_files(full)
      _ ->
        case string.ends_with(name, ".gleam") {
          True -> [full]
          False -> []
        }
    }
  })
}
