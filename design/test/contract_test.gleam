//// Lossless decode + re-encode contract parity tests covering 100% of
//// `../contracts/samples/manifest.json` and fixture parity with `../tests/fixtures/`.

import billing/application/ports as bil_ports
import billing/domain/payment.{
  type AttemptSummary, AttemptSummary, PaymentAuthorizedEvent,
  PaymentCapturedEvent, PaymentDeclinedEvent, PaymentLapsedEvent,
  PaymentRefundedEvent, PaymentVoidedEvent,
}
import billing/infra/messaging/events_dto as bil_events
import billing/infra/provider/simulator
import billing/presentation/http/routes as bil_http
import contract_test/json_eq
import contract_test/manifest
import fixtures
import gleam/dynamic/decode
import gleam/json
import gleam/list
import gleam/option.{None, Some}
import httpkit/response
import notifications/application/ports as ntf_ports
import notifications/domain/recipient
import notifications/infra/messaging/subscription as ntf_sub
import ordering/application/fingerprints as ord_fp
import ordering/application/ports as ord_ports
import ordering/application/use_cases as ord_uc
import ordering/domain/order.{
  type Order, BelowMinimumOrderValue, CancelCutOffReached, Delivered,
  DeliveryNoteInvalid, Finalized, Order, OrderCancelledEvent,
  OrderConfirmedEvent, OrderLine, OrderPlacedEvent, OrderRequestInvalid,
  OrderTotalFinalizedEvent, OrderUndeliveredEvent, OutsideRefundWindow,
  RefundGrantedEvent, WeightOutOfBounds,
}
import ordering/domain/types.{
  type DeliveryAddress, type PaymentFacts, type RefundRecord, CustomerRequest,
  DeliveryAddress, DeliveryRefund, HistoryEntry, LineRefund, ParcelDamaged,
  ParcelLost, PaymentAuthorized, PaymentCaptured, PaymentClosedAtZero,
  PaymentFacts, PaymentLapsed, PaymentOpen, PaymentVoided, PickedGrams,
  PickedPieces, PoorQuality, RecipientAbsent, RefundGranted, RefundPaid,
  RefundRecord, RequestedGrams, RequestedPieces, ShipmentUnfulfillable, Unit,
  Weighed,
}
import ordering/infra/messaging/events_dto as ord_events
import ordering/presentation/http/dto as ord_http
import shipping/application/ports as shp_ports
import shipping/application/use_cases as shp_uc
import shipping/domain/shipment.{
  type Shipment, AwaitingPicking, DeliveryFailedEvent, Grams,
  PickingResultInvalid, PickingResultUnreadable, Pieces, ProductCodeBlank,
  Shipment, ShipmentDeliveredEvent, ShipmentDispatchedEvent, ShipmentLine,
  ShipmentPickedEvent, ShipmentUnfulfillableEvent,
}
import shipping/infra/messaging/events_dto as shp_events
import shipping/presentation/http/routes as shp_http
import shop/event_envelope
import timekit/calendar
import timekit/timestamp
import workflow/command.{Refusal}

const manifest_path = "../contracts/samples/manifest.json"

const samples_root = "../contracts/samples/"

fn read_sample(rel: String) -> String {
  let assert Ok(raw) = manifest.read_file(samples_root <> rel)
  raw
}

fn assert_json_equal(label: String, expected: String, actual: String) -> Nil {
  case json_eq.equal(expected, actual) {
    Ok(Nil) -> Nil
    Error(msg) -> panic as { label <> " JSON mismatch: " <> msg }
  }
}

pub fn all_manifest_samples_decode_and_reencode_without_diff_test() {
  let assert Ok(entries) = manifest.load_manifest(manifest_path)
  assert entries != []

  let verified =
    list.flatten([
      verify_event_samples(),
      verify_internal_http_samples(),
      verify_provider_http_samples(),
      verify_refusal_samples(),
    ])

  // Fail automatically if any sample in manifest.json is not round-trip verified.
  assert manifest.check_all_covered(entries, verified) == Ok(Nil)
}

pub fn shared_fixtures_match_contract_request_samples_test() {
  let wx = fixtures.load_worked_example()
  let addr = fixtures.load_delivery_address()
  assert wx.delivery_address == addr

  let req_from_fixture =
    ord_http.encode_place_order_body(ord_http.PlaceOrderBody(
      delivery_date: wx.delivery_date,
      delivery_address: wx.delivery_address,
      delivery_note: None,
      lines: wx.order_lines,
    ))
    |> json.to_string
  assert_json_equal(
    "fixture vs ordering-place-order-request.json",
    read_sample("http/ordering-place-order-request.json"),
    req_from_fixture,
  )

  let pick_from_fixture =
    shp_http.encode_picking_result_body(wx.picking_lines) |> json.to_string
  assert_json_equal(
    "fixture vs shipping-picking-result-request.json",
    read_sample("http/shipping-picking-result-request.json"),
    pick_from_fixture,
  )
}

pub fn structural_boundary_checks_test() {
  // Structural-only HTTP decoders let invalid domain values reach the domain for 422
  assert bil_http.decode_payment_attempt_body("{\"payment_method\":\"\"}")
    == Ok("")
  assert ord_http.decode_price_body("{\"price_cents\":0}") == Ok(0)
  let assert Ok(#("delivered", None, None)) =
    shp_http.decode_delivery_outcome_body("{\"outcome\":\"delivered\"}")
  // Non-UTC timestamp rejected structurally
  assert shp_http.decode_dispatch_body(
      "{\"tracking_number\":\"T1\",\"handed_over_at\":\"2026-03-04T08:30:00+01:00\"}",
    )
    == Error("request-unreadable")
}

// ============================================================================
// 1. All 17 Event Samples (decode by all consumers + full re-encode == sample)
// ============================================================================

fn verify_event_samples() -> List(String) {
  // 1. ordering.order-placed.json
  let f1 = "events/ordering.order-placed.json"
  let raw1 = read_sample(f1)
  let assert Ok(bil_ports.OrderPlacedIn(..)) =
    bil_events.decode_order_placed(raw1)
  let assert Ok(ntf_ports.OrderPlacedIn(..)) = ntf_sub.decode_order_placed(raw1)
  let #(id1, ord1) = decode_order_placed_full(raw1)
  let #(_, _, enc1) = ord_events.encode_event(id1, OrderPlacedEvent(ord1))
  assert_json_equal(f1, raw1, enc1)

  // 2. ordering.order-confirmed.json (without delivery_note)
  let f2 = "events/ordering.order-confirmed.json"
  let raw2 = read_sample(f2)
  let assert Ok(shp_ports.OrderConfirmedIn(
    event_id: id2,
    order_number: onum2,
    delivery_date: dd2,
    order_cut_off: co2,
    delivery_address: da2,
    delivery_note: dn2,
    lines: slines2,
  )) = shp_events.decode_order_confirmed(raw2)
  assert dn2 == None
  let assert Ok(ntf_ports.OrderConfirmedIn(occurred_at: occ2, ..)) =
    ntf_sub.decode_order_confirmed(raw2)
  let ord_lines2 =
    list.map(slines2, fn(sl) {
      let #(method, rq) = case sl.requested_quantity {
        Grams(g) -> #(Weighed, RequestedGrams(g))
        Pieces(p) -> #(Unit, RequestedPieces(p))
      }
      OrderLine(
        product_code: sl.product_code,
        product_name: sl.product_name,
        selling_method: method,
        requested_quantity: rq,
        agreed_price_cents: 0,
        estimated_amount_cents: 0,
        picked_quantity: None,
        final_amount_cents: None,
      )
    })
  let ord2 =
    Order(
      order_number: onum2,
      customer_id: "",
      customer_email: "",
      placed_at: occ2,
      delivery_date: dd2,
      delivery_address: DeliveryAddress(
        recipient_name: da2.recipient_name,
        street_and_number: da2.street_and_number,
        city: da2.city,
        postcode: da2.postcode,
      ),
      delivery_note: dn2,
      order_cut_off: co2,
      lines: ord_lines2,
      delivery_fee_cents: 0,
      estimated_merchandise_total_cents: 0,
      estimated_total_cents: 0,
      maximum_merchandise_total_cents: 0,
      maximum_total_cents: 0,
      stage: order.Confirmed(confirmed_at: occ2),
      payment: empty_payment(),
      refunds: [],
      history: [],
    )
  let #(_, _, enc2) = ord_events.encode_event(id2, OrderConfirmedEvent(ord2))
  assert_json_equal(f2, raw2, enc2)

  // 2b. ordering.order-confirmed-with-note.json (with optional delivery_note)
  let f2b = "events/ordering.order-confirmed-with-note.json"
  let raw2b = read_sample(f2b)
  let assert Ok(shp_ports.OrderConfirmedIn(
    event_id: id2b,
    order_number: onum2b,
    delivery_date: dd2b,
    order_cut_off: co2b,
    delivery_address: da2b,
    delivery_note: dn2b,
    lines: slines2b,
  )) = shp_events.decode_order_confirmed(raw2b)
  assert dn2b == Some("Leave by the back gate")
  let assert Ok(ntf_ports.OrderConfirmedIn(occurred_at: occ2b, ..)) =
    ntf_sub.decode_order_confirmed(raw2b)
  let ord_lines2b =
    list.map(slines2b, fn(sl) {
      let #(method, rq) = case sl.requested_quantity {
        Grams(g) -> #(Weighed, RequestedGrams(g))
        Pieces(p) -> #(Unit, RequestedPieces(p))
      }
      OrderLine(
        product_code: sl.product_code,
        product_name: sl.product_name,
        selling_method: method,
        requested_quantity: rq,
        agreed_price_cents: 0,
        estimated_amount_cents: 0,
        picked_quantity: None,
        final_amount_cents: None,
      )
    })
  let ord2b =
    Order(
      ..ord2,
      order_number: onum2b,
      placed_at: occ2b,
      delivery_date: dd2b,
      delivery_address: DeliveryAddress(
        recipient_name: da2b.recipient_name,
        street_and_number: da2b.street_and_number,
        city: da2b.city,
        postcode: da2b.postcode,
      ),
      delivery_note: dn2b,
      order_cut_off: co2b,
      lines: ord_lines2b,
      stage: order.Confirmed(confirmed_at: occ2b),
    )
  let #(_, _, enc2b) = ord_events.encode_event(id2b, OrderConfirmedEvent(ord2b))
  assert_json_equal(f2b, raw2b, enc2b)

  // 3. ordering.order-cancelled.json
  let f3 = "events/ordering.order-cancelled.json"
  let raw3 = read_sample(f3)
  let assert Ok(bil_ports.OrderCancelledIn(..)) =
    bil_events.decode_order_cancelled(raw3)
  let assert Ok(shp_ports.OrderCancelledIn(..)) =
    shp_events.decode_order_cancelled(raw3)
  let assert Ok(ntf_ports.OrderCancelledIn(
    event_id: id3,
    order_number: onum3,
    cancellation_reason: r3,
    occurred_at: occ3,
  )) = ntf_sub.decode_order_cancelled(raw3)
  let reason3 = parse_cancel_reason(r3)
  let #(_, _, enc3) =
    ord_events.encode_event(id3, OrderCancelledEvent(onum3, reason3, occ3))
  assert_json_equal(f3, raw3, enc3)

  // 4. ordering.order-total-finalized.json
  let f4 = "events/ordering.order-total-finalized.json"
  let raw4 = read_sample(f4)
  let assert Ok(bil_ports.OrderTotalFinalizedIn(..)) =
    bil_events.decode_order_total_finalized(raw4)
  let assert Ok(ntf_ports.OrderTotalFinalizedIn(
    event_id: id4,
    order_number: onum4,
    lines: fin_lines4,
    final_total_cents: ft4,
    occurred_at: occ4,
  )) = ntf_sub.decode_order_total_finalized(raw4)
  let #(fee4, merch4) = decode_finalized_totals(raw4)
  let ord_lines4 =
    list.map(fin_lines4, fn(fl) {
      let #(method, pq, rq) = case fl.picked_quantity {
        recipient.PickedGrams(g) -> #(
          Weighed,
          PickedGrams(g),
          RequestedGrams(0),
        )
        recipient.PickedPieces(p) -> #(
          Unit,
          PickedPieces(p),
          RequestedPieces(0),
        )
      }
      OrderLine(
        product_code: fl.product_code,
        product_name: "",
        selling_method: method,
        requested_quantity: rq,
        agreed_price_cents: 0,
        estimated_amount_cents: 0,
        picked_quantity: Some(pq),
        final_amount_cents: Some(fl.final_amount_cents),
      )
    })
  let assert Ok(dummy_dd4) = calendar.parse("2026-03-04")
  let ord4 =
    Order(
      order_number: onum4,
      customer_id: "",
      customer_email: "",
      placed_at: occ4,
      delivery_date: dummy_dd4,
      delivery_address: DeliveryAddress("", "", "", ""),
      delivery_note: None,
      order_cut_off: occ4,
      lines: ord_lines4,
      delivery_fee_cents: fee4,
      estimated_merchandise_total_cents: 0,
      estimated_total_cents: 0,
      maximum_merchandise_total_cents: 0,
      maximum_total_cents: 0,
      stage: Finalized(
        confirmed_at: occ4,
        final_merchandise_total_cents: merch4,
        final_total_cents: ft4,
      ),
      payment: empty_payment(),
      refunds: [],
      history: [],
    )
  let #(_, _, enc4) =
    ord_events.encode_event(id4, OrderTotalFinalizedEvent(ord4, occ4))
  assert_json_equal(f4, raw4, enc4)

  // 5. ordering.order-undelivered.json
  let f5 = "events/ordering.order-undelivered.json"
  let raw5 = read_sample(f5)
  let assert Ok(ntf_ports.OrderUndeliveredIn(
    event_id: id5,
    order_number: onum5,
    failure_reason: fr5,
    refund_amount_cents: amt5,
    occurred_at: occ5,
  )) = ntf_sub.decode_order_undelivered(raw5)
  let assert Ok(reason5) = types.parse_failure_reason(fr5)
  let ref_opt5 = decode_undelivered_refund_ref(raw5, amt5)
  let #(_, _, enc5) =
    ord_events.encode_event(
      id5,
      OrderUndeliveredEvent(onum5, reason5, ref_opt5, occ5),
    )
  assert_json_equal(f5, raw5, enc5)

  // 6. ordering.refund-granted.json
  let f6 = "events/ordering.refund-granted.json"
  let raw6 = read_sample(f6)
  let assert Ok(bil_ports.RefundGrantedIn(..)) =
    bil_events.decode_refund_granted(raw6)
  let #(id6, onum6, rec6, occ6) = decode_refund_granted_full(raw6)
  let #(_, _, enc6) =
    ord_events.encode_event(id6, RefundGrantedEvent(onum6, rec6, occ6))
  assert_json_equal(f6, raw6, enc6)

  // 7. billing.payment-authorized.json
  let f7 = "events/billing.payment-authorized.json"
  let raw7 = read_sample(f7)
  let assert Ok(ord_ports.PaymentAuthorizedIn(
    event_id: id7,
    order_number: onum7,
    authorized_cents: amt7,
    occurred_at: occ7,
  )) = ord_events.decode_payment_authorized(raw7)
  let #(_, _, enc7) =
    bil_events.encode_event(id7, PaymentAuthorizedEvent(onum7, amt7, occ7))
  assert_json_equal(f7, raw7, enc7)

  // 8. billing.payment-declined.json
  let f8 = "events/billing.payment-declined.json"
  let raw8 = read_sample(f8)
  let assert Ok(ord_ports.PaymentDeclinedIn(
    event_id: id8,
    order_number: onum8,
    reason: r8,
    occurred_at: occ8,
  )) = ord_events.decode_payment_declined(raw8)
  let assert Ok(ntf_ports.PaymentDeclinedIn(..)) =
    ntf_sub.decode_payment_declined(raw8)
  let #(_, _, enc8) =
    bil_events.encode_event(id8, PaymentDeclinedEvent(onum8, r8, occ8))
  assert_json_equal(f8, raw8, enc8)

  // 9. billing.payment-lapsed.json
  let f9 = "events/billing.payment-lapsed.json"
  let raw9 = read_sample(f9)
  let assert Ok(ord_ports.PaymentLapsedIn(
    event_id: id9,
    order_number: onum9,
    occurred_at: occ9,
  )) = ord_events.decode_payment_lapsed(raw9)
  let #(_, _, enc9) =
    bil_events.encode_event(id9, PaymentLapsedEvent(onum9, occ9))
  assert_json_equal(f9, raw9, enc9)

  // 10. billing.payment-captured.json
  let f10 = "events/billing.payment-captured.json"
  let raw10 = read_sample(f10)
  let assert Ok(ord_ports.PaymentCapturedIn(
    event_id: id10,
    order_number: onum10,
    captured_cents: cap10,
    released_cents: rel10,
    occurred_at: occ10,
  )) = ord_events.decode_payment_captured(raw10)
  let #(_, _, enc10) =
    bil_events.encode_event(
      id10,
      PaymentCapturedEvent(onum10, cap10, rel10, occ10),
    )
  assert_json_equal(f10, raw10, enc10)

  // 11. billing.payment-voided.json
  let f11 = "events/billing.payment-voided.json"
  let raw11 = read_sample(f11)
  let assert Ok(ord_ports.PaymentVoidedIn(
    event_id: id11,
    order_number: onum11,
    released_cents: rel11,
    occurred_at: occ11,
  )) = ord_events.decode_payment_voided(raw11)
  let #(_, _, enc11) =
    bil_events.encode_event(id11, PaymentVoidedEvent(onum11, rel11, occ11))
  assert_json_equal(f11, raw11, enc11)

  // 12. billing.payment-refunded.json
  let f12 = "events/billing.payment-refunded.json"
  let raw12 = read_sample(f12)
  let assert Ok(ord_ports.PaymentRefundedIn(
    event_id: id12,
    order_number: onum12,
    refund_reference: ref12,
    amount_cents: amt12,
    occurred_at: occ12,
  )) = ord_events.decode_payment_refunded(raw12)
  let assert Ok(ntf_ports.PaymentRefundedIn(..)) =
    ntf_sub.decode_payment_refunded(raw12)
  let cum12 = decode_cumulative_refunded(raw12)
  let #(_, _, enc12) =
    bil_events.encode_event(
      id12,
      PaymentRefundedEvent(onum12, ref12, amt12, cum12, occ12),
    )
  assert_json_equal(f12, raw12, enc12)

  // 13. shipping.shipment-picked.json
  let f13 = "events/shipping.shipment-picked.json"
  let raw13 = read_sample(f13)
  let assert Ok(ord_ports.ShipmentPickedIn(
    event_id: id13,
    order_number: onum13,
    lines: _,
    occurred_at: occ13,
  )) = ord_events.decode_shipment_picked(raw13)
  let picked_ordered = decode_shipment_picked_lines_ordered(raw13)
  let #(_, _, enc13) =
    shp_events.encode_event(
      id13,
      ShipmentPickedEvent(onum13, picked_ordered, occ13),
    )
  assert_json_equal(f13, raw13, enc13)

  // 14. shipping.shipment-unfulfillable.json
  let f14 = "events/shipping.shipment-unfulfillable.json"
  let raw14 = read_sample(f14)
  let assert Ok(ord_ports.ShipmentUnfulfillableIn(
    event_id: id14,
    order_number: onum14,
    occurred_at: occ14,
  )) = ord_events.decode_shipment_unfulfillable(raw14)
  let #(_, _, enc14) =
    shp_events.encode_event(id14, ShipmentUnfulfillableEvent(onum14, occ14))
  assert_json_equal(f14, raw14, enc14)

  // 15. shipping.shipment-dispatched.json
  let f15 = "events/shipping.shipment-dispatched.json"
  let raw15 = read_sample(f15)
  let assert Ok(ord_ports.ShipmentDispatchedIn(
    event_id: id15,
    order_number: onum15,
    carrier_id: cid15,
    tracking_number: tn15,
    handed_over_at: ho15,
    occurred_at: occ15,
  )) = ord_events.decode_shipment_dispatched(raw15)
  let assert Ok(ntf_ports.ShipmentDispatchedIn(..)) =
    ntf_sub.decode_shipment_dispatched(raw15)
  let #(_, _, enc15) =
    shp_events.encode_event(
      id15,
      ShipmentDispatchedEvent(onum15, cid15, tn15, ho15, occ15),
    )
  assert_json_equal(f15, raw15, enc15)

  // 16. shipping.shipment-delivered.json
  let f16 = "events/shipping.shipment-delivered.json"
  let raw16 = read_sample(f16)
  let assert Ok(ord_ports.ShipmentDeliveredIn(
    event_id: id16,
    order_number: onum16,
    delivered_at: del16,
    occurred_at: occ16,
  )) = ord_events.decode_shipment_delivered(raw16)
  let assert Ok(ntf_ports.ShipmentDeliveredIn(..)) =
    ntf_sub.decode_shipment_delivered(raw16)
  let #(_, _, enc16) =
    shp_events.encode_event(id16, ShipmentDeliveredEvent(onum16, del16, occ16))
  assert_json_equal(f16, raw16, enc16)

  // 17. shipping.delivery-failed.json
  let f17 = "events/shipping.delivery-failed.json"
  let raw17 = read_sample(f17)
  let assert Ok(ord_ports.DeliveryFailedIn(
    event_id: id17,
    order_number: onum17,
    failure_reason: fr17,
    occurred_at: occ17,
  )) = ord_events.decode_delivery_failed(raw17)
  let shp_fr17 = case fr17 {
    RecipientAbsent -> shipment.RecipientAbsent
    ParcelDamaged -> shipment.ParcelDamaged
    ParcelLost -> shipment.ParcelLost
  }
  let #(_, _, enc17) =
    shp_events.encode_event(id17, DeliveryFailedEvent(onum17, shp_fr17, occ17))
  assert_json_equal(f17, raw17, enc17)

  [
    f1,
    f2,
    f2b,
    f3,
    f4,
    f5,
    f6,
    f7,
    f8,
    f9,
    f10,
    f11,
    f12,
    f13,
    f14,
    f15,
    f16,
    f17,
  ]
}

// ============================================================================
// 2. All 6 Internal HTTP Request & Response Samples
// ============================================================================

fn verify_internal_http_samples() -> List(String) {
  // 18. http/ordering-place-order-request.json
  let f18 = "http/ordering-place-order-request.json"
  let raw18 = read_sample(f18)
  let assert Ok(place_body) = ord_http.decode_place_order_body(raw18)
  assert place_body.delivery_note == None
  let enc18 = ord_http.encode_place_order_body(place_body) |> json.to_string
  assert_json_equal(f18, raw18, enc18)

  // 18b. http/ordering-place-order-request-with-note.json
  let f18b = "http/ordering-place-order-request-with-note.json"
  let raw18b = read_sample(f18b)
  let assert Ok(place_body_note) = ord_http.decode_place_order_body(raw18b)
  assert place_body_note.delivery_note == Some("Leave by the back gate")
  let enc18b =
    ord_http.encode_place_order_body(place_body_note) |> json.to_string
  assert_json_equal(f18b, raw18b, enc18b)

  // 18c. http/ordering-place-order-request-null-note.json -> treated identically to omitted (incl. fingerprint!)
  let f18c = "http/ordering-place-order-request-null-note.json"
  let raw18c = read_sample(f18c)
  let assert Ok(place_body_null) = ord_http.decode_place_order_body(raw18c)
  assert place_body_null == place_body
  assert ord_fp.place_order(
      place_body_null.delivery_date,
      place_body_null.delivery_address,
      place_body_null.delivery_note,
      place_body_null.lines,
    )
    == ord_fp.place_order(
      place_body.delivery_date,
      place_body.delivery_address,
      place_body.delivery_note,
      place_body.lines,
    )
  let enc18c =
    ord_http.encode_place_order_body(place_body_null) |> json.to_string
  assert_json_equal(f18c, raw18, enc18c)

  // 19. http/ordering-placed-order-response.json
  let f19 = "http/ordering-placed-order-response.json"
  let raw19 = read_sample(f19)
  let ord19 = decode_placed_order_response(raw19)
  let enc19 = ord_http.encode_placed_order(ord19) |> json.to_string
  assert_json_equal(f19, raw19, enc19)

  // 19b. http/ordering-placed-order-response-with-note.json
  let f19b = "http/ordering-placed-order-response-with-note.json"
  let raw19b = read_sample(f19b)
  let ord19b = decode_placed_order_response(raw19b)
  assert ord19b.delivery_note == Some("Leave by the back gate")
  let enc19b = ord_http.encode_placed_order(ord19b) |> json.to_string
  assert_json_equal(f19b, raw19b, enc19b)

  // 20. http/ordering-order-view-delivered.json
  let f20 = "http/ordering-order-view-delivered.json"
  let raw20 = read_sample(f20)
  let #(ord20, now20) = decode_order_view_delivered(raw20)
  let enc20 = ord_http.encode_order_view(ord20, now20) |> json.to_string
  assert_json_equal(f20, raw20, enc20)

  // 20b. http/ordering-order-view-with-note.json
  let f20b = "http/ordering-order-view-with-note.json"
  let raw20b = read_sample(f20b)
  let #(ord20b, now20b) = decode_order_view_delivered(raw20b)
  assert ord20b.delivery_note == Some("Leave by the back gate")
  let enc20b = ord_http.encode_order_view(ord20b, now20b) |> json.to_string
  assert_json_equal(f20b, raw20b, enc20b)

  // 21. http/billing-attempt-authorized.json
  let f21 = "http/billing-attempt-authorized.json"
  let raw21 = read_sample(f21)
  let summary21 = decode_attempt_summary(raw21)
  let enc21 = bil_http.encode_attempt_summary(summary21) |> json.to_string
  assert_json_equal(f21, raw21, enc21)

  // 22. http/shipping-picking-list.json
  let f22 = "http/shipping-picking-list.json"
  let raw22 = read_sample(f22)
  let shipments22 = decode_picking_list(raw22)
  let enc22 = shp_http.encode_picking_list(shipments22) |> json.to_string
  assert_json_equal(f22, raw22, enc22)

  // 22b. http/shipping-picking-list-with-note.json
  let f22b = "http/shipping-picking-list-with-note.json"
  let raw22b = read_sample(f22b)
  let shipments22b = decode_picking_list(raw22b)
  let enc22b = shp_http.encode_picking_list(shipments22b) |> json.to_string
  assert_json_equal(f22b, raw22b, enc22b)

  // 23. http/shipping-picking-result-request.json
  let f23 = "http/shipping-picking-result-request.json"
  let raw23 = read_sample(f23)
  let assert Ok(pick_lines) = shp_http.decode_picking_result_body(raw23)
  let enc23 = shp_http.encode_picking_result_body(pick_lines) |> json.to_string
  assert_json_equal(f23, raw23, enc23)

  [f18, f18b, f18c, f19, f19b, f20, f20b, f21, f22, f22b, f23]
}

// ============================================================================
// 3. All 5 Payment Provider HTTP Samples
// ============================================================================

fn verify_provider_http_samples() -> List(String) {
  let req_samples = [
    #("http/provider-authorize-request.json", "ATT-O-1001-2"),
    #("http/provider-capture-request.json", "CAP-O-1001"),
    #("http/provider-void-request.json", "VOID-O-1002"),
    #("http/provider-payout-request.json", "REF-1"),
  ]
  list.each(req_samples, fn(pair) {
    let #(file, id) = pair
    let raw = read_sample(file)
    let assert Ok(instr) = simulator.decode_instruction_request(id, raw)
    let enc = simulator.encode_instruction_request(instr) |> json.to_string
    assert_json_equal(file, raw, enc)
  })

  let f28 = "http/provider-reply-accepted.json"
  let raw28 = read_sample(f28)
  let assert Ok(#(id28, reply28)) = simulator.decode_instruction_reply(raw28)
  let enc28 =
    simulator.encode_instruction_reply(id28, reply28) |> json.to_string
  assert_json_equal(f28, raw28, enc28)

  [
    "http/provider-authorize-request.json",
    "http/provider-capture-request.json",
    "http/provider-void-request.json",
    "http/provider-payout-request.json",
    f28,
  ]
}

// ============================================================================
// 4. All 8 Refusal Samples
// ============================================================================

fn verify_refusal_samples() -> List(String) {
  // 29. refusal-request-unreadable.json
  let f29 = "http/refusal-request-unreadable.json"
  let raw29 = read_sample(f29)
  let assert Ok("request-unreadable") = decode_refusal_code(raw29)
  assert_json_equal(
    f29,
    raw29,
    response.refusal(400, "request-unreadable").body,
  )

  // 30. refusal-unsupported-media-type.json
  let f30 = "http/refusal-unsupported-media-type.json"
  let raw30 = read_sample(f30)
  let assert Ok("unsupported-media-type") = decode_refusal_code(raw30)
  assert_json_equal(
    f30,
    raw30,
    response.refusal(415, "unsupported-media-type").body,
  )

  // 31. refusal-below-minimum-order-value.json
  let f31 = "http/refusal-below-minimum-order-value.json"
  let raw31 = read_sample(f31)
  let assert Ok(#("below-minimum-order-value", est31, min31)) =
    json.parse(raw31, {
      use code <- decode.field("refusal", decode.string)
      use est <- decode.field("estimated_merchandise_total_cents", decode.int)
      use min <- decode.field("minimum_cents", decode.int)
      decode.success(#(code, est, min))
    })
  let enc31 =
    ord_http.place_failure_response(
      Refusal(ord_uc.PlaceInvalid(BelowMinimumOrderValue(est31, min31))),
    ).body
  assert_json_equal(f31, raw31, enc31)

  // 32. refusal-order-request-invalid.json
  let f32 = "http/refusal-order-request-invalid.json"
  let raw32 = read_sample(f32)
  let assert Ok(#("order-request-invalid", vs32)) =
    json.parse(raw32, {
      use code <- decode.field("refusal", decode.string)
      let vd = {
        use v <- decode.field("violation", decode.string)
        use pc <- decode.field("product_code", decode.string)
        decode.success(#(v, pc))
      }
      use vs <- decode.field("violations", decode.list(vd))
      decode.success(#(code, vs))
    })
  let mapped32 =
    list.map(vs32, fn(pair) {
      let assert #("weight-out-of-bounds", pc) = pair
      WeightOutOfBounds(pc)
    })
  let enc32 =
    ord_http.place_failure_response(
      Refusal(ord_uc.PlaceInvalid(OrderRequestInvalid(mapped32))),
    ).body
  assert_json_equal(f32, raw32, enc32)

  // 33. refusal-order-cut-off-reached.json
  let f33 = "http/refusal-order-cut-off-reached.json"
  let raw33 = read_sample(f33)
  let assert Ok(#("order-cut-off-reached", co_str33)) =
    json.parse(raw33, {
      use code <- decode.field("refusal", decode.string)
      use co <- decode.field("order_cut_off", decode.string)
      decode.success(#(code, co))
    })
  let assert Ok(co33) = timestamp.parse(co_str33)
  let enc33 =
    ord_http.cancel_failure_response(
      Refusal(ord_uc.CancelFailed(CancelCutOffReached(co33))),
    ).body
  assert_json_equal(f33, raw33, enc33)

  // 34. refusal-outside-refund-window.json
  let f34 = "http/refusal-outside-refund-window.json"
  let raw34 = read_sample(f34)
  let assert Ok(#("outside-refund-window", from_s34, to_s34)) =
    json.parse(raw34, {
      use code <- decode.field("refusal", decode.string)
      let wd = {
        use f <- decode.field("from", decode.string)
        use t <- decode.field("to", decode.string)
        decode.success(#(f, t))
      }
      use #(f, t) <- decode.field("window", wd)
      decode.success(#(code, f, t))
    })
  let assert Ok(from34) = timestamp.parse(from_s34)
  let assert Ok(to34) = timestamp.parse(to_s34)
  let enc34 =
    ord_http.refund_failure_response(
      Refusal(ord_uc.LineRefundFailed(OutsideRefundWindow(from34, to34))),
    ).body
  assert_json_equal(f34, raw34, enc34)

  // 35. refusal-picking-result-invalid.json
  let f35 = "http/refusal-picking-result-invalid.json"
  let raw35 = read_sample(f35)
  let assert Ok(#("picking-result-invalid", vs35)) =
    json.parse(raw35, {
      use code <- decode.field("refusal", decode.string)
      let vd = {
        use v <- decode.field("violation", decode.string)
        use pc <- decode.field("product_code", decode.string)
        use u <- decode.field("upper_weight_limit_grams", decode.int)
        decode.success(#(v, pc, u))
      }
      use vs <- decode.field("violations", decode.list(vd))
      decode.success(#(code, vs))
    })
  let mapped35 =
    list.map(vs35, fn(t) {
      let assert #("weight-out-of-bounds", pc, u) = t
      shipment.WeightOutOfBounds(pc, u)
    })
  let enc35 =
    shp_http.pick_failure_response(
      Refusal(shp_uc.PickFailed(PickingResultInvalid(mapped35))),
    ).body
  assert_json_equal(f35, raw35, enc35)

  // 36. refusal-picking-result-unreadable.json
  let f36 = "http/refusal-picking-result-unreadable.json"
  let raw36 = read_sample(f36)
  let assert Ok(#("picking-result-unreadable", ps36)) =
    json.parse(raw36, {
      use code <- decode.field("refusal", decode.string)
      let pd = {
        use p <- decode.field("problem", decode.string)
        use pos <- decode.field("line_position", decode.int)
        decode.success(#(p, pos))
      }
      use ps <- decode.field("problems", decode.list(pd))
      decode.success(#(code, ps))
    })
  let mapped36 =
    list.map(ps36, fn(pair) {
      let assert #("product-code-blank", pos) = pair
      ProductCodeBlank(pos)
    })
  let enc36 =
    shp_http.pick_failure_response(
      Refusal(shp_uc.PickFailed(PickingResultUnreadable(mapped36))),
    ).body
  assert_json_equal(f36, raw36, enc36)

  // 32b. refusal-order-request-invalid-delivery-note.json
  let f32b = "http/refusal-order-request-invalid-delivery-note.json"
  let raw32b = read_sample(f32b)
  let assert Ok(#("order-request-invalid", vs32b)) =
    json.parse(raw32b, {
      use code <- decode.field("refusal", decode.string)
      let vd = {
        use v <- decode.field("violation", decode.string)
        use field <- decode.field("field", decode.string)
        decode.success(#(v, field))
      }
      use vs <- decode.field("violations", decode.list(vd))
      decode.success(#(code, vs))
    })
  assert vs32b == [#("delivery-note-invalid", "delivery_note")]
  let enc32b =
    ord_http.place_failure_response(
      Refusal(ord_uc.PlaceInvalid(OrderRequestInvalid([DeliveryNoteInvalid]))),
    ).body
  assert_json_equal(f32b, raw32b, enc32b)

  [f29, f30, f31, f32, f32b, f33, f34, f35, f36]
}

// ============================================================================
// Sample Decoders for Full Lossless Re-Encoding Verification
// ============================================================================

fn empty_payment() -> PaymentFacts {
  PaymentFacts(PaymentOpen, None, None, None, None)
}

fn decode_refusal_code(raw: String) -> Result(String, json.DecodeError) {
  json.parse(raw, {
    use c <- decode.field("refusal", decode.string)
    decode.success(c)
  })
}

fn parse_cancel_reason(raw: String) -> types.CancellationReason {
  case raw {
    "customer-request" -> CustomerRequest
    "payment-lapsed" -> PaymentLapsed
    "shipment-unfulfillable" -> ShipmentUnfulfillable
    _ -> panic as "unknown cancellation_reason"
  }
}

fn req_qty_decoder() -> decode.Decoder(types.RequestedQuantity) {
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
}

fn picked_qty_decoder() -> decode.Decoder(types.PickedQuantity) {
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
}

fn address_decoder() -> decode.Decoder(DeliveryAddress) {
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

fn decode_order_placed_full(raw: String) -> #(String, Order) {
  let line_d = {
    use code <- decode.field("product_code", decode.string)
    use name <- decode.field("product_name", decode.string)
    use sm_s <- decode.field("selling_method", decode.string)
    use rq <- decode.field("requested_quantity", req_qty_decoder())
    use price <- decode.field("agreed_price_cents", decode.int)
    use est <- decode.field("estimated_amount_cents", decode.int)
    let assert Ok(sm) = types.parse_selling_method(sm_s)
    decode.success(OrderLine(
      product_code: code,
      product_name: name,
      selling_method: sm,
      requested_quantity: rq,
      agreed_price_cents: price,
      estimated_amount_cents: est,
      picked_quantity: None,
      final_amount_cents: None,
    ))
  }
  let data_d = {
    use cid <- decode.field("customer_id", decode.string)
    use email <- decode.field("customer_email", decode.string)
    use dd_s <- decode.field("delivery_date", decode.string)
    use co_s <- decode.field("order_cut_off", decode.string)
    use addr <- decode.field("delivery_address", address_decoder())
    use lines <- decode.field("lines", decode.list(line_d))
    use fee <- decode.field("delivery_fee_cents", decode.int)
    use est_t <- decode.field("estimated_total_cents", decode.int)
    use max_t <- decode.field("maximum_total_cents", decode.int)
    decode.success(#(cid, email, dd_s, co_s, addr, lines, fee, est_t, max_t))
  }
  let assert Ok(env) =
    event_envelope.decode_envelope(raw, "order-placed", data_d)
  let #(cid, email, dd_s, co_s, addr, lines, fee, est_t, max_t) = env.data
  let assert Ok(dd) = calendar.parse(dd_s)
  let assert Ok(co) = timestamp.parse(co_s)
  let ord =
    Order(
      order_number: env.order_number,
      customer_id: cid,
      customer_email: email,
      placed_at: env.occurred_at,
      delivery_date: dd,
      delivery_address: addr,
      delivery_note: None,
      order_cut_off: co,
      lines:,
      delivery_fee_cents: fee,
      estimated_merchandise_total_cents: est_t - fee,
      estimated_total_cents: est_t,
      maximum_merchandise_total_cents: max_t - fee,
      maximum_total_cents: max_t,
      stage: order.AwaitingPayment,
      payment: empty_payment(),
      refunds: [],
      history: [],
    )
  #(env.event_id, ord)
}

fn decode_finalized_totals(raw: String) -> #(Int, Int) {
  let d = {
    use fee <- decode.field("delivery_fee_cents", decode.int)
    use merch <- decode.field("final_merchandise_total_cents", decode.int)
    decode.success(#(fee, merch))
  }
  let assert Ok(env) =
    event_envelope.decode_envelope(raw, "order-total-finalized", d)
  env.data
}

fn decode_undelivered_refund_ref(
  raw: String,
  amt: Int,
) -> option.Option(#(String, Int)) {
  let ref_d = {
    use r <- decode.field("reference", decode.string)
    decode.success(r)
  }
  let d = {
    use opt <- decode.optional_field("refund", None, decode.optional(ref_d))
    decode.success(opt)
  }
  let assert Ok(env) =
    event_envelope.decode_envelope(raw, "order-undelivered", d)
  case env.data {
    Some(r) -> Some(#(r, amt))
    None -> None
  }
}

fn decode_refund_granted_full(
  raw: String,
) -> #(String, String, RefundRecord, timestamp.Timestamp) {
  let d = {
    use ref_id <- decode.field("refund_reference", decode.string)
    use amt <- decode.field("amount_cents", decode.int)
    use cause_s <- decode.field("cause", decode.string)
    use pc_opt <- decode.optional_field(
      "product_code",
      None,
      decode.optional(decode.string),
    )
    use rr_opt <- decode.optional_field(
      "refund_reason",
      None,
      decode.optional(decode.string),
    )
    decode.success(#(ref_id, amt, cause_s, pc_opt, rr_opt))
  }
  let assert Ok(env) = event_envelope.decode_envelope(raw, "refund-granted", d)
  let #(ref_id, amt, cause_s, pc_opt, rr_opt) = env.data
  let cause = case cause_s, pc_opt, rr_opt {
    "delivery-refund", _, _ -> DeliveryRefund
    "line-refund", Some(pc), Some(rr_s) -> {
      let assert Ok(rr) = types.parse_refund_reason(rr_s)
      LineRefund(product_code: pc, reason: rr)
    }
    _, _, _ -> panic as "invalid refund-granted cause"
  }
  let rec =
    RefundRecord(
      reference: ref_id,
      amount_cents: amt,
      cause:,
      granted_at: env.occurred_at,
      stage: RefundGranted,
    )
  #(env.event_id, env.order_number, rec, env.occurred_at)
}

fn decode_cumulative_refunded(raw: String) -> Int {
  let d = {
    use cum <- decode.field("cumulative_refunded_cents", decode.int)
    decode.success(cum)
  }
  let assert Ok(env) =
    event_envelope.decode_envelope(raw, "payment-refunded", d)
  env.data
}

fn decode_shipment_picked_lines_ordered(
  raw: String,
) -> List(#(String, shipment.Quantity)) {
  let qty_d =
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
  let line_d = {
    use code <- decode.field("product_code", decode.string)
    use q <- decode.field("picked_quantity", qty_d)
    decode.success(#(code, q))
  }
  let d = {
    use lines <- decode.field("lines", decode.list(line_d))
    decode.success(lines)
  }
  let assert Ok(env) = event_envelope.decode_envelope(raw, "shipment-picked", d)
  env.data
}

fn decode_placed_order_response(raw: String) -> Order {
  let line_d = {
    use code <- decode.field("product_code", decode.string)
    use name <- decode.field("product_name", decode.string)
    use rq <- decode.field("requested_quantity", req_qty_decoder())
    use price <- decode.field("agreed_price_cents", decode.int)
    use est <- decode.field("estimated_amount_cents", decode.int)
    let sm = case rq {
      RequestedGrams(_) -> Weighed
      RequestedPieces(_) -> Unit
    }
    decode.success(OrderLine(
      product_code: code,
      product_name: name,
      selling_method: sm,
      requested_quantity: rq,
      agreed_price_cents: price,
      estimated_amount_cents: est,
      picked_quantity: None,
      final_amount_cents: None,
    ))
  }
  let root = {
    use onum <- decode.field("order_number", decode.string)
    use delivery_note <- decode.optional_field(
      "delivery_note",
      None,
      decode.optional(decode.string),
    )
    use lines <- decode.field("lines", decode.list(line_d))
    use fee <- decode.field("delivery_fee_cents", decode.int)
    use est_t <- decode.field("estimated_total_cents", decode.int)
    use max_t <- decode.field("maximum_total_cents", decode.int)
    use co_s <- decode.field("order_cut_off", decode.string)
    decode.success(#(onum, delivery_note, lines, fee, est_t, max_t, co_s))
  }
  let assert Ok(#(onum, delivery_note, lines, fee, est_t, max_t, co_s)) =
    json.parse(raw, root)
  let assert Ok(co) = timestamp.parse(co_s)
  let assert Ok(dummy_dd19) = calendar.parse("2026-03-04")
  Order(
    order_number: onum,
    customer_id: "",
    customer_email: "",
    placed_at: co,
    delivery_date: dummy_dd19,
    delivery_address: DeliveryAddress("", "", "", ""),
    delivery_note:,
    order_cut_off: co,
    lines:,
    delivery_fee_cents: fee,
    estimated_merchandise_total_cents: est_t - fee,
    estimated_total_cents: est_t,
    maximum_merchandise_total_cents: max_t - fee,
    maximum_total_cents: max_t,
    stage: order.AwaitingPayment,
    payment: empty_payment(),
    refunds: [],
    history: [],
  )
}

fn decode_order_view_delivered(raw: String) -> #(Order, timestamp.Timestamp) {
  let line_d = {
    use code <- decode.field("product_code", decode.string)
    use name <- decode.field("product_name", decode.string)
    use rq <- decode.field("requested_quantity", req_qty_decoder())
    use price <- decode.field("agreed_price_cents", decode.int)
    use est <- decode.field("estimated_amount_cents", decode.int)
    use pq <- decode.optional_field(
      "picked_quantity",
      None,
      decode.optional(picked_qty_decoder()),
    )
    use fa <- decode.optional_field(
      "final_amount_cents",
      None,
      decode.optional(decode.int),
    )
    let sm = case rq {
      RequestedGrams(_) -> Weighed
      RequestedPieces(_) -> Unit
    }
    decode.success(OrderLine(
      product_code: code,
      product_name: name,
      selling_method: sm,
      requested_quantity: rq,
      agreed_price_cents: price,
      estimated_amount_cents: est,
      picked_quantity: pq,
      final_amount_cents: fa,
    ))
  }
  let totals_d = {
    use fee <- decode.field("delivery_fee_cents", decode.int)
    use est <- decode.field("estimated_total_cents", decode.int)
    use max <- decode.field("maximum_total_cents", decode.int)
    use fin <- decode.field("final_total_cents", decode.int)
    decode.success(#(fee, est, max, fin))
  }
  let pay_d = {
    use st <- decode.field("status", decode.string)
    use dr <- decode.optional_field(
      "latest_decline_reason",
      None,
      decode.optional(decode.string),
    )
    use auth <- decode.optional_field(
      "authorized_cents",
      None,
      decode.optional(decode.int),
    )
    use cap <- decode.optional_field(
      "captured_cents",
      None,
      decode.optional(decode.int),
    )
    use rel <- decode.optional_field(
      "released_cents",
      None,
      decode.optional(decode.int),
    )
    decode.success(#(st, dr, auth, cap, rel))
  }
  let ship_d = {
    use cid <- decode.field("carrier_id", decode.string)
    use tn <- decode.field("tracking_number", decode.string)
    use del_s <- decode.field("delivered_at", decode.string)
    decode.success(#(cid, tn, del_s))
  }
  let ref_d = {
    use ref_id <- decode.field("reference", decode.string)
    use amt <- decode.field("amount_cents", decode.int)
    use pc <- decode.field("product_code", decode.string)
    use rr_s <- decode.field("reason", decode.string)
    use st <- decode.field("stage", decode.string)
    decode.success(#(ref_id, amt, pc, rr_s, st))
  }
  let hist_d = {
    use ev <- decode.field("event", decode.string)
    use ts_s <- decode.field("occurred_at", decode.string)
    decode.success(#(ev, ts_s))
  }
  let root = {
    use onum <- decode.field("order_number", decode.string)
    use dd_s <- decode.field("delivery_date", decode.string)
    use addr <- decode.field("delivery_address", address_decoder())
    use dn <- decode.optional_field(
      "delivery_note",
      None,
      decode.optional(decode.string),
    )
    use co_s <- decode.field("order_cut_off", decode.string)
    use lines <- decode.field("lines", decode.list(line_d))
    use totals <- decode.field("totals", totals_d)
    use pay <- decode.field("payment", pay_d)
    use ship <- decode.field("shipment", ship_d)
    use refs <- decode.field("refunds", decode.list(ref_d))
    use hist <- decode.field("history", decode.list(hist_d))
    use latest_s <- decode.field("latest_event_at", decode.string)
    decode.success(#(
      #(onum, dd_s, addr, dn, co_s),
      lines,
      totals,
      pay,
      ship,
      refs,
      hist,
      latest_s,
    ))
  }
  let assert Ok(#(
    #(onum, dd_s, addr, dn, co_s),
    lines,
    #(fee, est, max, fin),
    #(pay_st_s, dr, auth, cap, rel),
    #(cid, tn, del_s),
    refs_raw,
    hist_raw,
    latest_s,
  )) = json.parse(raw, root)
  let assert Ok(dd) = calendar.parse(dd_s)
  let assert Ok(co) = timestamp.parse(co_s)
  let assert Ok(del_ts) = timestamp.parse(del_s)
  let assert Ok(latest_ts) = timestamp.parse(latest_s)
  let pay_st = case pay_st_s {
    "open" -> PaymentOpen
    "authorized" -> PaymentAuthorized
    "captured" -> PaymentCaptured
    "voided" -> PaymentVoided
    "closed-at-zero" -> PaymentClosedAtZero
    _ -> panic as "unknown payment status"
  }
  let refunds =
    list.map(refs_raw, fn(r) {
      let #(ref_id, amt, pc, rr_s, st_s) = r
      let reason = case types.parse_refund_reason(rr_s) {
        Ok(rr) -> rr
        Error(Nil) -> PoorQuality
      }
      let stage = case st_s {
        "paid" -> RefundPaid(latest_ts)
        _ -> RefundGranted
      }
      RefundRecord(
        reference: ref_id,
        amount_cents: amt,
        cause: LineRefund(product_code: pc, reason:),
        granted_at: latest_ts,
        stage:,
      )
    })
  let history =
    list.map(hist_raw, fn(h) {
      let #(ev, ts_s) = h
      let assert Ok(ts) = timestamp.parse(ts_s)
      HistoryEntry(event: ev, occurred_at: ts)
    })
  let ord =
    Order(
      order_number: onum,
      customer_id: "CUST-1",
      customer_email: "ada@example.com",
      placed_at: co,
      delivery_date: dd,
      delivery_address: addr,
      delivery_note: dn,
      order_cut_off: co,
      lines:,
      delivery_fee_cents: fee,
      estimated_merchandise_total_cents: est - fee,
      estimated_total_cents: est,
      maximum_merchandise_total_cents: max - fee,
      maximum_total_cents: max,
      stage: Delivered(
        confirmed_at: co,
        final_merchandise_total_cents: fin - fee,
        final_total_cents: fin,
        carrier_id: cid,
        tracking_number: tn,
        handed_over_at: del_ts,
        delivered_at: del_ts,
      ),
      payment: PaymentFacts(
        status: pay_st,
        latest_decline_reason: dr,
        authorized_cents: auth,
        captured_cents: cap,
        released_cents: rel,
      ),
      refunds:,
      history:,
    )
  #(ord, latest_ts)
}

fn decode_attempt_summary(raw: String) -> AttemptSummary {
  let d = {
    use onum <- decode.field("order_number", decode.string)
    use st <- decode.field("attempt_status", decode.string)
    use auth <- decode.optional_field(
      "authorized_cents",
      None,
      decode.optional(decode.int),
    )
    use dr <- decode.optional_field(
      "decline_reason",
      None,
      decode.optional(decode.string),
    )
    decode.success(AttemptSummary(
      order_number: onum,
      attempt_status: st,
      authorized_cents: auth,
      decline_reason: dr,
    ))
  }
  let assert Ok(summary) = json.parse(raw, d)
  summary
}

fn decode_picking_list(raw: String) -> List(Shipment) {
  let qty_d =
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
  let line_d = {
    use pc <- decode.field("product_code", decode.string)
    use pn <- decode.field("product_name", decode.string)
    use rq <- decode.field("requested_quantity", qty_d)
    use upper <- decode.field(
      "upper_weight_limit_grams",
      decode.optional(decode.int),
    )
    decode.success(#(pc, pn, rq, upper))
  }
  let ship_d = {
    use onum <- decode.field("order_number", decode.string)
    use dd_s <- decode.field("delivery_date", decode.string)
    use dn <- decode.optional_field(
      "delivery_note",
      None,
      decode.optional(decode.string),
    )
    use lines <- decode.field("lines", decode.list(line_d))
    decode.success(#(onum, dd_s, dn, lines))
  }
  let root = {
    use shipments <- decode.field("shipments", decode.list(ship_d))
    decode.success(shipments)
  }
  let assert Ok(raw_shipments) = json.parse(raw, root)
  let assert Ok(dummy_ts) = timestamp.parse("2026-03-03T20:00:00Z")
  list.map(raw_shipments, fn(s) {
    let #(onum, dd_s, dn, raw_lines) = s
    let assert Ok(dd) = calendar.parse(dd_s)
    let lines =
      list.map(raw_lines, fn(l) {
        let #(pc, pn, rq, upper_expected) = l
        let sm = case rq {
          Grams(_) -> shipment.Weighed
          Pieces(_) -> shipment.Unit
        }
        let sl =
          ShipmentLine(
            product_code: pc,
            product_name: pn,
            selling_method: sm,
            requested_quantity: rq,
            picked_quantity: None,
          )
        // Verify computed upper_weight_limit_grams matches golden sample!
        assert shipment.upper_weight_limit_grams(sl) == upper_expected
        sl
      })
    Shipment(
      order_number: onum,
      delivery_date: dd,
      order_cut_off: dummy_ts,
      delivery_address: shipment.DeliveryAddress("", "", "", ""),
      delivery_note: dn,
      lines:,
      stage: AwaitingPicking,
    )
  })
}
