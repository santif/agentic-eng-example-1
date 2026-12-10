//// Ordering event JSON encoders (published) and decoders (consumed from Billing and Shipping).
//// @implements FR-ORD-001, FR-ORD-006, FR-ORD-007, FR-ORD-008, FR-ORD-009, FR-ORD-010, FR-ORD-011, ADR-0004, ADR-0006

import gleam/dict
import gleam/dynamic/decode
import gleam/json.{type Json}
import gleam/list
import gleam/option.{None, Some}
import ordering/application/ports.{
  type IncomingEvent, DeliveryFailedIn, PaymentAuthorizedIn, PaymentCapturedIn,
  PaymentDeclinedIn, PaymentLapsedIn, PaymentRefundedIn, PaymentVoidedIn,
  ShipmentDeliveredIn, ShipmentDispatchedIn, ShipmentPickedIn,
  ShipmentUnfulfillableIn,
}
import ordering/domain/order.{
  type OrderingEvent, OrderCancelledEvent, OrderConfirmedEvent, OrderPlacedEvent,
  OrderTotalFinalizedEvent, OrderUndeliveredEvent, RefundGrantedEvent,
}
import ordering/domain/types.{
  type PickedQuantity, type RequestedQuantity, DeliveryRefund, LineRefund,
  PickedGrams, PickedPieces, RequestedGrams, RequestedPieces,
}
import shop/event_envelope
import timekit/calendar
import timekit/timestamp

/// Returns `#(topic, order_number, json_payload)` for an Ordering domain event.
pub fn encode_event(
  event_id: String,
  event: OrderingEvent,
) -> #(String, String, String) {
  case event {
    OrderPlacedEvent(ord) -> {
      let data =
        json.object([
          #("customer_id", json.string(ord.customer_id)),
          #("customer_email", json.string(ord.customer_email)),
          #("delivery_date", json.string(calendar.to_iso(ord.delivery_date))),
          #(
            "order_cut_off",
            json.string(timestamp.to_rfc3339_utc(ord.order_cut_off)),
          ),
          #("delivery_address", encode_address(ord.delivery_address)),
          #(
            "lines",
            json.array(ord.lines, fn(l) {
              json.object([
                #("product_code", json.string(l.product_code)),
                #("product_name", json.string(l.product_name)),
                #(
                  "selling_method",
                  json.string(types.selling_method_to_string(l.selling_method)),
                ),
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
        ])
      #(
        "ordering.order-placed",
        ord.order_number,
        event_envelope.encode(
          event_id,
          "order-placed",
          ord.order_number,
          ord.placed_at,
          data,
        ),
      )
    }

    OrderConfirmedEvent(ord) -> {
      let occurred_at = case ord.stage {
        order.Confirmed(confirmed_at:) -> confirmed_at
        _ -> ord.placed_at
      }
      let note_field = case ord.delivery_note {
        Some(n) -> [#("delivery_note", json.string(n))]
        None -> []
      }
      let data =
        json.object(
          list.flatten([
            [
              #(
                "delivery_date",
                json.string(calendar.to_iso(ord.delivery_date)),
              ),
              #(
                "order_cut_off",
                json.string(timestamp.to_rfc3339_utc(ord.order_cut_off)),
              ),
              #("delivery_address", encode_address(ord.delivery_address)),
            ],
            note_field,
            [
              #(
                "lines",
                json.array(ord.lines, fn(l) {
                  json.object([
                    #("product_code", json.string(l.product_code)),
                    #("product_name", json.string(l.product_name)),
                    #(
                      "selling_method",
                      json.string(types.selling_method_to_string(
                        l.selling_method,
                      )),
                    ),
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
      #(
        "ordering.order-confirmed",
        ord.order_number,
        event_envelope.encode(
          event_id,
          "order-confirmed",
          ord.order_number,
          occurred_at,
          data,
        ),
      )
    }

    OrderCancelledEvent(order_number:, reason:, occurred_at:) -> {
      let data =
        json.object([
          #(
            "cancellation_reason",
            json.string(types.cancellation_reason_to_string(reason)),
          ),
        ])
      #(
        "ordering.order-cancelled",
        order_number,
        event_envelope.encode(
          event_id,
          "order-cancelled",
          order_number,
          occurred_at,
          data,
        ),
      )
    }

    OrderTotalFinalizedEvent(ord, occurred_at) -> {
      let #(final_merch, final_total) = case ord.stage {
        order.Finalized(
          final_merchandise_total_cents: fm,
          final_total_cents: ft,
          ..,
        ) -> #(fm, ft)
        _ -> #(0, 0)
      }
      let data =
        json.object([
          #(
            "lines",
            json.array(ord.lines, fn(l) {
              let pq =
                option.unwrap(l.picked_quantity, PickedGrams(0))
                |> encode_picked_quantity
              json.object([
                #("product_code", json.string(l.product_code)),
                #("picked_quantity", pq),
                #(
                  "final_amount_cents",
                  json.int(option.unwrap(l.final_amount_cents, 0)),
                ),
              ])
            }),
          ),
          #("delivery_fee_cents", json.int(ord.delivery_fee_cents)),
          #("final_merchandise_total_cents", json.int(final_merch)),
          #("final_total_cents", json.int(final_total)),
        ])
      #(
        "ordering.order-total-finalized",
        ord.order_number,
        event_envelope.encode(
          event_id,
          "order-total-finalized",
          ord.order_number,
          occurred_at,
          data,
        ),
      )
    }

    OrderUndeliveredEvent(
      order_number:,
      failure_reason:,
      delivery_refund:,
      occurred_at:,
    ) -> {
      let base = [
        #(
          "failure_reason",
          json.string(types.failure_reason_to_string(failure_reason)),
        ),
      ]
      let fields = case delivery_refund {
        None -> base
        Some(#(ref_id, amt)) ->
          list.append(base, [
            #(
              "refund",
              json.object([
                #("reference", json.string(ref_id)),
                #("amount_cents", json.int(amt)),
              ]),
            ),
          ])
      }
      #(
        "ordering.order-undelivered",
        order_number,
        event_envelope.encode(
          event_id,
          "order-undelivered",
          order_number,
          occurred_at,
          json.object(fields),
        ),
      )
    }

    RefundGrantedEvent(order_number:, refund:, occurred_at:) -> {
      let fields = case refund.cause {
        DeliveryRefund -> [
          #("refund_reference", json.string(refund.reference)),
          #("amount_cents", json.int(refund.amount_cents)),
          #("cause", json.string("delivery-refund")),
        ]
        LineRefund(product_code:, reason:) -> [
          #("refund_reference", json.string(refund.reference)),
          #("amount_cents", json.int(refund.amount_cents)),
          #("cause", json.string("line-refund")),
          #("product_code", json.string(product_code)),
          #("refund_reason", json.string(types.refund_reason_to_string(reason))),
        ]
      }
      #(
        "ordering.refund-granted",
        order_number,
        event_envelope.encode(
          event_id,
          "refund-granted",
          order_number,
          occurred_at,
          json.object(fields),
        ),
      )
    }
  }
}

pub fn decode_payment_authorized(
  payload: String,
) -> Result(IncomingEvent, String) {
  let d = {
    use authorized_cents <- decode.field("authorized_amount_cents", decode.int)
    decode.success(authorized_cents)
  }
  case event_envelope.decode_envelope(payload, "payment-authorized", d) {
    Error(e) -> Error(e)
    Ok(env) ->
      Ok(PaymentAuthorizedIn(
        event_id: env.event_id,
        order_number: env.order_number,
        authorized_cents: env.data,
        occurred_at: env.occurred_at,
      ))
  }
}

pub fn decode_payment_declined(
  payload: String,
) -> Result(IncomingEvent, String) {
  let d = {
    use reason <- decode.field("decline_reason", decode.string)
    decode.success(reason)
  }
  case event_envelope.decode_envelope(payload, "payment-declined", d) {
    Error(e) -> Error(e)
    Ok(env) ->
      Ok(PaymentDeclinedIn(
        event_id: env.event_id,
        order_number: env.order_number,
        reason: env.data,
        occurred_at: env.occurred_at,
      ))
  }
}

pub fn decode_payment_lapsed(payload: String) -> Result(IncomingEvent, String) {
  let d = decode.success(Nil)
  case event_envelope.decode_envelope(payload, "payment-lapsed", d) {
    Error(e) -> Error(e)
    Ok(env) ->
      Ok(PaymentLapsedIn(
        event_id: env.event_id,
        order_number: env.order_number,
        occurred_at: env.occurred_at,
      ))
  }
}

pub fn decode_payment_captured(
  payload: String,
) -> Result(IncomingEvent, String) {
  let d = {
    use captured_cents <- decode.field("captured_amount_cents", decode.int)
    use released_cents <- decode.field("released_amount_cents", decode.int)
    decode.success(#(captured_cents, released_cents))
  }
  case event_envelope.decode_envelope(payload, "payment-captured", d) {
    Error(e) -> Error(e)
    Ok(env) ->
      Ok(PaymentCapturedIn(
        event_id: env.event_id,
        order_number: env.order_number,
        captured_cents: env.data.0,
        released_cents: env.data.1,
        occurred_at: env.occurred_at,
      ))
  }
}

pub fn decode_payment_voided(payload: String) -> Result(IncomingEvent, String) {
  let d = {
    use released_cents <- decode.field("released_amount_cents", decode.int)
    decode.success(released_cents)
  }
  case event_envelope.decode_envelope(payload, "payment-voided", d) {
    Error(e) -> Error(e)
    Ok(env) ->
      Ok(PaymentVoidedIn(
        event_id: env.event_id,
        order_number: env.order_number,
        released_cents: env.data,
        occurred_at: env.occurred_at,
      ))
  }
}

pub fn decode_payment_refunded(
  payload: String,
) -> Result(IncomingEvent, String) {
  let d = {
    use refund_reference <- decode.field("refund_reference", decode.string)
    use amount_cents <- decode.field("amount_cents", decode.int)
    decode.success(#(refund_reference, amount_cents))
  }
  case event_envelope.decode_envelope(payload, "payment-refunded", d) {
    Error(e) -> Error(e)
    Ok(env) ->
      Ok(PaymentRefundedIn(
        event_id: env.event_id,
        order_number: env.order_number,
        refund_reference: env.data.0,
        amount_cents: env.data.1,
        occurred_at: env.occurred_at,
      ))
  }
}

pub fn decode_shipment_picked(
  payload: String,
) -> Result(IncomingEvent, String) {
  let qty_decoder =
    decode.one_of(
      {
        use g <- decode.field("grams", decode.int)
        decode.success(PickedGrams(g))
      },
      [
        {
          use p <- decode.field("pieces", decode.int)
          decode.success(PickedPieces(p))
        },
      ],
    )
  let line_decoder = {
    use code <- decode.field("product_code", decode.string)
    use qty <- decode.field("picked_quantity", qty_decoder)
    decode.success(#(code, qty))
  }
  let d = {
    use lines <- decode.field("lines", decode.list(line_decoder))
    decode.success(dict.from_list(lines))
  }
  case event_envelope.decode_envelope(payload, "shipment-picked", d) {
    Error(e) -> Error(e)
    Ok(env) ->
      Ok(ShipmentPickedIn(
        event_id: env.event_id,
        order_number: env.order_number,
        lines: env.data,
        occurred_at: env.occurred_at,
      ))
  }
}

pub fn decode_shipment_unfulfillable(
  payload: String,
) -> Result(IncomingEvent, String) {
  let d = decode.success(Nil)
  case event_envelope.decode_envelope(payload, "shipment-unfulfillable", d) {
    Error(e) -> Error(e)
    Ok(env) ->
      Ok(ShipmentUnfulfillableIn(
        event_id: env.event_id,
        order_number: env.order_number,
        occurred_at: env.occurred_at,
      ))
  }
}

pub fn decode_shipment_dispatched(
  payload: String,
) -> Result(IncomingEvent, String) {
  let d = {
    use carrier_id <- decode.field("carrier_id", decode.string)
    use tracking_number <- decode.field("tracking_number", decode.string)
    use handed_over_str <- decode.field("handed_over_at", decode.string)
    decode.success(#(carrier_id, tracking_number, handed_over_str))
  }
  case event_envelope.decode_envelope(payload, "shipment-dispatched", d) {
    Error(e) -> Error(e)
    Ok(env) ->
      case timestamp.parse(env.data.2) {
        Error(e) -> Error("invalid handed_over_at: " <> e)
        Ok(handed_over_at) ->
          Ok(ShipmentDispatchedIn(
            event_id: env.event_id,
            order_number: env.order_number,
            carrier_id: env.data.0,
            tracking_number: env.data.1,
            handed_over_at:,
            occurred_at: env.occurred_at,
          ))
      }
  }
}

pub fn decode_shipment_delivered(
  payload: String,
) -> Result(IncomingEvent, String) {
  let d = {
    use delivered_str <- decode.field("delivered_at", decode.string)
    decode.success(delivered_str)
  }
  case event_envelope.decode_envelope(payload, "shipment-delivered", d) {
    Error(e) -> Error(e)
    Ok(env) ->
      case timestamp.parse(env.data) {
        Error(e) -> Error("invalid delivered_at: " <> e)
        Ok(delivered_at) ->
          Ok(ShipmentDeliveredIn(
            event_id: env.event_id,
            order_number: env.order_number,
            delivered_at:,
            occurred_at: env.occurred_at,
          ))
      }
  }
}

pub fn decode_delivery_failed(
  payload: String,
) -> Result(IncomingEvent, String) {
  let d = {
    use reason_str <- decode.field("failure_reason", decode.string)
    decode.success(reason_str)
  }
  case event_envelope.decode_envelope(payload, "delivery-failed", d) {
    Error(e) -> Error(e)
    Ok(env) ->
      case types.parse_failure_reason(env.data) {
        Error(Nil) -> Error("unknown failure_reason: " <> env.data)
        Ok(failure_reason) ->
          Ok(DeliveryFailedIn(
            event_id: env.event_id,
            order_number: env.order_number,
            failure_reason:,
            occurred_at: env.occurred_at,
          ))
      }
  }
}

fn encode_address(addr: types.DeliveryAddress) -> Json {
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
