//// Billing event JSON encoders (published) and decoders (consumed from Ordering).
//// @implements FR-BIL-001, FR-BIL-002, FR-BIL-003, FR-BIL-005, FR-BIL-006, FR-BIL-007, FR-BIL-008, ADR-0004, ADR-0006

import billing/application/ports.{
  type IncomingEvent, OrderCancelledIn, OrderPlacedIn, OrderTotalFinalizedIn,
  RefundGrantedIn,
}
import billing/domain/payment.{
  type BillingEvent, PaymentAuthorizedEvent, PaymentCapturedEvent,
  PaymentDeclinedEvent, PaymentLapsedEvent, PaymentRefundedEvent,
  PaymentVoidedEvent,
}
import gleam/dynamic/decode
import gleam/json
import shop/event_envelope
import timekit/timestamp

pub fn encode_event(
  event_id: String,
  event: BillingEvent,
) -> #(String, String, String) {
  case event {
    PaymentAuthorizedEvent(
      order_number:,
      authorized_amount_cents:,
      occurred_at:,
    ) -> #(
      "billing.payment-authorized",
      order_number,
      event_envelope.encode(
        event_id,
        "payment-authorized",
        order_number,
        occurred_at,
        json.object([
          #("authorized_amount_cents", json.int(authorized_amount_cents)),
        ]),
      ),
    )

    PaymentDeclinedEvent(order_number:, decline_reason:, occurred_at:) -> #(
      "billing.payment-declined",
      order_number,
      event_envelope.encode(
        event_id,
        "payment-declined",
        order_number,
        occurred_at,
        json.object([#("decline_reason", json.string(decline_reason))]),
      ),
    )

    PaymentLapsedEvent(order_number:, occurred_at:) -> #(
      "billing.payment-lapsed",
      order_number,
      event_envelope.encode(
        event_id,
        "payment-lapsed",
        order_number,
        occurred_at,
        json.object([]),
      ),
    )

    PaymentCapturedEvent(
      order_number:,
      captured_amount_cents:,
      released_amount_cents:,
      occurred_at:,
    ) -> #(
      "billing.payment-captured",
      order_number,
      event_envelope.encode(
        event_id,
        "payment-captured",
        order_number,
        occurred_at,
        json.object([
          #("captured_amount_cents", json.int(captured_amount_cents)),
          #("released_amount_cents", json.int(released_amount_cents)),
        ]),
      ),
    )

    PaymentVoidedEvent(order_number:, released_amount_cents:, occurred_at:) -> #(
      "billing.payment-voided",
      order_number,
      event_envelope.encode(
        event_id,
        "payment-voided",
        order_number,
        occurred_at,
        json.object([
          #("released_amount_cents", json.int(released_amount_cents)),
        ]),
      ),
    )

    PaymentRefundedEvent(
      order_number:,
      refund_reference:,
      amount_cents:,
      cumulative_refunded_cents:,
      occurred_at:,
    ) -> #(
      "billing.payment-refunded",
      order_number,
      event_envelope.encode(
        event_id,
        "payment-refunded",
        order_number,
        occurred_at,
        json.object([
          #("refund_reference", json.string(refund_reference)),
          #("amount_cents", json.int(amount_cents)),
          #("cumulative_refunded_cents", json.int(cumulative_refunded_cents)),
        ]),
      ),
    )
  }
}

pub fn decode_order_placed(payload: String) -> Result(IncomingEvent, String) {
  let d = {
    use customer_id <- decode.field("customer_id", decode.string)
    use maximum_total_cents <- decode.field("maximum_total_cents", decode.int)
    use cut_off_str <- decode.field("order_cut_off", decode.string)
    decode.success(#(customer_id, maximum_total_cents, cut_off_str))
  }
  case event_envelope.decode_envelope(payload, "order-placed", d) {
    Error(e) -> Error(e)
    Ok(env) ->
      case timestamp.parse(env.data.2) {
        Error(e) -> Error("invalid order_cut_off: " <> e)
        Ok(order_cut_off) ->
          Ok(OrderPlacedIn(
            event_id: env.event_id,
            order_number: env.order_number,
            customer_id: env.data.0,
            maximum_total_cents: env.data.1,
            order_cut_off:,
          ))
      }
  }
}

pub fn decode_order_cancelled(
  payload: String,
) -> Result(IncomingEvent, String) {
  let d = decode.success(Nil)
  case event_envelope.decode_envelope(payload, "order-cancelled", d) {
    Error(e) -> Error(e)
    Ok(env) ->
      Ok(OrderCancelledIn(
        event_id: env.event_id,
        order_number: env.order_number,
      ))
  }
}

pub fn decode_order_total_finalized(
  payload: String,
) -> Result(IncomingEvent, String) {
  let d = {
    use final_total_cents <- decode.field("final_total_cents", decode.int)
    decode.success(final_total_cents)
  }
  case event_envelope.decode_envelope(payload, "order-total-finalized", d) {
    Error(e) -> Error(e)
    Ok(env) ->
      Ok(OrderTotalFinalizedIn(
        event_id: env.event_id,
        order_number: env.order_number,
        final_total_cents: env.data,
      ))
  }
}

pub fn decode_refund_granted(payload: String) -> Result(IncomingEvent, String) {
  let d = {
    use refund_reference <- decode.field("refund_reference", decode.string)
    use amount_cents <- decode.field("amount_cents", decode.int)
    decode.success(#(refund_reference, amount_cents))
  }
  case event_envelope.decode_envelope(payload, "refund-granted", d) {
    Error(e) -> Error(e)
    Ok(env) ->
      Ok(RefundGrantedIn(
        event_id: env.event_id,
        order_number: env.order_number,
        refund_reference: env.data.0,
        amount_cents: env.data.1,
      ))
  }
}
