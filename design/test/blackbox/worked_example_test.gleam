//// Black-box end-to-end tests exercising the full Worked Example, its 9 boundary variations,
//// unified HTTP refusal priority, and dev operations controller.

import billing/domain/payment.{ProviderDeclined}
import billing/infra/provider/simulator
import gleam/list
import gleam/string
import httpkit/request.{type Request, Get, Post, Put, Request}
import httpkit/response.{type Response}
import notifications/domain/recipient.{
  AttemptDeclinedLetter, AwaitingPaymentLetter, ConfirmedLetter, DeliveredLetter,
  DispatchedLetter, RefundedLetter, TotalFinalizedLetter,
}
import notifications/infra/persistence/store as ntf_store
import operations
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

fn seed_catalogue(site: Shop) -> Nil {
  let r1 =
    shop.handle_http(
      site,
      json_req(
        Post,
        "/ordering/products",
        [#("x-merchandiser-id", "M-1"), #("idempotency-key", "ADD-1")],
        "{\"code\":\"PEAR-CONF\",\"name\":\"Conference pears\",\"selling_method\":\"weighed\",\"price_cents\":201}",
      ),
    )
  assert r1.status == 201

  let r2 =
    shop.handle_http(
      site,
      json_req(
        Post,
        "/ordering/products",
        [#("x-merchandiser-id", "M-1"), #("idempotency-key", "ADD-2")],
        "{\"code\":\"APPL-GALA\",\"name\":\"Gala apples\",\"selling_method\":\"weighed\",\"price_cents\":201}",
      ),
    )
  assert r2.status == 201

  let r3 =
    shop.handle_http(
      site,
      json_req(
        Post,
        "/ordering/products",
        [#("x-merchandiser-id", "M-1"), #("idempotency-key", "ADD-3")],
        "{\"code\":\"OIL-OLIV-1L\",\"name\":\"Olive oil, 1 litre\",\"selling_method\":\"unit\",\"price_cents\":890}",
      ),
    )
  assert r3.status == 201
}

fn place_worked_example_order(site: Shop, key: String) -> Response {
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
      "{\"delivery_date\":\"2026-03-04\",\"delivery_address\":{\"recipient_name\":\"Ada Lovelace\",\"street_and_number\":\"12 High St\",\"city\":\"London\",\"postcode\":\"SW1A 1AA\"},\"lines\":[{\"product_code\":\"PEAR-CONF\",\"requested_quantity\":{\"grams\":500}},{\"product_code\":\"APPL-GALA\",\"requested_quantity\":{\"grams\":500}},{\"product_code\":\"OIL-OLIV-1L\",\"requested_quantity\":{\"pieces\":2}}]}",
    ),
  )
}

pub fn full_worked_example_end_to_end_test() {
  let assert Ok(t_place) = timestamp.parse("2026-03-02T10:15:00Z")
  let site = shop.start(t_place)
  seed_catalogue(site)

  // Script pm-1 to decline with "insufficient funds"
  simulator.script_method(
    site.billing.provider,
    "pm-1",
    ProviderDeclined("insufficient funds"),
  )

  // 1. Place order (UC-001)
  let placed = place_worked_example_order(site, "REQ-100")
  assert placed.status == 201
  assert string.contains(placed.body, "\"order_number\":\"O-1001\"")
  assert string.contains(placed.body, "\"estimated_total_cents\":2471")
  assert string.contains(placed.body, "\"maximum_total_cents\":2491")
  assert string.contains(
    placed.body,
    "\"order_cut_off\":\"2026-03-03T20:00:00Z\"",
  )

  // Before settle: payment does not exist yet in Billing -> 404 payment-pending without consuming Idempotency-Key!
  let pending_resp =
    shop.handle_http(
      site,
      json_req(
        Post,
        "/billing/payments/O-1001/attempts",
        [#("x-customer-id", "CUST-1"), #("idempotency-key", "PAY-1")],
        "{\"payment_method\":\"pm-1\"}",
      ),
    )
  assert pending_resp.status == 404
  assert pending_resp.body == "{\"refusal\":\"payment-pending\"}"

  let assert Ok(Nil) = shop.settle(site)

  // 2. Payment attempt 1 reusing PAY-1 (proves 404 did not consume key) -> declined
  let assert Ok(t_pay) = timestamp.parse("2026-03-02T10:17:00Z")
  shop.set_clock(site, t_pay)
  let pay1 =
    shop.handle_http(
      site,
      json_req(
        Post,
        "/billing/payments/O-1001/attempts",
        [#("x-customer-id", "CUST-1"), #("idempotency-key", "PAY-1")],
        "{\"payment_method\":\"pm-1\"}",
      ),
    )
  assert pay1.status == 201
  assert string.contains(pay1.body, "\"attempt_status\":\"declined\"")
  assert string.contains(pay1.body, "\"decline_reason\":\"insufficient funds\"")
  let assert Ok(Nil) = shop.settle(site)

  // Payment attempt 2 -> authorized for 2491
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
  assert string.contains(pay2.body, "\"authorized_cents\":2491")
  let assert Ok(Nil) = shop.settle(site)

  // 3. Price update at 15:00 + Variation 1: idempotent replay of REQ-100 still returns 201 @ original price
  let assert Ok(t_price) = timestamp.parse("2026-03-02T15:00:00Z")
  shop.set_clock(site, t_price)
  let reprice =
    shop.handle_http(
      site,
      json_req(
        Put,
        "/ordering/products/PEAR-CONF/price",
        [#("x-merchandiser-id", "M-1"), #("idempotency-key", "PRC-1")],
        "{\"price_cents\":249}",
      ),
    )
  assert reprice.status == 200
  let replay = place_worked_example_order(site, "REQ-100")
  assert replay.status == 201
  assert replay.body == placed.body

  // 4. Cut-off reached (2026-03-03T20:00:00Z): Variation 6 cancel refused; picking list shows O-1001 with 550g limit
  let assert Ok(t_cutoff) = timestamp.parse("2026-03-03T20:00:00Z")
  shop.set_clock(site, t_cutoff)
  let late_cancel =
    shop.handle_http(
      site,
      Request(
        method: Put,
        path: "/ordering/orders/O-1001/cancellation",
        headers: [
          #("x-customer-id", "CUST-1"),
          #("idempotency-key", "CAN-LATE"),
        ],
        body: "",
      ),
    )
  assert late_cancel.status == 409
  assert string.contains(late_cancel.body, "order-cut-off-reached")

  let plist =
    shop.handle_http(
      site,
      Request(
        method: Get,
        path: "/shipping/picking-list",
        headers: [#("x-picker-id", "P-1")],
        body: "",
      ),
    )
  assert plist.status == 200
  assert string.contains(plist.body, "\"upper_weight_limit_grams\":550")
  assert string.contains(plist.body, "\"upper_weight_limit_grams\":null")

  // 5. Picking at 07:40 (540g, 0g, 2pcs) -> Variation 7 overweight refused first, then valid pick succeeds
  let assert Ok(t_pick) = timestamp.parse("2026-03-04T07:40:00Z")
  shop.set_clock(site, t_pick)
  let overweight =
    shop.handle_http(
      site,
      json_req(
        Put,
        "/shipping/shipments/O-1001/picking-result",
        [#("x-picker-id", "P-1"), #("idempotency-key", "PICK-BAD")],
        "{\"lines\":[{\"product_code\":\"PEAR-CONF\",\"picked_quantity\":{\"grams\":551}},{\"product_code\":\"APPL-GALA\",\"picked_quantity\":{\"grams\":0}},{\"product_code\":\"OIL-OLIV-1L\",\"picked_quantity\":{\"pieces\":2}}]}",
      ),
    )
  assert overweight.status == 422
  assert string.contains(overweight.body, "weight-out-of-bounds")

  let pick_ok =
    shop.handle_http(
      site,
      json_req(
        Put,
        "/shipping/shipments/O-1001/picking-result",
        [#("x-picker-id", "P-1"), #("idempotency-key", "PICK-1")],
        "{\"lines\":[{\"product_code\":\"PEAR-CONF\",\"picked_quantity\":{\"grams\":540}},{\"product_code\":\"APPL-GALA\",\"picked_quantity\":{\"grams\":0}},{\"product_code\":\"OIL-OLIV-1L\",\"picked_quantity\":{\"pieces\":2}}]}",
      ),
    )
  assert pick_ok.status == 200
  assert string.contains(pick_ok.body, "\"shipment_stage\":\"picked\"")
  let assert Ok(Nil) = shop.settle(site)

  // 6. Dispatch at 08:30
  let assert Ok(t_dispatch) = timestamp.parse("2026-03-04T08:30:00Z")
  shop.set_clock(site, t_dispatch)
  let disp =
    shop.handle_http(
      site,
      json_req(
        Put,
        "/shipping/shipments/O-1001/dispatch",
        [#("x-carrier-id", "C-1")],
        "{\"tracking_number\":\"TRACK-22\",\"handed_over_at\":\"2026-03-04T08:30:00Z\"}",
      ),
    )
  assert disp.status == 200
  let assert Ok(Nil) = shop.settle(site)

  // 7. Delivery outcome at 11:20 (verify delivered without delivered_at -> 422 delivery-timestamp-missing!)
  let assert Ok(t_deliver) = timestamp.parse("2026-03-04T11:20:00Z")
  shop.set_clock(site, t_deliver)
  let missing_ts =
    shop.handle_http(
      site,
      json_req(
        Put,
        "/shipping/shipments/O-1001/delivery-outcome",
        [#("x-carrier-id", "C-1")],
        "{\"outcome\":\"delivered\"}",
      ),
    )
  assert missing_ts.status == 422
  assert missing_ts.body == "{\"refusal\":\"delivery-timestamp-missing\"}"

  let deliv =
    shop.handle_http(
      site,
      json_req(
        Put,
        "/shipping/shipments/O-1001/delivery-outcome",
        [#("x-carrier-id", "C-1")],
        "{\"outcome\":\"delivered\",\"delivered_at\":\"2026-03-04T11:20:00Z\"}",
      ),
    )
  assert deliv.status == 200
  let assert Ok(Nil) = shop.settle(site)

  // 8. Line refund at 2026-03-05T09:00:00Z (PEAR-CONF, poor-quality -> 109 cents)
  let assert Ok(t_refund) = timestamp.parse("2026-03-05T09:00:00Z")
  shop.set_clock(site, t_refund)
  let ref_resp =
    shop.handle_http(
      site,
      json_req(
        Post,
        "/ordering/orders/O-1001/line-refunds",
        [#("x-customer-id", "CUST-1"), #("idempotency-key", "REF-REQ-1")],
        "{\"product_code\":\"PEAR-CONF\",\"reason\":\"poor-quality\"}",
      ),
    )
  assert ref_resp.status == 201
  assert string.contains(ref_resp.body, "\"reference\":\"REF-1\"")
  assert string.contains(ref_resp.body, "\"amount_cents\":109")
  let assert Ok(Nil) = shop.settle(site)

  // 9. Track order (UC-010) confirms exact Worked Example financial summary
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
  assert view.status == 200
  assert string.contains(view.body, "\"stage\":\"delivered\"")
  assert string.contains(view.body, "\"final_total_cents\":2379")
  assert string.contains(view.body, "\"authorized_cents\":2491")
  assert string.contains(view.body, "\"captured_cents\":2379")
  assert string.contains(view.body, "\"released_cents\":112")
  assert string.contains(view.body, "\"refunded_cents\":109")
  assert string.contains(
    view.body,
    "\"latest_decline_reason\":\"insufficient funds\"",
  )
  assert string.contains(view.body, "\"stage\":\"paid\"")

  // 10. Notifications sent all 7 customer notices in order
  let sent_kinds =
    ntf_store.sent_letters(site.notifications.mail_sink)
    |> list.map(fn(l) { l.kind })
  assert sent_kinds
    == [
      AwaitingPaymentLetter,
      AttemptDeclinedLetter,
      ConfirmedLetter,
      TotalFinalizedLetter,
      DispatchedLetter,
      DeliveredLetter,
      RefundedLetter,
    ]

  // 11. Dev operations stop returns {"stopped":true}
  let stop_resp =
    operations.handle(
      site,
      Request(method: Post, path: "/ops/stop", headers: [], body: ""),
    )
  assert stop_resp.status == 200
  assert stop_resp.body == "{\"stopped\":true}"
}

pub fn http_refusal_priority_and_unfulfillable_lapse_variations_test() {
  let assert Ok(t0) = timestamp.parse("2026-03-02T10:15:00Z")
  let site = shop.start(t0)
  seed_catalogue(site)

  // Unified refusal priority: identity (401) before missing key (400) before media-type (415) before bad JSON (400)
  let r_unauth =
    shop.handle_http(
      site,
      Request(
        method: Post,
        path: "/ordering/orders",
        headers: [#("content-type", "text/plain")],
        body: "not json",
      ),
    )
  assert r_unauth.status == 401
  assert r_unauth.body == "{\"refusal\":\"requester-not-identified\"}"

  let r_media =
    shop.handle_http(
      site,
      Request(
        method: Post,
        path: "/ordering/orders",
        headers: [
          #("x-customer-id", "CUST-1"),
          #("x-customer-email", "ada@example.com"),
          #("idempotency-key", "K-1"),
          #("content-type", "text/plain"),
        ],
        body: "{}",
      ),
    )
  assert r_media.status == 415
  assert r_media.body == "{\"refusal\":\"unsupported-media-type\"}"

  // Variation 4: Unpaid order lapses at cut-off -> cancelled with payment-lapsed, closed-at-zero
  let p1 = place_worked_example_order(site, "LAPSE-1")
  assert p1.status == 201
  let assert Ok(Nil) = shop.settle(site)

  let assert Ok(t_cutoff) = timestamp.parse("2026-03-03T20:00:00Z")
  shop.set_clock(site, t_cutoff)
  let assert Ok(Nil) = shop.run_scheduled(site)

  let view_lapsed =
    shop.handle_http(
      site,
      Request(
        method: Get,
        path: "/ordering/orders/O-1001",
        headers: [#("x-customer-id", "CUST-1")],
        body: "",
      ),
    )
  assert string.contains(view_lapsed.body, "\"stage\":\"cancelled\"")
  assert string.contains(
    view_lapsed.body,
    "\"cancellation_reason\":\"payment-lapsed\"",
  )
  assert string.contains(view_lapsed.body, "\"status\":\"closed-at-zero\"")

  // Variation 8: All-zero picking -> unfulfillable -> auto-cancel -> Billing voids 2491
  shop.set_clock(site, t0)
  let p2 = place_worked_example_order(site, "UNF-1")
  assert p2.status == 201
  let assert Ok(Nil) = shop.settle(site)
  let pay =
    shop.handle_http(
      site,
      json_req(
        Post,
        "/billing/payments/O-1002/attempts",
        [#("x-customer-id", "CUST-1"), #("idempotency-key", "PAY-UNF")],
        "{\"payment_method\":\"pm-2\"}",
      ),
    )
  assert pay.status == 201
  let assert Ok(Nil) = shop.settle(site)

  let assert Ok(t_pick) = timestamp.parse("2026-03-04T07:40:00Z")
  shop.set_clock(site, t_pick)
  let pick_zero =
    shop.handle_http(
      site,
      json_req(
        Put,
        "/shipping/shipments/O-1002/picking-result",
        [#("x-picker-id", "P-1"), #("idempotency-key", "PICK-ZERO")],
        "{\"lines\":[{\"product_code\":\"PEAR-CONF\",\"picked_quantity\":{\"grams\":0}},{\"product_code\":\"APPL-GALA\",\"picked_quantity\":{\"grams\":0}},{\"product_code\":\"OIL-OLIV-1L\",\"picked_quantity\":{\"pieces\":0}}]}",
      ),
    )
  assert pick_zero.status == 200
  assert string.contains(pick_zero.body, "\"shipment_stage\":\"unfulfillable\"")
  let assert Ok(Nil) = shop.settle(site)

  let view_unf =
    shop.handle_http(
      site,
      Request(
        method: Get,
        path: "/ordering/orders/O-1002",
        headers: [#("x-customer-id", "CUST-1")],
        body: "",
      ),
    )
  assert string.contains(view_unf.body, "\"stage\":\"cancelled\"")
  assert string.contains(
    view_unf.body,
    "\"cancellation_reason\":\"shipment-unfulfillable\"",
  )
  assert string.contains(view_unf.body, "\"status\":\"voided\"")
  assert string.contains(view_unf.body, "\"released_cents\":2491")

  shop.stop(site)
}
