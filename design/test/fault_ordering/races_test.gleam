//// Deterministic cross-context race, out-of-order delivery, duplicate delivery,
//// dead-letter, and ADR-0007 provider failure/reconciliation tests.

import billing/domain/payment.{
  CaptureFailed, ProviderAccepted, ProviderConflict, ProviderDeclined,
  ProviderInstructionConflict, ProviderInstructionFailed, ProviderNotFound,
  ProviderPending, ProviderUnavailable, RefundOnUncapturedPayment,
}
import billing/infra/persistence/store as bil_store
import billing/infra/provider/simulator
import gleam/dict
import gleam/list
import gleam/string
import httpkit/request.{type Request, Get, Post, Put, Request}
import memstore/bus
import notifications/domain/recipient.{
  AttemptDeclinedLetter, AwaitingPaymentLetter,
}
import notifications/infra/persistence/store as ntf_store
import shop.{type Shop}
import timekit/timestamp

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

fn setup_order(site: Shop) -> Nil {
  let _ =
    shop.handle_http(
      site,
      json_req(
        Post,
        "/ordering/products",
        [#("x-merchandiser-id", "M-1"), #("idempotency-key", "P-1")],
        "{\"code\":\"OIL-OLIV-1L\",\"name\":\"Olive oil\",\"selling_method\":\"unit\",\"price_cents\":890}",
      ),
    )
  let resp =
    shop.handle_http(
      site,
      json_req(
        Post,
        "/ordering/orders",
        [
          #("x-customer-id", "CUST-1"),
          #("x-customer-email", "ada@example.com"),
          #("idempotency-key", "ORD-1"),
        ],
        "{\"delivery_date\":\"2026-03-04\",\"delivery_address\":{\"recipient_name\":\"Ada\",\"street_and_number\":\"12 High St\",\"city\":\"London\",\"postcode\":\"SW1A 1AA\"},\"lines\":[{\"product_code\":\"OIL-OLIV-1L\",\"requested_quantity\":{\"pieces\":2}}]}",
      ),
    )
  assert resp.status == 201
}

pub fn race_cancel_vs_delayed_payment_authorized_voids_automatically_test() {
  let assert Ok(t0) = timestamp.parse("2026-03-02T10:15:00Z")
  let site = shop.start(t0)
  setup_order(site)
  let assert Ok(Nil) = shop.settle(site)

  // First call returns Pending (202), later inquiry returns Accepted!
  simulator.script_instruction(site.billing.provider, "ATT-O-1001-1", [
    ProviderPending,
    ProviderAccepted,
  ])

  let pay_resp =
    shop.handle_http(
      site,
      json_req(
        Post,
        "/billing/payments/O-1001/attempts",
        [#("x-customer-id", "CUST-1"), #("idempotency-key", "PAY-1")],
        "{\"payment_method\":\"pm-slow\"}",
      ),
    )
  assert pay_resp.status == 202
  assert string.contains(pay_resp.body, "\"attempt_status\":\"processing\"")

  // Customer cancels while attempt is in flight -> BIL-R002 marks cancellation_pending = true
  let cancel_resp =
    shop.handle_http(
      site,
      Request(
        method: Put,
        path: "/ordering/orders/O-1001/cancellation",
        headers: [#("x-customer-id", "CUST-1"), #("idempotency-key", "CAN-1")],
        body: "",
      ),
    )
  assert cancel_resp.status == 200
  let assert Ok(Nil) = shop.settle(site)

  // Scheduler reconciles -> provider says Accepted -> Billing announces Payment Authorized then voids -> Payment Voided!
  let assert Ok(Nil) = shop.run_scheduled(site)

  let view =
    shop.handle_http(
      site,
      Request(
        method: Get,
        path: "/ordering/orders/O-1001",
        headers: [#("x-customer-id", "CUST-1")],
        body: "",
      ),
    )
  assert string.contains(view.body, "\"stage\":\"cancelled\"")
  assert string.contains(view.body, "\"status\":\"voided\"")
  assert string.contains(view.body, "\"released_cents\":2270")
  shop.stop(site)
}

pub fn adr_0007_404_expiry_closes_attempt_without_waiting_for_cutoff_test() {
  let assert Ok(t0) = timestamp.parse("2026-03-02T10:15:00Z")
  let site = shop.start(t0)
  setup_order(site)
  let assert Ok(Nil) = shop.settle(site)

  // Provider transport fails on PUT, then returns 404 on inquiry
  simulator.script_instruction(site.billing.provider, "ATT-O-1001-1", [
    ProviderUnavailable("timeout"),
    ProviderNotFound,
  ])

  let pay1 =
    shop.handle_http(
      site,
      json_req(
        Post,
        "/billing/payments/O-1001/attempts",
        [#("x-customer-id", "CUST-1"), #("idempotency-key", "PAY-1")],
        "{\"payment_method\":\"pm-flaky\"}",
      ),
    )
  assert pay1.status == 202

  // Advance 70 seconds (valid_until=60s + clock_skew_margin=10s) — still 33+ hours before cut-off!
  let _ = shop.advance_seconds(site, 70)
  let assert Ok(Nil) = shop.run_scheduled(site)

  // Attempt closed immediately as declined("provider unavailable"); customer can retry with pm-2 right away!
  let pay2 =
    shop.handle_http(
      site,
      json_req(
        Post,
        "/billing/payments/O-1001/attempts",
        [#("x-customer-id", "CUST-1"), #("idempotency-key", "PAY-2")],
        "{\"payment_method\":\"pm-2\"}",
      ),
    )
  assert pay2.status == 201
  assert string.contains(pay2.body, "\"attempt_status\":\"authorized\"")
  shop.stop(site)
}

pub fn adr_0007_409_conflict_reconciles_and_capture_failed_preserves_uc_010_authorized_test() {
  let assert Ok(t0) = timestamp.parse("2026-03-02T10:15:00Z")
  let site = shop.start(t0)
  setup_order(site)
  let assert Ok(Nil) = shop.settle(site)

  // 409 on authorize -> Billing logs ProviderInstructionConflict and queries GET -> ProviderAccepted!
  simulator.script_instruction(site.billing.provider, "ATT-O-1001-1", [
    ProviderConflict("parameter mismatch"),
    ProviderAccepted,
  ])
  let pay =
    shop.handle_http(
      site,
      json_req(
        Post,
        "/billing/payments/O-1001/attempts",
        [#("x-customer-id", "CUST-1"), #("idempotency-key", "PAY-1")],
        "{\"payment_method\":\"pm-2\"}",
      ),
    )
  assert pay.status == 201
  assert string.contains(pay.body, "\"attempt_status\":\"authorized\"")
  let assert Ok(Nil) = shop.settle(site)

  // Now script CAP-O-1001 to fail permanently -> Billing enters capture-failed (unsettled = false)
  simulator.script_instruction(site.billing.provider, "CAP-O-1001", [
    ProviderDeclined("expired auth"),
  ])

  let assert Ok(t_pick) = timestamp.parse("2026-03-04T07:40:00Z")
  shop.set_clock(site, t_pick)
  let pick =
    shop.handle_http(
      site,
      json_req(
        Put,
        "/shipping/shipments/O-1001/picking-result",
        [#("x-picker-id", "P-1"), #("idempotency-key", "PICK-1")],
        "{\"lines\":[{\"product_code\":\"OIL-OLIV-1L\",\"picked_quantity\":{\"pieces\":2}}]}",
      ),
    )
  assert pick.status == 200
  let assert Ok(Nil) = shop.settle(site)

  // Billing is in CaptureFailed with unsettled = false and has conflict + failure escalations
  let bil_snap = bil_store.snapshot(site.billing.store)
  let assert Ok(pay_rec) = dict.get(bil_snap.payments, "O-1001")
  assert pay_rec.stage == CaptureFailed(2270, "CAP-O-1001", [])
  assert !payment.is_unsettled(pay_rec)
  assert list.any(bil_snap.escalations, fn(e) {
    e.kind == ProviderInstructionConflict
  })
  assert list.any(bil_snap.escalations, fn(e) {
    e.kind == ProviderInstructionFailed
  })

  // UC-010 still shows payment status = "authorized" because Billing announced no event on capture-failed!
  let view =
    shop.handle_http(
      site,
      Request(
        method: Get,
        path: "/ordering/orders/O-1001",
        headers: [#("x-customer-id", "CUST-1")],
        body: "",
      ),
    )
  assert string.contains(view.body, "\"status\":\"authorized\"")

  // Dispatch & failed delivery (parcel-lost) emits Refund Granted while Billing is in capture-failed -> RefundOnUncapturedPayment escalation!
  let assert Ok(t_disp) = timestamp.parse("2026-03-04T08:30:00Z")
  shop.set_clock(site, t_disp)
  let _ =
    shop.handle_http(
      site,
      json_req(
        Put,
        "/shipping/shipments/O-1001/dispatch",
        [#("x-carrier-id", "C-1")],
        "{\"tracking_number\":\"TRACK-99\",\"handed_over_at\":\"2026-03-04T08:30:00Z\"}",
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

  let bil_snap_after = bil_store.snapshot(site.billing.store)
  assert list.any(bil_snap_after.escalations, fn(e) {
    e.kind == RefundOnUncapturedPayment
  })
  shop.stop(site)
}

pub fn race_held_refund_during_capture_latency_settles_automatically_test() {
  let assert Ok(t0) = timestamp.parse("2026-03-02T10:15:00Z")
  let site = shop.start(t0)
  setup_order(site)
  let assert Ok(Nil) = shop.settle(site)

  let _ =
    shop.handle_http(
      site,
      json_req(
        Post,
        "/billing/payments/O-1001/attempts",
        [#("x-customer-id", "CUST-1"), #("idempotency-key", "PAY-1")],
        "{\"payment_method\":\"pm-2\"}",
      ),
    )
  let assert Ok(Nil) = shop.settle(site)

  // CAP-O-1001 stays Pending initially, then accepts on scheduler inquiry
  simulator.script_instruction(site.billing.provider, "CAP-O-1001", [
    ProviderPending,
    ProviderAccepted,
  ])

  let assert Ok(t_pick) = timestamp.parse("2026-03-04T07:40:00Z")
  shop.set_clock(site, t_pick)
  let _ =
    shop.handle_http(
      site,
      json_req(
        Put,
        "/shipping/shipments/O-1001/picking-result",
        [#("x-picker-id", "P-1"), #("idempotency-key", "PICK-1")],
        "{\"lines\":[{\"product_code\":\"OIL-OLIV-1L\",\"picked_quantity\":{\"pieces\":2}}]}",
      ),
    )
  let assert Ok(Nil) = shop.settle(site)

  // Dispatch + delivery failure (parcel-lost) emits Refund Granted while Billing is still Capturing
  let assert Ok(t_disp) = timestamp.parse("2026-03-04T08:30:00Z")
  shop.set_clock(site, t_disp)
  let _ =
    shop.handle_http(
      site,
      json_req(
        Put,
        "/shipping/shipments/O-1001/dispatch",
        [#("x-carrier-id", "C-1")],
        "{\"tracking_number\":\"TRACK-88\",\"handed_over_at\":\"2026-03-04T08:30:00Z\"}",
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

  // Scheduler settles CAP-O-1001 -> Billing captures 2270 AND immediately pays out held REF-1 (2270)!
  let assert Ok(Nil) = shop.run_scheduled(site)

  let view =
    shop.handle_http(
      site,
      Request(
        method: Get,
        path: "/ordering/orders/O-1001",
        headers: [#("x-customer-id", "CUST-1")],
        body: "",
      ),
    )
  assert string.contains(view.body, "\"captured_cents\":2270")
  assert string.contains(view.body, "\"refunded_cents\":2270")
  assert string.contains(view.body, "\"stage\":\"paid\"")
  shop.stop(site)
}

pub fn notifications_out_of_order_duplicate_and_dead_letter_test() {
  let assert Ok(t0) = timestamp.parse("2026-03-02T10:15:00Z")
  let site = shop.start(t0)
  setup_order(site)
  simulator.script_method(
    site.billing.provider,
    "pm-bad",
    ProviderDeclined("declined"),
  )

  // Drain Ordering outbox into bus, then deliver ONLY to billing (holding notifications' Order Placed!)
  let assert Ok(_) = shop.drain_outboxes(site)
  let assert Ok(True) =
    bus.deliver_where(site.bus, fn(d) { d.subscription == "billing" })

  // Trigger Payment Declined while Notifications has NOT received Order Placed yet!
  let _ =
    shop.handle_http(
      site,
      json_req(
        Post,
        "/billing/payments/O-1001/attempts",
        [#("x-customer-id", "CUST-1"), #("idempotency-key", "PAY-BAD")],
        "{\"payment_method\":\"pm-bad\"}",
      ),
    )
  let assert Ok(_) = shop.drain_outboxes(site)

  // Deliver Payment Declined to notifications FIRST (before Order Placed!)
  let assert Ok(True) =
    bus.deliver_where(site.bus, fn(d) {
      d.subscription == "notifications"
      && d.message.topic == "billing.payment-declined"
    })
  // Still 0 letters sent because recipient is Unknown (BR-NTF-001)
  assert ntf_store.sent_letters(site.notifications.mail_sink) == []

  // Now settle remaining deliveries (Order Placed arrives at Notifications and flushes waiting news in order!)
  let assert Ok(Nil) = shop.settle(site)
  let kinds =
    ntf_store.sent_letters(site.notifications.mail_sink)
    |> list.map(fn(l) { l.kind })
  assert kinds == [AwaitingPaymentLetter, AttemptDeclinedLetter]

  // Duplicate delivery produces zero duplicate letters (FR-GEN-008)
  let delivered = bus.delivered(site.bus)
  list.each(delivered, fn(d) { bus.enqueue_duplicate(site.bus, d) })
  let assert Ok(Nil) = shop.settle(site)
  assert list.length(ntf_store.sent_letters(site.notifications.mail_sink)) == 2

  // Malformed poison message moves cleanly to dead_letters without blocking healthy events (ADR-0006)
  let poison =
    bus.Message(
      id: "poison-1",
      topic: "billing.payment-declined",
      key: "O-1001",
      payload: "{not-json",
    )
  let assert Ok(Nil) = bus.publish(site.bus, poison)
  let assert Ok(Nil) = shop.settle(site)
  assert list.length(bus.dead_letters(site.bus)) >= 1
  shop.stop(site)
}

pub fn race_cancel_vs_payment_lapse_converges_and_post_cutoff_auth_counts_test() {
  // Branch A: customer cancels first, then Billing lapses concurrently before seeing Order Cancelled
  let assert Ok(t0) = timestamp.parse("2026-03-02T10:15:00Z")
  let assert Ok(t_before_co) = timestamp.parse("2026-03-03T19:59:59Z")
  let assert Ok(t_cutoff) = timestamp.parse("2026-03-03T20:00:00Z")
  let site_a = shop.start(t0)
  setup_order(site_a)
  let assert Ok(Nil) = shop.settle(site_a)

  shop.set_clock(site_a, t_before_co)
  let c_a =
    shop.handle_http(
      site_a,
      Request(
        method: Put,
        path: "/ordering/orders/O-1001/cancellation",
        headers: [#("x-customer-id", "CUST-1"), #("idempotency-key", "CA")],
        body: "",
      ),
    )
  assert c_a.status == 200
  // Before Billing receives Order Cancelled, clock hits cut-off and Billing lapses!
  shop.set_clock(site_a, t_cutoff)
  let assert Ok(Nil) = shop.run_scheduled(site_a)
  let view_a =
    shop.handle_http(
      site_a,
      Request(
        method: Get,
        path: "/ordering/orders/O-1001",
        headers: [#("x-customer-id", "CUST-1")],
        body: "",
      ),
    )
  assert string.contains(view_a.body, "\"stage\":\"cancelled\"")
  assert string.contains(view_a.body, "\"status\":\"closed-at-zero\"")
  shop.stop(site_a)

  // Branch B: Billing lapses first -> Ordering cancels -> customer cancellation returns 200 idempotently with closed-at-zero
  let site_b = shop.start(t0)
  setup_order(site_b)
  let assert Ok(Nil) = shop.settle(site_b)
  shop.set_clock(site_b, t_cutoff)
  let assert Ok(Nil) = shop.run_scheduled(site_b)
  let c_b =
    shop.handle_http(
      site_b,
      Request(
        method: Put,
        path: "/ordering/orders/O-1001/cancellation",
        headers: [#("x-customer-id", "CUST-1"), #("idempotency-key", "CB")],
        body: "",
      ),
    )
  assert c_b.status == 200
  let view_b =
    shop.handle_http(
      site_b,
      Request(
        method: Get,
        path: "/ordering/orders/O-1001",
        headers: [#("x-customer-id", "CUST-1")],
        body: "",
      ),
    )
  assert string.contains(view_b.body, "\"stage\":\"cancelled\"")
  assert string.contains(view_b.body, "\"status\":\"closed-at-zero\"")
  shop.stop(site_b)

  // Post-cut-off authorization WITHOUT cancellation_pending counts (UC-004 1a, ADR-0007): confirms order, never voids!
  let site_c = shop.start(t0)
  setup_order(site_c)
  let assert Ok(Nil) = shop.settle(site_c)
  simulator.script_instruction(site_c.billing.provider, "ATT-O-1001-1", [
    ProviderPending,
    ProviderAccepted,
  ])
  shop.set_clock(site_c, t_before_co)
  let p_c =
    shop.handle_http(
      site_c,
      json_req(
        Post,
        "/billing/payments/O-1001/attempts",
        [#("x-customer-id", "CUST-1"), #("idempotency-key", "PC")],
        "{\"payment_method\":\"pm-slow\"}",
      ),
    )
  assert p_c.status == 202
  // Advance past cut-off with NO cancellation -> scheduler settles Accepted -> order confirmed (NOT voided/lapsed!)
  shop.set_clock(site_c, t_cutoff)
  let assert Ok(Nil) = shop.run_scheduled(site_c)
  let view_c =
    shop.handle_http(
      site_c,
      Request(
        method: Get,
        path: "/ordering/orders/O-1001",
        headers: [#("x-customer-id", "CUST-1")],
        body: "",
      ),
    )
  assert string.contains(view_c.body, "\"stage\":\"confirmed\"")
  assert string.contains(view_c.body, "\"status\":\"authorized\"")
  shop.stop(site_c)
}
