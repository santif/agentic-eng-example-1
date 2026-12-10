//// Ordering HTTP route handlers enforcing unified refusal evaluation priority.
//// @implements UC-001, UC-003, UC-009, UC-010, UC-011, UC-012, UC-013, FR-GEN-001, FR-GEN-002, ADR-0005

import gleam/dict
import gleam/option.{None, Some}
import httpkit/request.{type Request, Get, Post, Put}
import httpkit/response.{type Response}
import httpkit/router.{type Route, Route}
import ordering/application/ports.{type OrderingDeps, PlaceOrderInput}
import ordering/application/use_cases
import ordering/presentation/http/dto
import workflow/command.{Refusal, Unavailable}

pub fn routes(deps: OrderingDeps) -> List(Route) {
  [
    Route(method: Post, pattern: "/ordering/orders", handler: fn(req, _) {
      handle_place_order(deps, req)
    }),
    Route(
      method: Get,
      pattern: "/ordering/orders/{order_number}",
      handler: fn(req, params) {
        let assert Ok(onum) = dict.get(params, "order_number")
        handle_track_order(deps, req, onum)
      },
    ),
    Route(
      method: Put,
      pattern: "/ordering/orders/{order_number}/cancellation",
      handler: fn(req, params) {
        let assert Ok(onum) = dict.get(params, "order_number")
        handle_cancel_order(deps, req, onum)
      },
    ),
    Route(
      method: Post,
      pattern: "/ordering/orders/{order_number}/line-refunds",
      handler: fn(req, params) {
        let assert Ok(onum) = dict.get(params, "order_number")
        handle_request_line_refund(deps, req, onum)
      },
    ),
    Route(method: Post, pattern: "/ordering/products", handler: fn(req, _) {
      handle_add_product(deps, req)
    }),
    Route(
      method: Put,
      pattern: "/ordering/products/{code}/price",
      handler: fn(req, params) {
        let assert Ok(code) = dict.get(params, "code")
        handle_set_product_price(deps, req, code)
      },
    ),
    Route(
      method: Put,
      pattern: "/ordering/products/{code}/offer-status",
      handler: fn(req, params) {
        let assert Ok(code) = dict.get(params, "code")
        handle_change_offer_status(deps, req, code)
      },
    ),
  ]
}

fn handle_place_order(deps: OrderingDeps, req: Request) -> Response {
  case
    request.non_blank_header(req, "x-customer-id"),
    request.non_blank_header(req, "x-customer-email")
  {
    Some(customer_id), Some(customer_email) ->
      case request.non_blank_header(req, "idempotency-key") {
        None -> response.refusal(400, "request-identifier-blank")
        Some(request_id) ->
          case request.is_json_content_type(req) {
            False -> response.refusal(415, "unsupported-media-type")
            True ->
              case dto.decode_place_order_body(req.body) {
                Error(_) -> response.refusal(400, "request-unreadable")
                Ok(body) ->
                  case
                    use_cases.place_order(
                      deps,
                      PlaceOrderInput(
                        customer_id:,
                        customer_email:,
                        request_id:,
                        delivery_date: body.delivery_date,
                        delivery_address: body.delivery_address,
                        delivery_note: body.delivery_note,
                        lines: body.lines,
                      ),
                    )
                  {
                    Ok(ord) -> response.json(201, dto.encode_placed_order(ord))
                    Error(err) -> dto.place_failure_response(err)
                  }
              }
          }
      }
    _, _ -> response.refusal(401, "requester-not-identified")
  }
}

fn handle_track_order(
  deps: OrderingDeps,
  req: Request,
  order_number: String,
) -> Response {
  case request.non_blank_header(req, "x-customer-id") {
    None -> response.refusal(401, "requester-not-identified")
    Some(customer_id) ->
      case use_cases.track_order(deps, customer_id, order_number) {
        Ok(ports.Tracked(ord, now)) ->
          response.json(200, dto.encode_order_view(ord, now))
        Error(Refusal(ports.TrackOrderNotFound)) ->
          response.refusal(404, "order-not-found")
        Error(Unavailable(_)) -> response.refusal(503, "ordering-unavailable")
      }
  }
}

fn handle_cancel_order(
  deps: OrderingDeps,
  req: Request,
  order_number: String,
) -> Response {
  case request.non_blank_header(req, "x-customer-id") {
    None -> response.refusal(401, "requester-not-identified")
    Some(customer_id) ->
      case request.non_blank_header(req, "idempotency-key") {
        None -> response.refusal(400, "request-identifier-blank")
        Some(request_id) ->
          case
            use_cases.cancel_order(deps, customer_id, request_id, order_number)
          {
            Ok(#(onum, reason)) ->
              response.json(200, dto.encode_cancellation(onum, reason))
            Error(err) -> dto.cancel_failure_response(err)
          }
      }
  }
}

fn handle_request_line_refund(
  deps: OrderingDeps,
  req: Request,
  order_number: String,
) -> Response {
  case request.non_blank_header(req, "x-customer-id") {
    None -> response.refusal(401, "requester-not-identified")
    Some(customer_id) ->
      case request.non_blank_header(req, "idempotency-key") {
        None -> response.refusal(400, "request-identifier-blank")
        Some(request_id) ->
          case request.is_json_content_type(req) {
            False -> response.refusal(415, "unsupported-media-type")
            True ->
              case dto.decode_line_refund_body(req.body) {
                Error(_) -> response.refusal(400, "request-unreadable")
                Ok(body) ->
                  case
                    use_cases.request_line_refund(
                      deps,
                      customer_id,
                      request_id,
                      order_number,
                      body.product_code,
                      body.reason,
                    )
                  {
                    Ok(refund) -> response.json(201, dto.encode_refund(refund))
                    Error(err) -> dto.refund_failure_response(err)
                  }
              }
          }
      }
  }
}

fn handle_add_product(deps: OrderingDeps, req: Request) -> Response {
  case request.non_blank_header(req, "x-merchandiser-id") {
    None -> response.refusal(401, "requester-not-identified")
    Some(merchandiser_id) ->
      case request.non_blank_header(req, "idempotency-key") {
        None -> response.refusal(400, "request-identifier-blank")
        Some(request_id) ->
          case request.is_json_content_type(req) {
            False -> response.refusal(415, "unsupported-media-type")
            True ->
              case dto.decode_add_product_body(req.body) {
                Error(_) -> response.refusal(400, "request-unreadable")
                Ok(body) ->
                  case
                    use_cases.add_product(
                      deps,
                      merchandiser_id,
                      request_id,
                      body.code,
                      body.name,
                      body.selling_method,
                      body.price_cents,
                    )
                  {
                    Ok(code) ->
                      response.json(201, dto.encode_product_confirmation(code))
                    Error(err) -> dto.catalogue_failure_response(err)
                  }
              }
          }
      }
  }
}

fn handle_set_product_price(
  deps: OrderingDeps,
  req: Request,
  code: String,
) -> Response {
  case request.non_blank_header(req, "x-merchandiser-id") {
    None -> response.refusal(401, "requester-not-identified")
    Some(merchandiser_id) ->
      case request.non_blank_header(req, "idempotency-key") {
        None -> response.refusal(400, "request-identifier-blank")
        Some(request_id) ->
          case request.is_json_content_type(req) {
            False -> response.refusal(415, "unsupported-media-type")
            True ->
              case dto.decode_price_body(req.body) {
                Error(_) -> response.refusal(400, "request-unreadable")
                Ok(price_cents) ->
                  case
                    use_cases.set_product_price(
                      deps,
                      merchandiser_id,
                      request_id,
                      code,
                      price_cents,
                    )
                  {
                    Ok(c) ->
                      response.json(200, dto.encode_product_confirmation(c))
                    Error(err) -> dto.catalogue_failure_response(err)
                  }
              }
          }
      }
  }
}

fn handle_change_offer_status(
  deps: OrderingDeps,
  req: Request,
  code: String,
) -> Response {
  case request.non_blank_header(req, "x-merchandiser-id") {
    None -> response.refusal(401, "requester-not-identified")
    Some(merchandiser_id) ->
      case request.non_blank_header(req, "idempotency-key") {
        None -> response.refusal(400, "request-identifier-blank")
        Some(request_id) ->
          case request.is_json_content_type(req) {
            False -> response.refusal(415, "unsupported-media-type")
            True ->
              case dto.decode_offer_status_body(req.body) {
                Error(_) -> response.refusal(400, "request-unreadable")
                Ok(offer_status) ->
                  case
                    use_cases.change_offer_status(
                      deps,
                      merchandiser_id,
                      request_id,
                      code,
                      offer_status,
                    )
                  {
                    Ok(c) ->
                      response.json(200, dto.encode_product_confirmation(c))
                    Error(err) -> dto.catalogue_failure_response(err)
                  }
              }
          }
      }
  }
}
