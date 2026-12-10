//// Static layer and bounded-context import boundary enforcement.

import gleam/list
import gleam/string
import simplifile

pub type LayerConfig {
  LayerConfig(src_dir: String, root_module: String, contexts: List(String))
}

/// Scans every `.gleam` file under `config.src_dir` and returns all boundary violations.
pub fn check_boundaries(config: LayerConfig) -> Result(List(String), String) {
  case walk_gleam_files(config.src_dir) {
    Error(e) -> Error(e)
    Ok(files) -> {
      let prefix_len = string.length(config.src_dir) + 1
      let violations =
        list.flat_map(files, fn(path) {
          let module =
            path |> string.drop_start(prefix_len) |> string.drop_end(6)
          case simplifile.read(path) {
            Error(_) -> [path <> ": failed to read source"]
            Ok(source) ->
              extract_imports(source)
              |> list.filter(fn(imported) { !allowed(config, module, imported) })
              |> list.map(fn(imported) {
                module <> " must not import " <> imported
              })
          }
        })
      Ok(violations)
    }
  }
}

fn allowed(config: LayerConfig, module: String, imported: String) -> Bool {
  let within = fn(prefix) { string.starts_with(imported, prefix <> "/") }
  let is_stdlib_pure =
    string.starts_with(imported, "gleam/") && imported != "gleam/json"
  let is_time_pure =
    imported == "timekit/timestamp" || imported == "timekit/calendar"
  let is_time_any = string.starts_with(imported, "timekit/")
  let is_text = string.starts_with(imported, "textkit/")
  let is_workflow = string.starts_with(imported, "workflow/")
  let is_memstore = string.starts_with(imported, "memstore/")
  let is_httpkit = string.starts_with(imported, "httpkit/")
  let other_context = fn(ctx) {
    let assert [first, ..] = string.split(imported, "/")
    first != ctx && list.contains(config.contexts, first)
  }

  case string.split(module, "/") {
    [root] if root == config.root_module -> True
    [root, ..] if root == config.root_module -> !other_context("")
    [ctx] -> list.contains(config.contexts, ctx) && !other_context(ctx)
    [ctx, "domain", ..] ->
      list.contains(config.contexts, ctx)
      && {
        is_stdlib_pure
        || is_time_pure
        || is_text
        || imported == "workflow/validation"
        || within(ctx <> "/domain")
      }
    [ctx, "application", ..] ->
      list.contains(config.contexts, ctx)
      && {
        is_stdlib_pure
        || is_time_any
        || is_text
        || is_workflow
        || within(ctx <> "/domain")
        || within(ctx <> "/application")
      }
    [ctx, "infra", ..] ->
      list.contains(config.contexts, ctx)
      && !other_context(ctx)
      && !within(ctx <> "/presentation")
      && !is_httpkit
      && imported != ctx
    [ctx, "presentation", ..] ->
      list.contains(config.contexts, ctx)
      && !other_context(ctx)
      && !within(ctx <> "/infra")
      && !is_memstore
      && !string.starts_with(imported, config.root_module <> "/")
      && imported != config.root_module
      && imported != ctx
    _ -> False
  }
}

pub fn extract_imports(source: String) -> List(String) {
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

pub fn walk_gleam_files(dir: String) -> Result(List(String), String) {
  case simplifile.read_directory(dir) {
    Error(_) -> Error("failed to read directory: " <> dir)
    Ok(entries) -> {
      let sorted = list.sort(entries, string.compare)
      list.try_fold(sorted, [], fn(acc, name) {
        let full = dir <> "/" <> name
        case simplifile.is_directory(full) {
          Ok(True) ->
            case walk_gleam_files(full) {
              Ok(sub) -> Ok(list.append(acc, sub))
              Error(e) -> Error(e)
            }
          _ ->
            case string.ends_with(name, ".gleam") {
              True -> Ok(list.append(acc, [full]))
              False -> Ok(acc)
            }
        }
      })
    }
  }
}
