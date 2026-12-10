//// Pure in-memory HTTP request representation and header utilities.

import gleam/list
import gleam/option.{type Option, None, Some}
import gleam/string

pub type Method {
  Get
  Post
  Put
  Patch
  Delete
}

pub type Request {
  Request(
    method: Method,
    path: String,
    headers: List(#(String, String)),
    body: String,
  )
}

pub fn method_to_string(method: Method) -> String {
  case method {
    Get -> "GET"
    Post -> "POST"
    Put -> "PUT"
    Patch -> "PATCH"
    Delete -> "DELETE"
  }
}

/// Case-insensitive header lookup.
pub fn header(req: Request, name: String) -> Option(String) {
  let target = string.lowercase(name)
  case list.find(req.headers, fn(pair) { string.lowercase(pair.0) == target }) {
    Ok(#(_, val)) -> Some(val)
    Error(Nil) -> None
  }
}

/// Returns `Some(trimmed)` when header exists and is non-blank after trimming whitespace.
pub fn non_blank_header(req: Request, name: String) -> Option(String) {
  case header(req, name) {
    None -> None
    Some(val) -> {
      let trimmed = string.trim(val)
      case string.is_empty(trimmed) {
        True -> None
        False -> Some(trimmed)
      }
    }
  }
}

/// Returns `True` when `Content-Type` has media type `application/json` (ignoring parameters).
pub fn is_json_content_type(req: Request) -> Bool {
  case header(req, "content-type") {
    None -> False
    Some(raw) -> {
      let media_type =
        raw
        |> string.split(";")
        |> list.first
        |> fn(r) {
          case r {
            Ok(s) -> string.trim(string.lowercase(s))
            Error(Nil) -> ""
          }
        }
      media_type == "application/json"
    }
  }
}
