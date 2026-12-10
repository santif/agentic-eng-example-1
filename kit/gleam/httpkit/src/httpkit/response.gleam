//// Pure in-memory HTTP response representation and uniform JSON refusal builders.

import gleam/json.{type Json}

pub type Response {
  Response(status: Int, headers: List(#(String, String)), body: String)
}

pub fn json(status: Int, payload: Json) -> Response {
  Response(
    status:,
    headers: [#("content-type", "application/json")],
    body: json.to_string(payload),
  )
}

pub fn raw_json(status: Int, body: String) -> Response {
  Response(status:, headers: [#("content-type", "application/json")], body:)
}

pub fn refusal(status: Int, code: String) -> Response {
  json(status, json.object([#("refusal", json.string(code))]))
}

pub fn refusal_with_fields(
  status: Int,
  code: String,
  extra_fields: List(#(String, Json)),
) -> Response {
  json(status, json.object([#("refusal", json.string(code)), ..extra_fields]))
}

pub fn with_header(resp: Response, name: String, value: String) -> Response {
  Response(..resp, headers: [#(name, value), ..resp.headers])
}
