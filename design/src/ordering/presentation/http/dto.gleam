//// Ordering HTTP request decoders, response encoders, and refusal mappers.
//// @implements UC-001, UC-003, UC-009, UC-010, UC-011, UC-012, UC-013, ADR-0004, ADR-0005

import gleam/dynamic/decode
import gleam/json.{type Json}
import gleam/list
import gleam/option.{type Option, None, Some}
import httpkit/response.{type Response}
import ordering/application/use_cases.{
  type CancelFailureRefusal, type CatalogueFailureRefusal,
  type LineRefundFailureRefusal, type PlaceFailureRefusal, CancelFailed,
  CancelRequestConflict, CatalogueFailed, CatalogueRequestConflict,
  LineRefundFailed, LineRefundRequestConflict, PlaceInvalid,
  PlaceRequestConflict,
}
import ordering/domain/catalogue.{
  OfferStatusUnknown, ProductCodeBlank, ProductCodeTaken, ProductNameBlank,
  ProductNotFound, ProductPriceBelowOneCent, SellingMethodUnknown,
}
import ordering/domain/order.{
  type Order, type OrderLineInput, type PlacementViolation, AddressFieldBlank,
  BelowMinimumOrderValue, CancelCutOffReached, CancelOrderNotFound, Delivered,
  DeliveryNoteInvalid, Dispatched, Finalized, LineAlreadyRefunded,
  MeasureMismatch, NoOrderLine, NothingCharged, OrderCutOffReached,
  OrderLineInput, OrderNotDelivered, OrderRequestInvalid, OrderStageTooLate,
  OutsideRefundWindow, PieceCountOutOfBounds, ProductNotOnOffer,
  ProductNotOnOrder, ProductRepeated, RefundOrderNotFound, RefundReasonUnknown,
  Undelivered, WeightOutOfBounds,
}
import ordering/domain/types.{
  type CancellationReason, type DeliveryAddress, type PickedQuantity,
  type RefundRecord, type RequestedQuantity, DeliveryAddress, DeliveryRefund,
  LineRefund, PaymentAuthorized, PaymentCaptured, PaymentClosedAtZero,
  PaymentOpen, PaymentVoided, PickedGrams, PickedPieces, RefundGranted,
  RefundPaid, RequestedGrams, RequestedPieces,
}
import timekit/calendar.{type Date}
import timekit/timestamp.{type Timestamp}
import workflow/command.{type Failure, Refusal, Unavailable}

pub type PlaceOrderBody {
  PlaceOrderBody(
    delivery_date: Date,
    delivery_address: DeliveryAddress,
    delivery_note: Option(String),
    lines: List(OrderLineInput),
  )
}

pub type LineRefundBody {
  LineRefundBody(product_code: String, reason: String)
}

pub type AddProductBody {
  AddProductBody(
    code: String,
    name: String,
    selling_method: String,
    price_cents: Int,
  )
}

pub fn decode_place_order_body(body: String) -> Result(PlaceOrderBody, String) {
  let qty_decoder =
    decode.one_of(
      {
        use g <- decode.field("grams", decode.int)
        decode.success(RequestedGrams(g))
      },
      [
        {
          use p <- decode.field("pieces", decode.int)
          decode.success(RequestedPieces(p))
        },
      ],
    )
  let line_decoder = {
    use product_code <- decode.field("product_code", decode.string)
    use requested_quantity <- decode.field("requested_quantity", qty_decoder)
    decode.success(OrderLineInput(product_code:, requested_quantity:))
  }
  let addr_decoder = {
    use recipient_name <- decode.field("recipient_name", decode.string)
    use street_and_number <- decode.field("street_and_number", decode.string)
    use city <- decode.field("city", decode.string)
    use postcode <- decode.field("postcode", decode.string)
    decode.success(DeliveryAddress(
      recipient_name:,
      street_and_number:,
      city:,
      postcode:,
    ))
  }
  let root_decoder = {
    use date_str <- decode.field("delivery_date", decode.string)
    use delivery_address <- decode.field("delivery_address", addr_decoder)
    use delivery_note <- decode.optional_field(
      "delivery_note",
      None,
      decode.optional(decode.string),
    )
    use lines <- decode.field("lines", decode.list(line_decoder))
    decode.success(#(date_str, delivery_address, delivery_note, lines))
  }
  case json.parse(body, root_decoder) {
    Error(_) -> Error("request-unreadable")
    Ok(#(date_str, delivery_address, delivery_note, lines)) ->
      case calendar.parse(date_str) {
        Error(_) -> Error("request-unreadable")
        Ok(delivery_date) ->
          Ok(PlaceOrderBody(
            delivery_date:,
            delivery_address:,
            delivery_note:,
            lines:,
          ))
      }
  }
}

pub fn encode_place_order_body(body: PlaceOrderBody) -> Json {
  json.object(
    list.flatten([
      [
        #("delivery_date", json.string(calendar.to_iso(body.delivery_date))),
        #("delivery_address", encode_address(body.delivery_address)),
      ],
      opt_str("delivery_note", body.delivery_note),
      [
        #(
          "lines",
          json.array(body.lines, fn(l) {
            json.object([
              #("product_code", json.string(l.product_code)),
              #(
                "requested_quantity",
                encode_requested_quantity(l.requested_quantity),
              ),
            ])
          }),
        ),
      ],
    ]),
  )
}

pub fn decode_line_refund_body(body: String) -> Result(LineRefundBody, String) {
  let d = {
    use product_code <- decode.field("product_code", decode.string)
    use reason <- decode.field("reason", decode.string)
    decode.success(LineRefundBody(product_code:, reason:))
  }
  case json.parse(body, d) {
    Ok(v) -> Ok(v)
    Error(_) -> Error("request-unreadable")
  }
}

pub fn decode_add_product_body(body: String) -> Result(AddProductBody, String) {
  let d = {
    use code <- decode.field("code", decode.string)
    use name <- decode.field("name", decode.string)
    use selling_method <- decode.field("selling_method", decode.string)
    use price_cents <- decode.field("price_cents", decode.int)
    decode.success(AddProductBody(code:, name:, selling_method:, price_cents:))
  }
  case json.parse(body, d) {
    Ok(v) -> Ok(v)
    Error(_) -> Error("request-unreadable")
  }
}

pub fn decode_price_body(body: String) -> Result(Int, String) {
  let d = {
    use price_cents <- decode.field("price_cents", decode.int)
    decode.success(price_cents)
  }
  case json.parse(body, d) {
    Ok(v) -> Ok(v)
    Error(_) -> Error("request-unreadable")
  }
}

pub fn decode_offer_status_body(body: String) -> Result(String, String) {
  let d = {
    use offer_status <- decode.field("offer_status", decode.string)
    decode.success(offer_status)
  }
  case json.parse(body, d) {
    Ok(v) -> Ok(v)
    Error(_) -> Error("request-unreadable")
  }
}

pub fn encode_placed_order(ord: Order) -> Json {
  json.object(
    list.flatten([
      [#("order_number", json.string(ord.order_number))],
      opt_str("delivery_note", ord.delivery_note),
      [
        #(
          "lines",
          json.array(ord.lines, fn(l) {
            json.object([
              #("product_code", json.string(l.product_code)),
              #("product_name", json.string(l.product_name)),
              #(
                "requested_quantity",
                encode_requested_quantity(l.requested_quantity),
              ),
              #("agreed_price_cents", json.int(l.agreed_price_cents)),
              #("estimated_amount_cents", json.int(l.estimated_amount_cents)),
            ])
          }),
        ),
        #("delivery_fee_cents", json.int(ord.delivery_fee_cents)),
        #("estimated_total_cents", json.int(ord.estimated_total_cents)),
        #("maximum_total_cents", json.int(ord.maximum_total_cents)),
        #(
          "order_cut_off",
          json.string(timestamp.to_rfc3339_utc(ord.order_cut_off)),
        ),
      ],
    ]),
  )
}

pub fn encode_cancellation(
  order_number: String,
  reason: CancellationReason,
) -> Json {
  json.object([
    #("order_number", json.string(order_number)),
    #(
      "cancellation_reason",
      json.string(types.cancellation_reason_to_string(reason)),
    ),
    #("charged_cents", json.int(0)),
  ])
}

pub fn encode_refund(r: RefundRecord) -> Json {
  let base = [
    #("reference", json.string(r.reference)),
    #("amount_cents", json.int(r.amount_cents)),
  ]
  let cause_fields = case r.cause {
    DeliveryRefund -> [#("cause", json.string("delivery-refund"))]
    LineRefund(product_code:, reason:) -> [
      #("cause", json.string("line-refund")),
      #("product_code", json.string(product_code)),
      #("reason", json.string(types.refund_reason_to_string(reason))),
    ]
  }
  let stage_str = case r.stage {
    RefundGranted -> "granted"
    RefundPaid(..) -> "paid"
  }
  json.object(
    list.flatten([base, cause_fields, [#("stage", json.string(stage_str))]]),
  )
}

pub fn encode_order_view(ord: Order, now: Timestamp) -> Json {
  let payment_status_str = case ord.payment.status {
    PaymentOpen -> "open"
    PaymentAuthorized -> "authorized"
    PaymentCaptured -> "captured"
    PaymentVoided -> "voided"
    PaymentClosedAtZero -> "closed-at-zero"
  }
  let payment_fields =
    list.flatten([
      [#("status", json.string(payment_status_str))],
      opt_str("latest_decline_reason", ord.payment.latest_decline_reason),
      opt_int("authorized_cents", ord.payment.authorized_cents),
      opt_int("captured_cents", ord.payment.captured_cents),
      opt_int("released_cents", ord.payment.released_cents),
      [#("refunded_cents", json.int(order.refunded_cents(ord)))],
    ])

  let final_total_opt = case ord.stage {
    Finalized(final_total_cents: ft, ..)
    | Dispatched(final_total_cents: ft, ..)
    | Delivered(final_total_cents: ft, ..)
    | Undelivered(final_total_cents: ft, ..) -> Some(ft)
    _ -> None
  }
  let totals_fields =
    list.flatten([
      [
        #("delivery_fee_cents", json.int(ord.delivery_fee_cents)),
        #("estimated_total_cents", json.int(ord.estimated_total_cents)),
        #("maximum_total_cents", json.int(ord.maximum_total_cents)),
      ],
      opt_int("final_total_cents", final_total_opt),
    ])

  let shipment_field = case ord.stage {
    Dispatched(carrier_id:, tracking_number:, ..) -> [
      #(
        "shipment",
        json.object([
          #("carrier_id", json.string(carrier_id)),
          #("tracking_number", json.string(tracking_number)),
        ]),
      ),
    ]
    Delivered(carrier_id:, tracking_number:, delivered_at:, ..) -> [
      #(
        "shipment",
        json.object([
          #("carrier_id", json.string(carrier_id)),
          #("tracking_number", json.string(tracking_number)),
          #("outcome", json.string("delivered")),
          #("delivered_at", json.string(timestamp.to_rfc3339_utc(delivered_at))),
        ]),
      ),
    ]
    Undelivered(carrier_id:, tracking_number:, failure_reason:, ..) -> [
      #(
        "shipment",
        json.object([
          #("carrier_id", json.string(carrier_id)),
          #("tracking_number", json.string(tracking_number)),
          #("outcome", json.string("failed")),
          #(
            "failure_reason",
            json.string(types.failure_reason_to_string(failure_reason)),
          ),
        ]),
      ),
    ]
    _ -> []
  }

  let cancel_reason_field = case ord.stage {
    order.Cancelled(reason:, ..) -> [
      #(
        "cancellation_reason",
        json.string(types.cancellation_reason_to_string(reason)),
      ),
    ]
    _ -> []
  }

  let latest_event_field = case order.latest_event_at(ord) {
    Some(ts) -> [
      #("latest_event_at", json.string(timestamp.to_rfc3339_utc(ts))),
    ]
    None -> []
  }

  let lines_json =
    json.array(ord.lines, fn(l) {
      let base = [
        #("product_code", json.string(l.product_code)),
        #("product_name", json.string(l.product_name)),
        #("requested_quantity", encode_requested_quantity(l.requested_quantity)),
        #("agreed_price_cents", json.int(l.agreed_price_cents)),
        #("estimated_amount_cents", json.int(l.estimated_amount_cents)),
      ]
      let picked_field = case l.picked_quantity {
        Some(pq) -> [#("picked_quantity", encode_picked_quantity(pq))]
        None -> []
      }
      json.object(
        list.flatten([
          base,
          picked_field,
          opt_int("final_amount_cents", l.final_amount_cents),
        ]),
      )
    })

  json.object(
    list.flatten([
      [
        #("order_number", json.string(ord.order_number)),
        #("stage", json.string(order.stage_name(ord.stage))),
      ],
      cancel_reason_field,
      [
        #("delivery_date", json.string(calendar.to_iso(ord.delivery_date))),
        #("delivery_address", encode_address(ord.delivery_address)),
      ],
      opt_str("delivery_note", ord.delivery_note),
      [
        #(
          "order_cut_off",
          json.string(timestamp.to_rfc3339_utc(ord.order_cut_off)),
        ),
        #("can_be_cancelled", json.bool(order.can_be_cancelled(ord, now))),
        #("lines", lines_json),
        #("totals", json.object(totals_fields)),
        #("payment", json.object(payment_fields)),
      ],
      shipment_field,
      [
        #("refunds", json.array(ord.refunds, encode_refund)),
        #(
          "history",
          json.array(ord.history, fn(h) {
            json.object([
              #("event", json.string(h.event)),
              #(
                "occurred_at",
                json.string(timestamp.to_rfc3339_utc(h.occurred_at)),
              ),
            ])
          }),
        ),
      ],
      latest_event_field,
    ]),
  )
}

pub fn encode_product_confirmation(code: String) -> Json {
  json.object([#("product_code", json.string(code))])
}

pub fn place_failure_response(err: Failure(PlaceFailureRefusal)) -> Response {
  case err {
    Unavailable(_) -> response.refusal(503, "ordering-unavailable")
    Refusal(PlaceRequestConflict) ->
      response.refusal(409, "request-identifier-conflict")
    Refusal(PlaceInvalid(OrderRequestInvalid(violations))) ->
      response.refusal_with_fields(422, "order-request-invalid", [
        #("violations", json.array(violations, encode_violation)),
      ])
    Refusal(PlaceInvalid(BelowMinimumOrderValue(est, min))) ->
      response.refusal_with_fields(422, "below-minimum-order-value", [
        #("estimated_merchandise_total_cents", json.int(est)),
        #("minimum_cents", json.int(min)),
      ])
  }
}

pub fn cancel_failure_response(err: Failure(CancelFailureRefusal)) -> Response {
  case err {
    Unavailable(_) -> response.refusal(503, "ordering-unavailable")
    Refusal(CancelRequestConflict) ->
      response.refusal(409, "request-identifier-conflict")
    Refusal(CancelFailed(CancelOrderNotFound)) ->
      response.refusal(404, "order-not-found")
    Refusal(CancelFailed(OrderStageTooLate(stage))) ->
      response.refusal_with_fields(409, "order-stage-too-late", [
        #("order_stage", json.string(stage)),
      ])
    Refusal(CancelFailed(CancelCutOffReached(cut_off))) ->
      response.refusal_with_fields(409, "order-cut-off-reached", [
        #("order_cut_off", json.string(timestamp.to_rfc3339_utc(cut_off))),
      ])
  }
}

pub fn refund_failure_response(
  err: Failure(LineRefundFailureRefusal),
) -> Response {
  case err {
    Unavailable(_) -> response.refusal(503, "ordering-unavailable")
    Refusal(LineRefundRequestConflict) ->
      response.refusal(409, "request-identifier-conflict")
    Refusal(LineRefundFailed(RefundReasonUnknown)) ->
      response.refusal(422, "refund-reason-unknown")
    Refusal(LineRefundFailed(RefundOrderNotFound)) ->
      response.refusal(404, "order-not-found")
    Refusal(LineRefundFailed(OrderNotDelivered(stage))) ->
      response.refusal_with_fields(409, "order-not-delivered", [
        #("order_stage", json.string(stage)),
      ])
    Refusal(LineRefundFailed(OutsideRefundWindow(from:, to:))) ->
      response.refusal_with_fields(409, "outside-refund-window", [
        #(
          "window",
          json.object([
            #("from", json.string(timestamp.to_rfc3339_utc(from))),
            #("to", json.string(timestamp.to_rfc3339_utc(to))),
          ]),
        ),
      ])
    Refusal(LineRefundFailed(ProductNotOnOrder)) ->
      response.refusal(422, "product-not-on-order")
    Refusal(LineRefundFailed(NothingCharged)) ->
      response.refusal(409, "nothing-charged")
    Refusal(LineRefundFailed(LineAlreadyRefunded)) ->
      response.refusal(409, "line-already-refunded")
  }
}

pub fn catalogue_failure_response(
  err: Failure(CatalogueFailureRefusal),
) -> Response {
  case err {
    Unavailable(_) -> response.refusal(503, "ordering-unavailable")
    Refusal(CatalogueRequestConflict) ->
      response.refusal(409, "request-identifier-conflict")
    Refusal(CatalogueFailed(ProductCodeBlank)) ->
      response.refusal(422, "product-code-blank")
    Refusal(CatalogueFailed(ProductNameBlank)) ->
      response.refusal(422, "product-name-blank")
    Refusal(CatalogueFailed(SellingMethodUnknown)) ->
      response.refusal(422, "selling-method-unknown")
    Refusal(CatalogueFailed(ProductPriceBelowOneCent)) ->
      response.refusal(422, "product-price-below-one-cent")
    Refusal(CatalogueFailed(OfferStatusUnknown)) ->
      response.refusal(422, "offer-status-unknown")
    Refusal(CatalogueFailed(ProductCodeTaken)) ->
      response.refusal(409, "product-code-taken")
    Refusal(CatalogueFailed(ProductNotFound)) ->
      response.refusal(404, "product-not-found")
  }
}

fn encode_violation(v: PlacementViolation) -> Json {
  case v {
    NoOrderLine -> json.object([#("violation", json.string("no-order-line"))])
    ProductRepeated(code) ->
      json.object([
        #("violation", json.string("product-repeated")),
        #("product_code", json.string(code)),
      ])
    ProductNotOnOffer(code) ->
      json.object([
        #("violation", json.string("product-not-on-offer")),
        #("product_code", json.string(code)),
      ])
    WeightOutOfBounds(code) ->
      json.object([
        #("violation", json.string("weight-out-of-bounds")),
        #("product_code", json.string(code)),
      ])
    PieceCountOutOfBounds(code) ->
      json.object([
        #("violation", json.string("piece-count-out-of-bounds")),
        #("product_code", json.string(code)),
      ])
    MeasureMismatch(code, method) ->
      json.object([
        #("violation", json.string("measure-mismatch")),
        #("product_code", json.string(code)),
        #("selling_method", json.string(types.selling_method_to_string(method))),
      ])
    AddressFieldBlank(field) ->
      json.object([
        #("violation", json.string("address-field-blank")),
        #("field", json.string(field)),
      ])
    DeliveryNoteInvalid ->
      json.object([
        #("violation", json.string("delivery-note-invalid")),
        #("field", json.string("delivery_note")),
      ])
    OrderCutOffReached(cut_off) ->
      json.object([
        #("violation", json.string("order-cut-off-reached")),
        #("order_cut_off", json.string(timestamp.to_rfc3339_utc(cut_off))),
      ])
  }
}

fn encode_address(addr: DeliveryAddress) -> Json {
  json.object([
    #("recipient_name", json.string(addr.recipient_name)),
    #("street_and_number", json.string(addr.street_and_number)),
    #("city", json.string(addr.city)),
    #("postcode", json.string(addr.postcode)),
  ])
}

fn encode_requested_quantity(q: RequestedQuantity) -> Json {
  case q {
    RequestedGrams(g) -> json.object([#("grams", json.int(g))])
    RequestedPieces(p) -> json.object([#("pieces", json.int(p))])
  }
}

fn encode_picked_quantity(q: PickedQuantity) -> Json {
  case q {
    PickedGrams(g) -> json.object([#("grams", json.int(g))])
    PickedPieces(p) -> json.object([#("pieces", json.int(p))])
  }
}

fn opt_str(key: String, value: option.Option(String)) -> List(#(String, Json)) {
  case value {
    Some(s) -> [#(key, json.string(s))]
    None -> []
  }
}

fn opt_int(key: String, value: option.Option(Int)) -> List(#(String, Json)) {
  case value {
    Some(n) -> [#(key, json.int(n))]
    None -> []
  }
}
