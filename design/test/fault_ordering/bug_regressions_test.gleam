//// Regression tests written RED-first for Bugs 1, 2, 3, and 7 on phase/3-design.

import billing/domain/payment.{
  Authorized, Captured, ProviderUnavailable, RefundPaid, Voided,
}
import billing/infra/persistence/store as bil_store
import billing/infra/provider/simulator
import gleam/dict
import gleam/dynamic/decode
import gleam/json
import gleam/list
import gleam/option.{None, Some}
import gleam/string
import httpkit/request.{type Request, Post, Put, Request}
import memstore/bus
import notifications
import notifications/application/ports as ntf_ports
import notifications/domain/recipient
import notifications/infra/persistence/store as ntf_store
import ordering/domain/order
import ordering/domain/types.{
  DeliveryAddress, OnOffer, PaymentAuthorized, Product, RequestedPieces, Unit,
}
import ordering/presentation/http/dto as ord_dto
import shipping/infra/persistence/store as shp_store
import shop.{type Shop}
import timekit/calendar
import timekit/timestamp

@external(erlang, "timeout_test_ffi", "run_with_timeout")
fn run_with_timeout(ms: Int, f: fn() -> a) -> Result(a, String)

fn json_req(
  method: request.Method,
  path: String,
  headers: List(#(String, String)),
  body: String,
) -> Request {
  Request(
    method:,
    path:,
    headers: [#("content-type", "application/json"), ..headers],
    body:,
  )
}

fn setup_placed_order(site: Shop, key: String) -> Nil {
  let _ =
    shop.handle_http(
      site,
      json_req(
        Post,
        "/ordering/products",
        [#("x-merchandiser-id", "M-1"), #("idempotency-key", "ADD-OIL")],
        "{\"code\":\"OIL-OLIV-1L\",\"name\":\"Olive oil\",\"selling_method\":\"unit\",\"price_cents\":890}",
      ),
    )
  let r =
    shop.handle_http(
      site,
      json_req(
        Post,
        "/ordering/orders",
        [
          #("x-customer-id", "CUST-1"),
          #("x-customer-email", "ada@example.com"),
          #("idempotency-key", key),
        ],
        "{\"delivery_date\":\"2026-03-04\",\"delivery_address\":{\"recipient_name\":\"Ada\",\"street_and_number\":\"12 High St\",\"city\":\"London\",\"postcode\":\"SW1A 1AA\"},\"lines\":[{\"product_code\":\"OIL-OLIV-1L\",\"requested_quantity\":{\"pieces\":2}}]}",
      ),
    )
  assert r.status == 201
}

// ============================================================================
// Bug 1: Billing 404 re-issue deferred to next scheduler pass (authorize, capture, void, payout)
// ============================================================================

pub fn bug1_billing_404_reissues_authorize_on_next_scheduler_pass_test() {
  let assert Ok(t0) = timestamp.parse("2026-03-02T10:15:00Z")
  let site = shop.start(t0)
  setup_placed_order(site, "O-AUTH-404")
  let assert Ok(Nil) = shop.settle(site)

  // Initial PUT fails (503, nothing recorded at provider).
  // Tick 1 GET naturally gets 404 (queues reissue without immediate recursion; still 1 PUT sent).
  // Tick 2 re-issues PUT -> provider receives 2nd PUT and returns Accepted!
  simulator.script_instruction(site.billing.provider, "ATT-O-1001-1", [
    ProviderUnavailable("timeout"),
  ])
  let pay =
    shop.handle_http(
      site,
      json_req(
        Post,
        "/billing/payments/O-1001/attempts",
        [#("x-customer-id", "CUST-1"), #("idempotency-key", "PAY-1")],
        "{\"payment_method\":\"pm-1\"}",
      ),
    )
  assert pay.status == 202
  assert list.length(simulator.received_instructions(site.billing.provider))
    == 1

  // Scheduler tick 1: GET returns 404 -> queues reissue, must NOT recurse immediately (still 1 PUT)
  let _ = shop.advance_seconds(site, 10)
  let assert Ok(Nil) = shop.run_scheduled(site)
  let assert Ok(p_after_t1) =
    dict.get(bil_store.snapshot(site.billing.store).payments, "O-1001")
  assert payment.stage_name(p_after_t1.stage) == "awaiting-reply"
  assert list.length(simulator.received_instructions(site.billing.provider))
    == 1

  // Scheduler tick 2: re-issues PUT ATT-O-1001-1 -> 2nd PUT sent -> Authorized!
  let _ = shop.advance_seconds(site, 10)
  let assert Ok(Nil) = shop.run_scheduled(site)
  let assert Ok(p_after_t2) =
    dict.get(bil_store.snapshot(site.billing.store).payments, "O-1001")
  assert p_after_t2.stage == Authorized
  assert list.length(simulator.received_instructions(site.billing.provider))
    == 2
  shop.stop(site)
}

pub fn bug1_billing_404_reissues_void_on_next_scheduler_pass_test() {
  let assert Ok(t0) = timestamp.parse("2026-03-02T10:15:00Z")
  let site = shop.start(t0)
  setup_placed_order(site, "O-VOID-404")
  let assert Ok(Nil) = shop.settle(site)
  let _ =
    shop.handle_http(
      site,
      json_req(
        Post,
        "/billing/payments/O-1001/attempts",
        [#("x-customer-id", "CUST-1"), #("idempotency-key", "PAY-1")],
        "{\"payment_method\":\"pm-1\"}",
      ),
    )
  let assert Ok(Nil) = shop.settle(site)

  simulator.script_instruction(site.billing.provider, "VOID-O-1001", [
    ProviderUnavailable("timeout"),
  ])
  let _ =
    shop.handle_http(
      site,
      Request(
        method: Put,
        path: "/ordering/orders/O-1001/cancellation",
        headers: [#("x-customer-id", "CUST-1"), #("idempotency-key", "CAN-1")],
        body: "",
      ),
    )
  let assert Ok(Nil) = shop.settle(site)

  // Tick 1: GET -> 404 (deferred, no immediate recursion)
  let assert Ok(Nil) = shop.run_scheduled(site)
  let assert Ok(p1) =
    dict.get(bil_store.snapshot(site.billing.store).payments, "O-1001")
  assert payment.stage_name(p1.stage) == "voiding"

  // Tick 2: re-issues PUT VOID-O-1001 -> Voided!
  let assert Ok(Nil) = shop.run_scheduled(site)
  let assert Ok(p2) =
    dict.get(bil_store.snapshot(site.billing.store).payments, "O-1001")
  assert p2.stage == Voided(2270)
  shop.stop(site)
}

pub fn bug1_billing_404_reissues_capture_and_payout_on_next_scheduler_pass_test() {
  let assert Ok(t0) = timestamp.parse("2026-03-02T10:15:00Z")
  let site = shop.start(t0)
  setup_placed_order(site, "O-CAP-404")
  let assert Ok(Nil) = shop.settle(site)
  let _ =
    shop.handle_http(
      site,
      json_req(
        Post,
        "/billing/payments/O-1001/attempts",
        [#("x-customer-id", "CUST-1"), #("idempotency-key", "PAY-1")],
        "{\"payment_method\":\"pm-1\"}",
      ),
    )
  let assert Ok(Nil) = shop.settle(site)

  simulator.script_instruction(site.billing.provider, "CAP-O-1001", [
    ProviderUnavailable("timeout"),
  ])

  let assert Ok(t_pick) = timestamp.parse("2026-03-04T07:40:00Z")
  shop.set_clock(site, t_pick)
  let _ =
    shop.handle_http(
      site,
      json_req(
        Put,
        "/shipping/shipments/O-1001/picking-result",
        [#("x-picker-id", "P-1"), #("idempotency-key", "PK-1")],
        "{\"lines\":[{\"product_code\":\"OIL-OLIV-1L\",\"picked_quantity\":{\"pieces\":2}}]}",
      ),
    )
  let assert Ok(Nil) = shop.settle(site)

  // Tick 1: GET CAP -> 404 -> queued (still capturing)
  let assert Ok(Nil) = shop.run_scheduled(site)
  let assert Ok(pc1) =
    dict.get(bil_store.snapshot(site.billing.store).payments, "O-1001")
  assert payment.stage_name(pc1.stage) == "capturing"

  // Tick 2: re-issues PUT CAP-O-1001 -> Captured!
  let assert Ok(Nil) = shop.run_scheduled(site)
  let assert Ok(pc2) =
    dict.get(bil_store.snapshot(site.billing.store).payments, "O-1001")
  assert pc2.stage == Captured(2270, 0, [])

  // Now test REF-1 payout 404 reissue!
  simulator.script_instruction(site.billing.provider, "REF-1", [
    ProviderUnavailable("timeout"),
  ])
  let assert Ok(t_disp) = timestamp.parse("2026-03-04T08:30:00Z")
  shop.set_clock(site, t_disp)
  let _ =
    shop.handle_http(
      site,
      json_req(
        Put,
        "/shipping/shipments/O-1001/dispatch",
        [#("x-carrier-id", "C-1")],
        "{\"tracking_number\":\"TRACK-404\",\"handed_over_at\":\"2026-03-04T08:30:00Z\"}",
      ),
    )
  let assert Ok(Nil) = shop.settle(site)
  let _ =
    shop.handle_http(
      site,
      json_req(
        Put,
        "/shipping/shipments/O-1001/delivery-outcome",
        [#("x-carrier-id", "C-1")],
        "{\"outcome\":\"failed\",\"failure_reason\":\"parcel-lost\"}",
      ),
    )
  let assert Ok(Nil) = shop.settle(site)

  // Tick 1: GET REF-1 -> 404 -> queued (still pending)
  let assert Ok(Nil) = shop.run_scheduled(site)
  let assert Ok(pr1) =
    dict.get(bil_store.snapshot(site.billing.store).payments, "O-1001")
  assert payment.is_unsettled(pr1)

  // Tick 2: re-issues PUT REF-1 -> RefundPaid!
  let assert Ok(Nil) = shop.run_scheduled(site)
  let assert Ok(pr2) =
    dict.get(bil_store.snapshot(site.billing.store).payments, "O-1001")
  assert pr2.stage
    == Captured(2270, 0, [payment.BillingRefund("REF-1", 2270, RefundPaid)])
  shop.stop(site)
}

// ============================================================================
// Bug 2: Shipping UC-007 3d deadlock when dispatching a shipment cancelled from picked
// ============================================================================

pub fn bug2_shipping_uc007_3d_no_deadlock_and_persists_escalation_test() {
  let assert Ok(t0) = timestamp.parse("2026-03-02T10:15:00Z")
  let site = shop.start(t0)
  setup_placed_order(site, "O-DEADLOCK")
  let assert Ok(Nil) = shop.settle(site)
  let _ =
    shop.handle_http(
      site,
      json_req(
        Post,
        "/billing/payments/O-1001/attempts",
        [#("x-customer-id", "CUST-1"), #("idempotency-key", "PAY-1")],
        "{\"payment_method\":\"pm-1\"}",
      ),
    )
  let assert Ok(Nil) = shop.settle(site)

  // Pick at 07:40
  let assert Ok(t_pick) = timestamp.parse("2026-03-04T07:40:00Z")
  shop.set_clock(site, t_pick)
  let pick_resp =
    shop.handle_http(
      site,
      json_req(
        Put,
        "/shipping/shipments/O-1001/picking-result",
        [#("x-picker-id", "P-1"), #("idempotency-key", "PK-1")],
        "{\"lines\":[{\"product_code\":\"OIL-OLIV-1L\",\"picked_quantity\":{\"pieces\":2}}]}",
      ),
    )
  assert pick_resp.status == 200

  // Inject Order Cancelled to Shipping while shipment is `picked` (SHP-R002 -> Cancelled(prior_picked_at: Some))
  let cancel_evt =
    "{\"event_id\":\"race-can-1\",\"event_type\":\"order-cancelled\",\"order_number\":\"O-1001\",\"occurred_at\":\"2026-03-04T07:45:00Z\",\"data\":{\"cancellation_reason\":\"customer-request\"}}"
  let assert Ok(Nil) =
    bus.publish(
      site.bus,
      bus.Message(
        id: "race-can-1",
        topic: "ordering.order-cancelled",
        key: "O-1001",
        payload: cancel_evt,
      ),
    )
  let assert Ok(Nil) = shop.settle(site)

  // Now carrier reports dispatch at 08:30 -> MUST NOT deadlock, MUST return 409 shipment-cancelled AND record escalation!
  let assert Ok(t_disp) = timestamp.parse("2026-03-04T08:30:00Z")
  shop.set_clock(site, t_disp)
  let res =
    run_with_timeout(500, fn() {
      shop.handle_http(
        site,
        json_req(
          Put,
          "/shipping/shipments/O-1001/dispatch",
          [#("x-carrier-id", "C-1")],
          "{\"tracking_number\":\"TRACK-3D\",\"handed_over_at\":\"2026-03-04T08:30:00Z\"}",
        ),
      )
    })
  let assert Ok(disp_resp) = res
  assert disp_resp.status == 409
  assert disp_resp.body == "{\"refusal\":\"shipment-cancelled\"}"
  let shp_snap = shp_store.snapshot(site.shipping.store)
  assert list.length(shp_snap.escalations) == 1
  shop.stop(site)
}

// ============================================================================
// Bug 3: Ordering history sorted by occurred_at, latest_event_at = max, confirm on Cancelled -> authorized
// ============================================================================

pub fn bug3_ordering_history_chronological_max_latest_and_confirm_on_cancelled_test() {
  let assert Ok(delivery) = calendar.parse("2026-03-04")
  let assert Ok(t1) = timestamp.parse("2026-03-02T10:15:00Z")
  let assert Ok(t2) = timestamp.parse("2026-03-02T10:16:00Z")
  let assert Ok(t3) = timestamp.parse("2026-03-02T10:18:00Z")
  let cat =
    dict.from_list([
      #("OIL-OLIV-1L", Product("OIL-OLIV-1L", "Olive oil", Unit, 890, OnOffer)),
    ])
  let assert Ok(#(placed, _)) =
    order.place(
      "O-1001",
      "CUST-1",
      "ada@example.com",
      delivery,
      DeliveryAddress("Ada", "12 High St", "London", "SW1A 1AA"),
      [order.OrderLineInput("OIL-OLIV-1L", RequestedPieces(2))],
      cat,
      t1,
    )

  // Cancel at t3 (10:18), then earlier Payment Authorized (t2 = 10:16) arrives out-of-order!
  let assert Ok(#(cancelled, _, _)) = order.cancel(Some(placed), "CUST-1", t3)
  let #(after_auth, evts) = order.confirm(cancelled, 2270, t2)
  assert evts == []

  // Confirm on Cancelled must set payment.status = PaymentAuthorized (until Payment Voided arrives)
  assert after_auth.payment.status == PaymentAuthorized

  // History must be sorted chronologically (t1, t2, t3) and latest_event_at must be max = t3 (10:18)!
  let history_times =
    list.map(after_auth.history, fn(h) {
      timestamp.to_rfc3339_utc(h.occurred_at)
    })
  assert history_times
    == ["2026-03-02T10:15:00Z", "2026-03-02T10:16:00Z", "2026-03-02T10:18:00Z"]

  let view_json = json.to_string(ord_dto.encode_order_view(after_auth, t3))
  let latest_decoder = {
    use latest <- decode.field("latest_event_at", decode.string)
    decode.success(latest)
  }
  assert json.parse(view_json, latest_decoder) == Ok("2026-03-02T10:18:00Z")
}

// ============================================================================
// Bug 7: Notifications NTF-R005 picked/zero lines, Shop time wording, per-order transient failure isolation
// ============================================================================

pub fn bug7_notifications_ntf_r005_shop_time_and_per_order_mail_isolation_test() {
  // 1. Summer BST Shop time in letters: 2026-07-15T19:00:00Z -> 20:00 BST; 2026-07-16T10:20:00Z -> 11:20 BST
  let assert Ok(cut_off_bst) = timestamp.parse("2026-07-15T19:00:00Z")
  let assert Ok(t_placed) = timestamp.parse("2026-07-14T10:00:00Z")
  let assert Ok(t_delivered_bst) = timestamp.parse("2026-07-16T10:20:00Z")

  let #(r_active, placed_letters) =
    recipient.on_order_placed(
      None,
      "O-2001",
      "e-1",
      "ada@example.com",
      2471,
      2491,
      cut_off_bst,
      t_placed,
    )
  let assert [await_l] = placed_letters
  assert string.contains(await_l.body, "2026-07-15 20:00:00 BST")

  let #(_, deliv_letters) =
    recipient.on_shipment_delivered(
      Some(r_active),
      "O-2001",
      "e-del",
      t_delivered_bst,
      t_delivered_bst,
    )
  let assert [del_l] = deliv_letters
  assert string.contains(del_l.body, "2026-07-16 11:20:00 BST")

  // 2. NTF-R005 letter carries picked quantities AND zero-picked lines
  let assert Ok(t0) = timestamp.parse("2026-03-02T10:15:00Z")
  let site = shop.start(t0)
  let _ =
    shop.handle_http(
      site,
      json_req(
        Post,
        "/ordering/products",
        [#("x-merchandiser-id", "M-1"), #("idempotency-key", "P-PEAR")],
        "{\"code\":\"PEAR-CONF\",\"name\":\"Conference pears\",\"selling_method\":\"weighed\",\"price_cents\":201}",
      ),
    )
  let _ =
    shop.handle_http(
      site,
      json_req(
        Post,
        "/ordering/products",
        [#("x-merchandiser-id", "M-1"), #("idempotency-key", "P-APPL")],
        "{\"code\":\"APPL-GALA\",\"name\":\"Gala apples\",\"selling_method\":\"weighed\",\"price_cents\":201}",
      ),
    )
  let _ =
    shop.handle_http(
      site,
      json_req(
        Post,
        "/ordering/products",
        [#("x-merchandiser-id", "M-1"), #("idempotency-key", "P-OIL")],
        "{\"code\":\"OIL-OLIV-1L\",\"name\":\"Olive oil\",\"selling_method\":\"unit\",\"price_cents\":890}",
      ),
    )
  let _ =
    shop.handle_http(
      site,
      json_req(
        Post,
        "/ordering/orders",
        [
          #("x-customer-id", "CUST-1"),
          #("x-customer-email", "ada@example.com"),
          #("idempotency-key", "NTF-ORD-1"),
        ],
        "{\"delivery_date\":\"2026-03-04\",\"delivery_address\":{\"recipient_name\":\"Ada\",\"street_and_number\":\"12 High St\",\"city\":\"London\",\"postcode\":\"SW1A 1AA\"},\"lines\":[{\"product_code\":\"PEAR-CONF\",\"requested_quantity\":{\"grams\":500}},{\"product_code\":\"APPL-GALA\",\"requested_quantity\":{\"grams\":500}},{\"product_code\":\"OIL-OLIV-1L\",\"requested_quantity\":{\"pieces\":2}}]}",
      ),
    )
  let assert Ok(Nil) = shop.settle(site)
  let _ =
    shop.handle_http(
      site,
      json_req(
        Post,
        "/billing/payments/O-1001/attempts",
        [#("x-customer-id", "CUST-1"), #("idempotency-key", "PAY-NTF")],
        "{\"payment_method\":\"pm-1\"}",
      ),
    )
  let assert Ok(Nil) = shop.settle(site)
  let assert Ok(t_pick) = timestamp.parse("2026-03-04T07:40:00Z")
  shop.set_clock(site, t_pick)
  let _ =
    shop.handle_http(
      site,
      json_req(
        Put,
        "/shipping/shipments/O-1001/picking-result",
        [#("x-picker-id", "P-1"), #("idempotency-key", "PK-NTF")],
        "{\"lines\":[{\"product_code\":\"PEAR-CONF\",\"picked_quantity\":{\"grams\":540}},{\"product_code\":\"APPL-GALA\",\"picked_quantity\":{\"grams\":0}},{\"product_code\":\"OIL-OLIV-1L\",\"picked_quantity\":{\"pieces\":2}}]}",
      ),
    )
  let assert Ok(Nil) = shop.settle(site)
  let assert Ok(fin_letter) =
    ntf_store.sent_letters(site.notifications.mail_sink)
    |> list.find(fn(l) { l.kind == recipient.TotalFinalizedLetter })
  assert string.contains(fin_letter.body, "PEAR-CONF")
  assert string.contains(fin_letter.body, "540 g")
  assert string.contains(fin_letter.body, "APPL-GALA")
  assert string.contains(fin_letter.body, "0 g")
  assert string.contains(fin_letter.body, "2 pieces")
  assert string.contains(fin_letter.body, "23.79")

  // 3. Per-order transient mail failure must NOT block another order's emails!
  shop.set_clock(site, t0)
  let _ =
    shop.handle_http(
      site,
      json_req(
        Post,
        "/ordering/orders",
        [
          #("x-customer-id", "CUST-2"),
          #("x-customer-email", "grace@example.com"),
          #("idempotency-key", "NTF-ORD-2"),
        ],
        "{\"delivery_date\":\"2026-03-04\",\"delivery_address\":{\"recipient_name\":\"Grace\",\"street_and_number\":\"99 Main\",\"city\":\"London\",\"postcode\":\"E1 1AA\"},\"lines\":[{\"product_code\":\"OIL-OLIV-1L\",\"requested_quantity\":{\"pieces\":2}}]}",
      ),
    )
  let _ =
    shop.handle_http(
      site,
      json_req(
        Post,
        "/ordering/orders",
        [
          #("x-customer-id", "CUST-3"),
          #("x-customer-email", "lin@example.com"),
          #("idempotency-key", "NTF-ORD-3"),
        ],
        "{\"delivery_date\":\"2026-03-04\",\"delivery_address\":{\"recipient_name\":\"Lin\",\"street_and_number\":\"10 Park\",\"city\":\"London\",\"postcode\":\"E1 1AA\"},\"lines\":[{\"product_code\":\"OIL-OLIV-1L\",\"requested_quantity\":{\"pieces\":2}}]}",
      ),
    )
  let assert Ok(_) = shop.drain_outboxes(site)
  let assert Ok(_) = bus.drain(site.bus)

  // First queued letter is O-1002; fail it transiently -> O-1003 MUST still be delivered in the same pass!
  ntf_store.fail_next_send(
    site.notifications.mail_sink,
    ntf_ports.TransientMailError("smtp tempfail"),
  )
  let assert Ok(sent_count) = notifications.mail_delivery(site.notifications)
  assert sent_count == 1
  let sent = ntf_store.sent_letters(site.notifications.mail_sink)
  assert list.any(sent, fn(l) { l.order_number == "O-1003" })
  assert !list.any(sent, fn(l) { l.order_number == "O-1002" })
  // Next pass delivers O-1002 cleanly
  let assert Ok(sent_retry) = notifications.mail_delivery(site.notifications)
  assert sent_retry == 1
  shop.stop(site)
}
