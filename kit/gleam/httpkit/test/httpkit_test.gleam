import gleam/dict
import gleam/json
import gleam/option.{None, Some}
import gleeunit
import httpkit/request.{Get, Post, Request}
import httpkit/response
import httpkit/router.{Route}

pub fn main() -> Nil {
  gleeunit.main()
}

pub fn request_headers_and_media_type_test() {
  let req =
    Request(
      method: Post,
      path: "/alpha/items/42",
      headers: [
        #("Content-Type", "application/json; charset=utf-8"),
        #("X-Actor-Id", "  actor-1  "),
        #("X-Blank", "   "),
      ],
      body: "{}",
    )
  assert request.is_json_content_type(req)
  assert request.non_blank_header(req, "x-actor-id") == Some("actor-1")
  assert request.non_blank_header(req, "x-blank") == None
  assert request.non_blank_header(req, "missing") == None
}

pub fn router_dispatches_params_404_and_405_test() {
  let routes = [
    Route(method: Get, pattern: "/alpha/items/{id}", handler: fn(_, params) {
      let assert Ok(id) = dict.get(params, "id")
      response.json(200, json.object([#("id", json.string(id))]))
    }),
  ]

  let ok_resp =
    router.dispatch(
      routes,
      Request(method: Get, path: "/alpha/items/A-1", headers: [], body: ""),
    )
  assert ok_resp.status == 200
  assert ok_resp.body == "{\"id\":\"A-1\"}"

  let mna_resp =
    router.dispatch(
      routes,
      Request(method: Post, path: "/alpha/items/A-1", headers: [], body: ""),
    )
  assert mna_resp.status == 405
  assert mna_resp.body == "{\"refusal\":\"method-not-allowed\"}"

  let nf_resp =
    router.dispatch(
      routes,
      Request(method: Get, path: "/alpha/unknown", headers: [], body: ""),
    )
  assert nf_resp.status == 404
  assert nf_resp.body == "{\"refusal\":\"route-not-found\"}"
}
