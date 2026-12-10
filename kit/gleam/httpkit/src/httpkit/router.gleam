//// Pure in-memory HTTP path pattern router with 404/405 handling.

import gleam/dict.{type Dict}
import gleam/list
import gleam/string
import httpkit/request.{type Method, type Request}
import httpkit/response.{type Response}

pub type Route {
  Route(
    method: Method,
    pattern: String,
    handler: fn(Request, Dict(String, String)) -> Response,
  )
}

/// Matches a route pattern like `/alpha/items/{id}` against an incoming request path.
/// Rejects blank path parameter segments.
pub fn match_path(
  pattern: String,
  actual_path: String,
) -> Result(Dict(String, String), Nil) {
  let clean_actual = strip_query(actual_path)
  let pat_segs = split_segments(pattern)
  let act_segs = split_segments(clean_actual)
  do_match(pat_segs, act_segs, dict.new())
}

/// Dispatches `req` against `routes`, returning `405 method-not-allowed` (with `Allow` header)
/// when path matches another method, or `404 route-not-found` when no path matches.
pub fn dispatch(routes: List(Route), req: Request) -> Response {
  let matched_by_path =
    list.filter_map(routes, fn(route) {
      case match_path(route.pattern, req.path) {
        Ok(params) -> Ok(#(route, params))
        Error(Nil) -> Error(Nil)
      }
    })
  case matched_by_path {
    [] -> response.refusal(404, "route-not-found")
    candidates ->
      case
        list.find(candidates, fn(entry) { { entry.0 }.method == req.method })
      {
        Ok(#(route, params)) -> route.handler(req, params)
        Error(Nil) -> {
          let allow =
            candidates
            |> list.map(fn(entry) {
              request.method_to_string({ entry.0 }.method)
            })
            |> list.unique
            |> string.join(", ")
          response.refusal(405, "method-not-allowed")
          |> response.with_header("allow", allow)
        }
      }
  }
}

fn strip_query(path: String) -> String {
  case string.split_once(path, "?") {
    Ok(#(p, _)) -> p
    Error(Nil) -> path
  }
}

fn split_segments(path: String) -> List(String) {
  path
  |> string.trim_start
  |> fn(p) {
    case string.starts_with(p, "/") {
      True -> string.drop_start(p, 1)
      False -> p
    }
  }
  |> string.split("/")
}

fn do_match(
  pat: List(String),
  act: List(String),
  params: Dict(String, String),
) -> Result(Dict(String, String), Nil) {
  case pat, act {
    [], [] -> Ok(params)
    [p, ..pt], [a, ..at] ->
      case string.starts_with(p, "{") && string.ends_with(p, "}") {
        True ->
          case string.is_empty(string.trim(a)) {
            True -> Error(Nil)
            False -> {
              let name = p |> string.drop_start(1) |> string.drop_end(1)
              do_match(pt, at, dict.insert(params, name, a))
            }
          }
        False ->
          case p == a {
            True -> do_match(pt, at, params)
            False -> Error(Nil)
          }
      }
    _, _ -> Error(Nil)
  }
}
