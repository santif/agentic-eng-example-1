//// Dev-only operations controller for adjustable clock control, deterministic settlement,
//// and graceful stop (`{"stopped": true}`). Mirrors `bins/ops` in `services/`.

import gleam/dynamic/decode
import gleam/json
import httpkit/request.{type Request, Get, Post, Put}
import httpkit/response.{type Response}
import httpkit/router.{type Route, Route}
import shop.{type Shop}
import timekit/timestamp

pub fn routes(site: Shop) -> List(Route) {
  [
    Route(method: Get, pattern: "/ops/clock", handler: fn(_, _) {
      response.json(
        200,
        json.object([
          #("now", json.string(timestamp.to_rfc3339_utc(shop.now(site)))),
        ]),
      )
    }),
    Route(method: Put, pattern: "/ops/clock", handler: fn(req, _) {
      let d = {
        use now_str <- decode.field("now", decode.string)
        decode.success(now_str)
      }
      case json.parse(req.body, d) {
        Error(_) -> response.refusal(400, "request-unreadable")
        Ok(now_str) ->
          case timestamp.parse(now_str) {
            Error(_) -> response.refusal(400, "request-unreadable")
            Ok(ts) -> {
              shop.set_clock(site, ts)
              response.json(
                200,
                json.object([
                  #("now", json.string(timestamp.to_rfc3339_utc(ts))),
                ]),
              )
            }
          }
      }
    }),
    Route(method: Post, pattern: "/ops/clock/advance", handler: fn(req, _) {
      let d = {
        use secs <- decode.field("seconds", decode.int)
        decode.success(secs)
      }
      case json.parse(req.body, d) {
        Error(_) -> response.refusal(400, "request-unreadable")
        Ok(secs) -> {
          let next = shop.advance_seconds(site, secs)
          response.json(
            200,
            json.object([
              #("now", json.string(timestamp.to_rfc3339_utc(next))),
            ]),
          )
        }
      }
    }),
    Route(method: Post, pattern: "/ops/settle", handler: fn(_, _) {
      case shop.settle(site) {
        Ok(Nil) ->
          response.json(200, json.object([#("settled", json.bool(True))]))
        Error(reason) ->
          response.json(500, json.object([#("error", json.string(reason))]))
      }
    }),
    Route(method: Post, pattern: "/ops/scheduled", handler: fn(_, _) {
      case shop.run_scheduled(site) {
        Ok(Nil) -> response.json(200, json.object([#("ran", json.bool(True))]))
        Error(reason) ->
          response.json(500, json.object([#("error", json.string(reason))]))
      }
    }),
    Route(method: Post, pattern: "/ops/stop", handler: fn(_, _) {
      shop.stop(site)
      response.json(200, json.object([#("stopped", json.bool(True))]))
    }),
  ]
}

pub fn handle(site: Shop, req: Request) -> Response {
  router.dispatch(routes(site), req)
}
