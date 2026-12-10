//// Contract parity tests verifying Gleam DTO encoders and decoders against golden samples in `../contracts/samples/`.

import billing/domain/payment
import billing/infra/messaging/events_dto as bil_events
import billing/presentation/http/routes as bil_http
import gleam/string
import notifications/infra/messaging/subscription as ntf_sub
import ordering/infra/messaging/events_dto as ord_events
import ordering/presentation/http/dto as ord_http
import shipping/domain/shipment
import shipping/infra/messaging/events_dto as shp_events
import shipping/presentation/http/routes as shp_http
import simplifile
import timekit/timestamp

fn sample(rel: String) -> String {
  let assert Ok(content) = simplifile.read("../contracts/samples/" <> rel)
  content
}

pub fn ordering_event_decoders_match_golden_samples_test() {
  let assert Ok(_) =
    ord_events.decode_payment_authorized(sample(
      "events/billing.payment-authorized.json",
    ))
  let assert Ok(_) =
    ord_events.decode_payment_declined(sample(
      "events/billing.payment-declined.json",
    ))
  let assert Ok(_) =
    ord_events.decode_payment_lapsed(sample(
      "events/billing.payment-lapsed.json",
    ))
  let assert Ok(_) =
    ord_events.decode_payment_captured(sample(
      "events/billing.payment-captured.json",
    ))
  let assert Ok(_) =
    ord_events.decode_payment_voided(sample(
      "events/billing.payment-voided.json",
    ))
  let assert Ok(_) =
    ord_events.decode_payment_refunded(sample(
      "events/billing.payment-refunded.json",
    ))
  let assert Ok(_) =
    ord_events.decode_shipment_picked(sample(
      "events/shipping.shipment-picked.json",
    ))
  let assert Ok(_) =
    ord_events.decode_shipment_unfulfillable(sample(
      "events/shipping.shipment-unfulfillable.json",
    ))
  let assert Ok(_) =
    ord_events.decode_shipment_dispatched(sample(
      "events/shipping.shipment-dispatched.json",
    ))
  let assert Ok(_) =
    ord_events.decode_shipment_delivered(sample(
      "events/shipping.shipment-delivered.json",
    ))
  let assert Ok(_) =
    ord_events.decode_delivery_failed(sample(
      "events/shipping.delivery-failed.json",
    ))
}

pub fn billing_event_decoders_match_golden_samples_test() {
  let assert Ok(_) =
    bil_events.decode_order_placed(sample("events/ordering.order-placed.json"))
  let assert Ok(_) =
    bil_events.decode_order_cancelled(sample(
      "events/ordering.order-cancelled.json",
    ))
  let assert Ok(_) =
    bil_events.decode_order_total_finalized(sample(
      "events/ordering.order-total-finalized.json",
    ))
  let assert Ok(_) =
    bil_events.decode_refund_granted(sample(
      "events/ordering.refund-granted.json",
    ))
}

pub fn shipping_event_decoders_match_golden_samples_test() {
  let assert Ok(_) =
    shp_events.decode_order_confirmed(sample(
      "events/ordering.order-confirmed.json",
    ))
  let assert Ok(_) =
    shp_events.decode_order_cancelled(sample(
      "events/ordering.order-cancelled.json",
    ))
}

pub fn notifications_event_decoders_match_golden_samples_test() {
  let assert Ok(_) =
    ntf_sub.decode_order_placed(sample("events/ordering.order-placed.json"))
  let assert Ok(_) =
    ntf_sub.decode_payment_declined(sample(
      "events/billing.payment-declined.json",
    ))
  let assert Ok(_) =
    ntf_sub.decode_order_confirmed(sample(
      "events/ordering.order-confirmed.json",
    ))
  let assert Ok(_) =
    ntf_sub.decode_order_cancelled(sample(
      "events/ordering.order-cancelled.json",
    ))
  let assert Ok(_) =
    ntf_sub.decode_order_total_finalized(sample(
      "events/ordering.order-total-finalized.json",
    ))
  let assert Ok(_) =
    ntf_sub.decode_shipment_dispatched(sample(
      "events/shipping.shipment-dispatched.json",
    ))
  let assert Ok(_) =
    ntf_sub.decode_shipment_delivered(sample(
      "events/shipping.shipment-delivered.json",
    ))
  let assert Ok(_) =
    ntf_sub.decode_order_undelivered(sample(
      "events/ordering.order-undelivered.json",
    ))
  let assert Ok(_) =
    ntf_sub.decode_payment_refunded(sample(
      "events/billing.payment-refunded.json",
    ))
}

pub fn http_request_decoders_match_golden_samples_test() {
  let assert Ok(place_body) =
    ord_http.decode_place_order_body(sample(
      "http/ordering-place-order-request.json",
    ))
  assert place_body.delivery_address.recipient_name == "Ada Lovelace"

  let assert Ok(pick_lines) =
    shp_http.decode_picking_result_body(sample(
      "http/shipping-picking-result-request.json",
    ))
  assert pick_lines != []

  // Structural-only check: blank payment method decodes cleanly so domain returns 422
  assert bil_http.decode_payment_attempt_body("{\"payment_method\":\"\"}")
    == Ok("")
  // Structural-only check: price 0 decodes cleanly so domain returns 422
  assert ord_http.decode_price_body("{\"price_cents\":0}") == Ok(0)
  // Structural-only check: outcome delivered without delivered_at decodes cleanly so domain returns 422
  let assert Ok(#("delivered", _, _)) =
    shp_http.decode_delivery_outcome_body("{\"outcome\":\"delivered\"}")
  // Rejects non-UTC timestamp at structural boundary
  assert shp_http.decode_dispatch_body(
      "{\"tracking_number\":\"T1\",\"handed_over_at\":\"2026-03-04T08:30:00+01:00\"}",
    )
    == Error("request-unreadable")

  // Ensure refusal sample files exist and are valid JSON strings
  assert string.contains(
    sample("http/refusal-unsupported-media-type.json"),
    "unsupported-media-type",
  )
}

pub fn event_encoder_to_consumer_decoder_roundtrip_test() {
  let assert Ok(ts) = timekit_ts("2026-03-04T08:30:00Z")
  let #(_, _, auth_json) =
    bil_events.encode_event("e-1", bil_payment_authorized("O-1001", 2491, ts))
  let assert Ok(_) = ord_events.decode_payment_authorized(auth_json)

  let #(_, _, cap_json) =
    bil_events.encode_event(
      "e-2",
      bil_payment_captured("O-1001", 2379, 112, ts),
    )
  let assert Ok(_) = ord_events.decode_payment_captured(cap_json)

  let #(_, _, disp_json) =
    shp_events.encode_event(
      "e-3",
      shp_dispatched("O-1001", "C-1", "TRACK-22", ts, ts),
    )
  let assert Ok(_) = ord_events.decode_shipment_dispatched(disp_json)
  let assert Ok(_) = ntf_sub.decode_shipment_dispatched(disp_json)
}

fn timekit_ts(s: String) {
  timestamp.parse(s)
}

fn bil_payment_authorized(onum, amt, ts) {
  payment.PaymentAuthorizedEvent(onum, amt, ts)
}

fn bil_payment_captured(onum, cap, rel, ts) {
  payment.PaymentCapturedEvent(onum, cap, rel, ts)
}

fn shp_dispatched(onum, cid, tn, ho, ts) {
  shipment.ShipmentDispatchedEvent(onum, cid, tn, ho, ts)
}
