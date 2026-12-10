//// Shipping HTTP presentation layer (UC-005..UC-008).
//// @implements UC-005, UC-006, UC-007, UC-008, FR-SHP-002, FR-SHP-003, FR-SHP-004, FR-SHP-005, FR-SHP-006, FR-GEN-001, ADR-0004, ADR-0005

import gleam/dict
import gleam/dynamic/decode
import gleam/json.{type Json}
import gleam/list
import gleam/option.{type Option, None, Some}
import httpkit/request.{type Request, Get, Put}
import httpkit/response.{type Response}
import httpkit/router.{type Route, Route}
import shipping/application/ports.{type ShippingDeps}
import shipping/application/use_cases.{PickFailed, PickRequestConflict}
import shipping/domain/shipment.{
  type PickLineInput, type PickingProblem, type PickingViolation, type Quantity,
  type Shipment, DeliveryOutcomeConflict, DeliveryOutcomeUnknown,
  DeliveryShipmentNotFound, DeliveryTimestampMissing,
  DeliveryTimestampOutOfBounds, DispatchConflict, DispatchShipmentNotFound,
  FailureReasonUnknown, Grams, HandoverTimestampOutOfBounds, LineNotCovered,
  LineNotOnShipment, LineRepeated, NotTheDispatchingCarrier,
  OrderCutOffNotReached, PickLineInput, PickShipmentNotFound, PickingConflict,
  PickingResultInvalid, PickingResultUnreadable, PieceCountOutOfBounds,
  PieceCountRequired, Pieces, ProductCodeBlank, ShipmentCancelled,
  ShipmentNotAwaitingPicking, ShipmentNotDispatched, ShipmentNotPicked,
  TrackingNumberMalformed, TrackingNumberTaken, WeightOutOfBounds,
  WeightRequired,
}
import timekit/calendar
import timekit/timestamp.{type Timestamp}
import workflow/command.{Refusal, Unavailable} as workflow_command

pub fn routes(deps: ShippingDeps) -> List(Route) {
  [
    Route(method: Get, pattern: "/shipping/picking-list", handler: fn(req, _) {
      handle_picking_list(deps, req)
    }),
    Route(
      method: Put,
      pattern: "/shipping/shipments/{order_number}/picking-result",
      handler: fn(req, params) {
        let assert Ok(onum) = dict.get(params, "order_number")
        handle_pick(deps, req, onum)
      },
    ),
    Route(
      method: Put,
      pattern: "/shipping/shipments/{order_number}/dispatch",
      handler: fn(req, params) {
        let assert Ok(onum) = dict.get(params, "order_number")
        handle_dispatch(deps, req, onum)
      },
    ),
    Route(
      method: Put,
      pattern: "/shipping/shipments/{order_number}/delivery-outcome",
      handler: fn(req, params) {
        let assert Ok(onum) = dict.get(params, "order_number")
        handle_delivery_outcome(deps, req, onum)
      },
    ),
  ]
}

fn handle_picking_list(deps: ShippingDeps, req: Request) -> Response {
  case request.non_blank_header(req, "x-picker-id") {
    None -> response.refusal(401, "requester-not-identified")
    Some(_) ->
      case use_cases.view_picking_list(deps) {
        Ok(list_items) -> response.json(200, encode_picking_list(list_items))
        Error(_) -> response.refusal(503, "shipping-unavailable")
      }
  }
}

fn handle_pick(
  deps: ShippingDeps,
  req: Request,
  order_number: String,
) -> Response {
  case request.non_blank_header(req, "x-picker-id") {
    None -> response.refusal(401, "requester-not-identified")
    Some(picker_id) ->
      case request.non_blank_header(req, "idempotency-key") {
        None -> response.refusal(400, "request-identifier-blank")
        Some(request_id) ->
          case request.is_json_content_type(req) {
            False -> response.refusal(415, "unsupported-media-type")
            True ->
              case decode_picking_result_body(req.body) {
                Error(_) -> response.refusal(400, "request-unreadable")
                Ok(lines) ->
                  case
                    use_cases.pick_shipment(
                      deps,
                      picker_id,
                      request_id,
                      order_number,
                      lines,
                    )
                  {
                    Ok(stage_str) ->
                      response.json(
                        200,
                        json.object([
                          #("order_number", json.string(order_number)),
                          #("shipment_stage", json.string(stage_str)),
                        ]),
                      )
                    Error(err) -> pick_failure_response(err)
                  }
              }
          }
      }
  }
}

fn handle_dispatch(
  deps: ShippingDeps,
  req: Request,
  order_number: String,
) -> Response {
  case request.non_blank_header(req, "x-carrier-id") {
    None -> response.refusal(401, "requester-not-identified")
    Some(carrier_id) ->
      case request.is_json_content_type(req) {
        False -> response.refusal(415, "unsupported-media-type")
        True ->
          case decode_dispatch_body(req.body) {
            Error(_) -> response.refusal(400, "request-unreadable")
            Ok(#(tracking_number, handed_over_at)) ->
              case
                use_cases.dispatch_shipment(
                  deps,
                  carrier_id,
                  order_number,
                  tracking_number,
                  handed_over_at,
                )
              {
                Ok(#(cid, tn, ho)) ->
                  response.json(
                    200,
                    json.object([
                      #("order_number", json.string(order_number)),
                      #("carrier_id", json.string(cid)),
                      #("tracking_number", json.string(tn)),
                      #(
                        "handed_over_at",
                        json.string(timestamp.to_rfc3339_utc(ho)),
                      ),
                    ]),
                  )
                Error(Unavailable(_)) ->
                  response.refusal(503, "shipping-unavailable")
                Error(Refusal(TrackingNumberMalformed)) ->
                  response.refusal(422, "tracking-number-malformed")
                Error(Refusal(DispatchShipmentNotFound)) ->
                  response.refusal(404, "shipment-not-found")
                Error(Refusal(DispatchConflict)) ->
                  response.refusal(409, "dispatch-conflict")
                Error(Refusal(ShipmentCancelled)) ->
                  response.refusal(409, "shipment-cancelled")
                Error(Refusal(ShipmentNotPicked(st))) ->
                  response.refusal_with_fields(409, "shipment-not-picked", [
                    #("shipment_stage", json.string(st)),
                  ])
                Error(Refusal(HandoverTimestampOutOfBounds(earliest, latest))) ->
                  response.refusal_with_fields(
                    422,
                    "handover-timestamp-out-of-bounds",
                    [
                      #(
                        "earliest",
                        json.string(timestamp.to_rfc3339_utc(earliest)),
                      ),
                      #("latest", json.string(timestamp.to_rfc3339_utc(latest))),
                    ],
                  )
                Error(Refusal(TrackingNumberTaken)) ->
                  response.refusal(409, "tracking-number-taken")
              }
          }
      }
  }
}

fn handle_delivery_outcome(
  deps: ShippingDeps,
  req: Request,
  order_number: String,
) -> Response {
  case request.non_blank_header(req, "x-carrier-id") {
    None -> response.refusal(401, "requester-not-identified")
    Some(carrier_id) ->
      case request.is_json_content_type(req) {
        False -> response.refusal(415, "unsupported-media-type")
        True ->
          case decode_delivery_outcome_body(req.body) {
            Error(_) -> response.refusal(400, "request-unreadable")
            Ok(#(outcome_raw, delivered_at_opt, failure_reason_opt)) ->
              case
                use_cases.report_delivery_outcome(
                  deps,
                  carrier_id,
                  order_number,
                  outcome_raw,
                  delivered_at_opt,
                  failure_reason_opt,
                )
              {
                Ok(stage_str) ->
                  response.json(
                    200,
                    json.object([
                      #("order_number", json.string(order_number)),
                      #("shipment_stage", json.string(stage_str)),
                    ]),
                  )
                Error(Unavailable(_)) ->
                  response.refusal(503, "shipping-unavailable")
                Error(Refusal(DeliveryOutcomeUnknown)) ->
                  response.refusal(422, "delivery-outcome-unknown")
                Error(Refusal(DeliveryTimestampMissing)) ->
                  response.refusal(422, "delivery-timestamp-missing")
                Error(Refusal(FailureReasonUnknown)) ->
                  response.refusal(422, "failure-reason-unknown")
                Error(Refusal(DeliveryShipmentNotFound)) ->
                  response.refusal(404, "shipment-not-found")
                Error(Refusal(NotTheDispatchingCarrier)) ->
                  response.refusal(403, "not-the-dispatching-carrier")
                Error(Refusal(DeliveryOutcomeConflict)) ->
                  response.refusal(409, "delivery-outcome-conflict")
                Error(Refusal(ShipmentNotDispatched(st))) ->
                  response.refusal_with_fields(409, "shipment-not-dispatched", [
                    #("shipment_stage", json.string(st)),
                  ])
                Error(Refusal(DeliveryTimestampOutOfBounds(earliest, latest))) ->
                  response.refusal_with_fields(
                    422,
                    "delivery-timestamp-out-of-bounds",
                    [
                      #(
                        "earliest",
                        json.string(timestamp.to_rfc3339_utc(earliest)),
                      ),
                      #("latest", json.string(timestamp.to_rfc3339_utc(latest))),
                    ],
                  )
              }
          }
      }
  }
}

pub fn decode_picking_result_body(
  body: String,
) -> Result(List(PickLineInput), String) {
  let qty_decoder =
    decode.one_of(
      {
        use g <- decode.field("grams", decode.int)
        decode.success(Grams(g))
      },
      [
        {
          use p <- decode.field("pieces", decode.int)
          decode.success(Pieces(p))
        },
      ],
    )
  let line_decoder = {
    use product_code <- decode.field("product_code", decode.string)
    use picked_quantity <- decode.field("picked_quantity", qty_decoder)
    decode.success(PickLineInput(product_code:, picked_quantity:))
  }
  let root = {
    use lines <- decode.field("lines", decode.list(line_decoder))
    decode.success(lines)
  }
  case json.parse(body, root) {
    Ok(lines) -> Ok(lines)
    Error(_) -> Error("request-unreadable")
  }
}

pub fn pick_failure_response(
  err: workflow_command.Failure(use_cases.PickFailureRefusal),
) -> Response {
  case err {
    Unavailable(_) -> response.refusal(503, "shipping-unavailable")
    Refusal(PickRequestConflict) ->
      response.refusal(409, "request-identifier-conflict")
    Refusal(PickFailed(PickingResultUnreadable(probs))) ->
      response.refusal_with_fields(400, "picking-result-unreadable", [
        #("problems", json.array(probs, encode_problem)),
      ])
    Refusal(PickFailed(PickShipmentNotFound)) ->
      response.refusal(404, "shipment-not-found")
    Refusal(PickFailed(PickingConflict)) ->
      response.refusal(409, "picking-conflict")
    Refusal(PickFailed(ShipmentNotAwaitingPicking(st))) ->
      response.refusal_with_fields(409, "shipment-not-awaiting-picking", [
        #("shipment_stage", json.string(st)),
      ])
    Refusal(PickFailed(OrderCutOffNotReached(co))) ->
      response.refusal_with_fields(409, "order-cut-off-not-reached", [
        #("order_cut_off", json.string(timestamp.to_rfc3339_utc(co))),
      ])
    Refusal(PickFailed(PickingResultInvalid(vs))) ->
      response.refusal_with_fields(422, "picking-result-invalid", [
        #("violations", json.array(vs, encode_violation)),
      ])
  }
}

pub fn encode_picking_result_body(lines: List(PickLineInput)) -> Json {
  json.object([
    #(
      "lines",
      json.array(lines, fn(l) {
        json.object([
          #("product_code", json.string(l.product_code)),
          #("picked_quantity", encode_quantity(l.picked_quantity)),
        ])
      }),
    ),
  ])
}

pub fn decode_dispatch_body(
  body: String,
) -> Result(#(String, Timestamp), String) {
  let d = {
    use tn <- decode.field("tracking_number", decode.string)
    use ho_str <- decode.field("handed_over_at", decode.string)
    decode.success(#(tn, ho_str))
  }
  case json.parse(body, d) {
    Error(_) -> Error("request-unreadable")
    Ok(#(tn, ho_str)) ->
      case timestamp.parse(ho_str) {
        Ok(ts) -> Ok(#(tn, ts))
        Error(_) -> Error("request-unreadable")
      }
  }
}

pub fn decode_delivery_outcome_body(
  body: String,
) -> Result(#(String, Option(Timestamp), Option(String)), String) {
  let d = {
    use outcome <- decode.field("outcome", decode.string)
    use delivered_str <- decode.optional_field(
      "delivered_at",
      None,
      decode.optional(decode.string),
    )
    use failure_reason <- decode.optional_field(
      "failure_reason",
      None,
      decode.optional(decode.string),
    )
    decode.success(#(outcome, delivered_str, failure_reason))
  }
  case json.parse(body, d) {
    Error(_) -> Error("request-unreadable")
    Ok(#(outcome, None, failure_reason)) -> Ok(#(outcome, None, failure_reason))
    Ok(#(outcome, Some(ts_str), failure_reason)) ->
      case timestamp.parse(ts_str) {
        Ok(ts) -> Ok(#(outcome, Some(ts), failure_reason))
        Error(_) -> Error("request-unreadable")
      }
  }
}

pub fn encode_picking_list(shipments: List(Shipment)) -> Json {
  json.object([
    #(
      "shipments",
      json.array(shipments, fn(s) {
        let note_field = case s.delivery_note {
          Some(n) -> [#("delivery_note", json.string(n))]
          None -> []
        }
        json.object(
          list.flatten([
            [
              #("order_number", json.string(s.order_number)),
              #("delivery_date", json.string(calendar.to_iso(s.delivery_date))),
            ],
            note_field,
            [
              #(
                "lines",
                json.array(s.lines, fn(l) {
                  let upper_json = case shipment.upper_weight_limit_grams(l) {
                    Some(u) -> json.int(u)
                    None -> json.null()
                  }
                  json.object([
                    #("product_code", json.string(l.product_code)),
                    #("product_name", json.string(l.product_name)),
                    #(
                      "requested_quantity",
                      encode_quantity(l.requested_quantity),
                    ),
                    #("upper_weight_limit_grams", upper_json),
                  ])
                }),
              ),
            ],
          ]),
        )
      }),
    ),
  ])
}

fn encode_quantity(q: Quantity) -> Json {
  case q {
    Grams(g) -> json.object([#("grams", json.int(g))])
    Pieces(p) -> json.object([#("pieces", json.int(p))])
  }
}

fn encode_problem(p: PickingProblem) -> Json {
  case p {
    ProductCodeBlank(pos) ->
      json.object([
        #("problem", json.string("product-code-blank")),
        #("line_position", json.int(pos)),
      ])
  }
}

fn encode_violation(v: PickingViolation) -> Json {
  case v {
    LineNotCovered(code) ->
      json.object([
        #("violation", json.string("line-not-covered")),
        #("product_code", json.string(code)),
      ])
    LineRepeated(code) ->
      json.object([
        #("violation", json.string("line-repeated")),
        #("product_code", json.string(code)),
      ])
    LineNotOnShipment(code) ->
      json.object([
        #("violation", json.string("line-not-on-shipment")),
        #("product_code", json.string(code)),
      ])
    WeightOutOfBounds(code, upper) ->
      json.object([
        #("violation", json.string("weight-out-of-bounds")),
        #("product_code", json.string(code)),
        #("upper_weight_limit_grams", json.int(upper)),
      ])
    WeightRequired(code, upper) ->
      json.object([
        #("violation", json.string("weight-required")),
        #("product_code", json.string(code)),
        #("upper_weight_limit_grams", json.int(upper)),
      ])
    PieceCountOutOfBounds(code, req) ->
      json.object([
        #("violation", json.string("piece-count-out-of-bounds")),
        #("product_code", json.string(code)),
        #("requested_pieces", json.int(req)),
      ])
    PieceCountRequired(code, req) ->
      json.object([
        #("violation", json.string("piece-count-required")),
        #("product_code", json.string(code)),
        #("requested_pieces", json.int(req)),
      ])
  }
}
