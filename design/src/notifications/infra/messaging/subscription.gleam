//// Notifications event decoders and subscription wiring (NTF-R001..NTF-R009).
//// @implements NTF-R001, NTF-R002, NTF-R003, NTF-R004, NTF-R005, NTF-R006, NTF-R007, NTF-R008, NTF-R009, ADR-0006

import gleam/dynamic/decode
import gleam/option.{None, Some}
import memstore/bus.{
  type Message, type Subscription, Reject, Retry, Subscription,
}
import notifications/application/ports.{
  type IncomingEvent, type NotificationsDeps, OrderCancelledIn, OrderConfirmedIn,
  OrderPlacedIn, OrderTotalFinalizedIn, OrderUndeliveredIn, PaymentDeclinedIn,
  PaymentRefundedIn, ShipmentDeliveredIn, ShipmentDispatchedIn,
}
import notifications/application/use_cases
import notifications/domain/recipient.{
  FinalizedLineSummary, PickedGrams, PickedPieces,
}
import shop/event_envelope
import timekit/timestamp

pub fn subscription(deps: NotificationsDeps) -> Subscription {
  Subscription(name: "notifications", handlers: [
    #("ordering.order-placed", handle_with(deps, decode_order_placed)),
    #("billing.payment-declined", handle_with(deps, decode_payment_declined)),
    #("ordering.order-confirmed", handle_with(deps, decode_order_confirmed)),
    #("ordering.order-cancelled", handle_with(deps, decode_order_cancelled)),
    #(
      "ordering.order-total-finalized",
      handle_with(deps, decode_order_total_finalized),
    ),
    #(
      "shipping.shipment-dispatched",
      handle_with(deps, decode_shipment_dispatched),
    ),
    #(
      "shipping.shipment-delivered",
      handle_with(deps, decode_shipment_delivered),
    ),
    #("ordering.order-undelivered", handle_with(deps, decode_order_undelivered)),
    #("billing.payment-refunded", handle_with(deps, decode_payment_refunded)),
  ])
}

fn handle_with(
  deps: NotificationsDeps,
  decoder: fn(String) -> Result(IncomingEvent, String),
) -> fn(Message) -> Result(Nil, bus.HandlingError) {
  fn(msg: Message) {
    case decoder(msg.payload) {
      Error(reason) -> Error(Reject(reason))
      Ok(incoming) ->
        case use_cases.handle_event(deps, incoming) {
          Ok(Nil) -> Ok(Nil)
          Error(reason) -> Error(Retry(reason))
        }
    }
  }
}

pub fn decode_order_placed(payload: String) -> Result(IncomingEvent, String) {
  let d = {
    use email <- decode.field("customer_email", decode.string)
    use est <- decode.field("estimated_total_cents", decode.int)
    use max <- decode.field("maximum_total_cents", decode.int)
    use cut_off_str <- decode.field("order_cut_off", decode.string)
    decode.success(#(email, est, max, cut_off_str))
  }
  case event_envelope.decode_envelope(payload, "order-placed", d) {
    Error(e) -> Error(e)
    Ok(env) ->
      case timestamp.parse(env.data.3) {
        Error(e) -> Error("invalid order_cut_off: " <> e)
        Ok(order_cut_off) ->
          Ok(OrderPlacedIn(
            event_id: env.event_id,
            order_number: env.order_number,
            customer_email: env.data.0,
            estimated_total_cents: env.data.1,
            maximum_total_cents: env.data.2,
            order_cut_off:,
            occurred_at: env.occurred_at,
          ))
      }
  }
}

pub fn decode_payment_declined(
  payload: String,
) -> Result(IncomingEvent, String) {
  let d = {
    use r <- decode.field("decline_reason", decode.string)
    decode.success(r)
  }
  case event_envelope.decode_envelope(payload, "payment-declined", d) {
    Error(e) -> Error(e)
    Ok(env) ->
      Ok(PaymentDeclinedIn(
        event_id: env.event_id,
        order_number: env.order_number,
        decline_reason: env.data,
        occurred_at: env.occurred_at,
      ))
  }
}

pub fn decode_order_confirmed(
  payload: String,
) -> Result(IncomingEvent, String) {
  case
    event_envelope.decode_envelope(
      payload,
      "order-confirmed",
      decode.success(Nil),
    )
  {
    Error(e) -> Error(e)
    Ok(env) ->
      Ok(OrderConfirmedIn(
        event_id: env.event_id,
        order_number: env.order_number,
        occurred_at: env.occurred_at,
      ))
  }
}

pub fn decode_order_cancelled(
  payload: String,
) -> Result(IncomingEvent, String) {
  let d = {
    use r <- decode.field("cancellation_reason", decode.string)
    decode.success(r)
  }
  case event_envelope.decode_envelope(payload, "order-cancelled", d) {
    Error(e) -> Error(e)
    Ok(env) ->
      Ok(OrderCancelledIn(
        event_id: env.event_id,
        order_number: env.order_number,
        cancellation_reason: env.data,
        occurred_at: env.occurred_at,
      ))
  }
}

pub fn decode_order_total_finalized(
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
    use product_code <- decode.field("product_code", decode.string)
    use picked_quantity <- decode.field("picked_quantity", qty_decoder)
    use final_amount_cents <- decode.field("final_amount_cents", decode.int)
    decode.success(FinalizedLineSummary(
      product_code:,
      picked_quantity:,
      final_amount_cents:,
    ))
  }
  let d = {
    use lines <- decode.field("lines", decode.list(line_decoder))
    use ft <- decode.field("final_total_cents", decode.int)
    decode.success(#(lines, ft))
  }
  case event_envelope.decode_envelope(payload, "order-total-finalized", d) {
    Error(e) -> Error(e)
    Ok(env) ->
      Ok(OrderTotalFinalizedIn(
        event_id: env.event_id,
        order_number: env.order_number,
        lines: env.data.0,
        final_total_cents: env.data.1,
        occurred_at: env.occurred_at,
      ))
  }
}

pub fn decode_shipment_dispatched(
  payload: String,
) -> Result(IncomingEvent, String) {
  let d = {
    use cid <- decode.field("carrier_id", decode.string)
    use tn <- decode.field("tracking_number", decode.string)
    decode.success(#(cid, tn))
  }
  case event_envelope.decode_envelope(payload, "shipment-dispatched", d) {
    Error(e) -> Error(e)
    Ok(env) ->
      Ok(ShipmentDispatchedIn(
        event_id: env.event_id,
        order_number: env.order_number,
        carrier_id: env.data.0,
        tracking_number: env.data.1,
        occurred_at: env.occurred_at,
      ))
  }
}

pub fn decode_shipment_delivered(
  payload: String,
) -> Result(IncomingEvent, String) {
  let d = {
    use del_str <- decode.field("delivered_at", decode.string)
    decode.success(del_str)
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

pub fn decode_order_undelivered(
  payload: String,
) -> Result(IncomingEvent, String) {
  let refund_decoder = {
    use amt <- decode.field("amount_cents", decode.int)
    decode.success(amt)
  }
  let d = {
    use reason <- decode.field("failure_reason", decode.string)
    use refund_opt <- decode.optional_field(
      "refund",
      None,
      decode.optional(refund_decoder),
    )
    decode.success(#(reason, refund_opt))
  }
  case event_envelope.decode_envelope(payload, "order-undelivered", d) {
    Error(e) -> Error(e)
    Ok(env) -> {
      let amt = case env.data.1 {
        Some(a) -> a
        None -> 0
      }
      Ok(OrderUndeliveredIn(
        event_id: env.event_id,
        order_number: env.order_number,
        failure_reason: env.data.0,
        refund_amount_cents: amt,
        occurred_at: env.occurred_at,
      ))
    }
  }
}

pub fn decode_payment_refunded(
  payload: String,
) -> Result(IncomingEvent, String) {
  let d = {
    use amt <- decode.field("amount_cents", decode.int)
    decode.success(amt)
  }
  case event_envelope.decode_envelope(payload, "payment-refunded", d) {
    Error(e) -> Error(e)
    Ok(env) ->
      Ok(PaymentRefundedIn(
        event_id: env.event_id,
        order_number: env.order_number,
        amount_cents: env.data,
        occurred_at: env.occurred_at,
      ))
  }
}
