//// Black-box end-to-end tests driven from `../tests/fixtures/` exercising the full Worked Example,
//// boundary variations, unified HTTP refusal priority, and dev operations controller.

import billing/domain/payment.{ProviderDeclined}
import billing/infra/provider/simulator
import fixtures
import gleam/int
import gleam/json
import gleam/list
import gleam/option.{None}
import gleam/string
import httpkit/request.{type Request, Get, Post, Put, Request}
import httpkit/response.{type Response}
import notifications/domain/recipient.{
  AttemptDeclinedLetter, AwaitingPaymentLetter, ConfirmedLetter, DeliveredLetter,
  DispatchedLetter, RefundedLetter, TotalFinalizedLetter,
}
import notifications/infra/persistence/store as ntf_store
import operations
import ordering/presentation/http/dto as ord_http
import shipping/presentation/http/routes as shp_http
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

fn seed_catalogue_from_fixtures(site: Shop, merchandiser_sub: String) -> Nil {
  let products = fixtures.load_catalogue()
  list.index_map(products, fn(p, idx) {
    let body =
      json.object([
        #("code", json.string(p.code)),
        #("name", json.string(p.name)),
        #("selling_method", json.string(p.selling_method)),
        #("price_cents", json.int(p.price_cents)),
      ])
      |> json.to_string
    let r =
      shop.handle_http(
        site,
        json_req(
          Post,
          "/ordering/products",
          [
            #("x-merchandiser-id", merchandiser_sub),
            #("idempotency-key", "ADD-" <> int.to_string(idx + 1)),
          ],
          body,
        ),
      )
    assert r.status == 201
  })
  Nil
}

fn place_order_from_fixture(
  site: Shop,
  actors: fixtures.ActorsFixture,
  wx: fixtures.WorkedExampleFixture,
  key: String,
) -> Response {
  let body =
    ord_http.encode_place_order_body(ord_http.PlaceOrderBody(
      delivery_date: wx.delivery_date,
      delivery_address: wx.delivery_address,
      delivery_note: None,
      lines: wx.order_lines,
    ))
    |> json.to_string
  shop.handle_http(
    site,
    json_req(
      Post,
      "/ordering/orders",
      [
        #("x-customer-id", actors.customer.sub),
        #("x-customer-email", actors.customer.email),
        #("idempotency-key", key),
      ],
      body,
    ),
  )
}

pub fn full_worked_example_end_to_end_test() {
  let actors = fixtures.load_actors()
  let addr = fixtures.load_delivery_address()
  let wx = fixtures.load_worked_example()
  assert wx.delivery_address == addr

  let site = shop.start(wx.placed_at)
  seed_catalogue_from_fixtures(site, actors.merchandiser_sub)

  // Script pm-1 to decline with "insufficient funds"
  simulator.script_method(
    site.billing.provider,
    "pm-1",
    ProviderDeclined("insufficient funds"),
  )

  // 1. Place order (UC-001) driven directly from worked-example-order.json
  let placed = place_order_from_fixture(site, actors, wx, wx.request_identifier)
  let onum = wx.expected_placement.order_number
  assert placed.status == 201
  assert string.contains(placed.body, "\"order_number\":\"" <> onum <> "\"")
  assert string.contains(
    placed.body,
    "\"estimated_total_cents\":"
      <> int.to_string(wx.expected_placement.estimated_total_cents),
  )
  assert string.contains(
    placed.body,
    "\"maximum_total_cents\":"
      <> int.to_string(wx.expected_placement.maximum_total_cents),
  )
  assert string.contains(
    placed.body,
    "\"order_cut_off\":\"" <> timestamp.to_rfc3339_utc(wx.order_cut_off) <> "\"",
  )

  // Before settle: payment does not exist yet in Billing -> 404 payment-pending without consuming Idempotency-Key!
  let pending_resp =
    shop.handle_http(
      site,
      json_req(
        Post,
        "/billing/payments/" <> onum <> "/attempts",
        [#("x-customer-id", actors.customer.sub), #("idempotency-key", "PAY-1")],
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
        "/billing/payments/" <> onum <> "/attempts",
        [#("x-customer-id", actors.customer.sub), #("idempotency-key", "PAY-1")],
        "{\"payment_method\":\"pm-1\"}",
      ),
    )
  assert pay1.status == 201
  assert string.contains(pay1.body, "\"attempt_status\":\"declined\"")
  assert string.contains(pay1.body, "\"decline_reason\":\"insufficient funds\"")
  let assert Ok(Nil) = shop.settle(site)

  // Payment attempt 2 -> authorized for maximum_total_cents
  let pay2 =
    shop.handle_http(
      site,
      json_req(
        Post,
        "/billing/payments/" <> onum <> "/attempts",
        [#("x-customer-id", actors.customer.sub), #("idempotency-key", "PAY-2")],
        "{\"payment_method\":\"pm-2\"}",
      ),
    )
  assert pay2.status == 201
  assert string.contains(pay2.body, "\"attempt_status\":\"authorized\"")
  assert string.contains(
    pay2.body,
    "\"authorized_cents\":"
      <> int.to_string(wx.expected_placement.maximum_total_cents),
  )
  let assert Ok(Nil) = shop.settle(site)

  // 3. Price update at 15:00 + Variation 1: idempotent replay still returns 201 @ original price
  let assert Ok(t_price) = timestamp.parse("2026-03-02T15:00:00Z")
  shop.set_clock(site, t_price)
  let reprice =
    shop.handle_http(
      site,
      json_req(
        Put,
        "/ordering/products/PEAR-CONF/price",
        [
          #("x-merchandiser-id", actors.merchandiser_sub),
          #("idempotency-key", "PRC-1"),
        ],
        "{\"price_cents\":249}",
      ),
    )
  assert reprice.status == 200
  let replay = place_order_from_fixture(site, actors, wx, wx.request_identifier)
  assert replay.status == 201
  assert replay.body == placed.body

  // 4. Cut-off reached: cancel refused; picking list shows order with 550g limit
  shop.set_clock(site, wx.order_cut_off)
  let late_cancel =
    shop.handle_http(
      site,
      Request(
        method: Put,
        path: "/ordering/orders/" <> onum <> "/cancellation",
        headers: [
          #("x-customer-id", actors.customer.sub),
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
        headers: [#("x-picker-id", actors.picker_sub)],
        body: "",
      ),
    )
  assert plist.status == 200
  assert string.contains(plist.body, "\"upper_weight_limit_grams\":550")
  assert string.contains(plist.body, "\"upper_weight_limit_grams\":null")

  // 5. Picking at 07:40 -> overweight refused first, then fixture picking result succeeds
  let assert Ok(t_pick) = timestamp.parse("2026-03-04T07:40:00Z")
  shop.set_clock(site, t_pick)
  let overweight =
    shop.handle_http(
      site,
      json_req(
        Put,
        "/shipping/shipments/" <> onum <> "/picking-result",
        [
          #("x-picker-id", actors.picker_sub),
          #("idempotency-key", "PICK-BAD"),
        ],
        "{\"lines\":[{\"product_code\":\"PEAR-CONF\",\"picked_quantity\":{\"grams\":551}},{\"product_code\":\"APPL-GALA\",\"picked_quantity\":{\"grams\":0}},{\"product_code\":\"OIL-OLIV-1L\",\"picked_quantity\":{\"pieces\":2}}]}",
      ),
    )
  assert overweight.status == 422
  assert string.contains(overweight.body, "weight-out-of-bounds")

  let pick_body =
    shp_http.encode_picking_result_body(wx.picking_lines) |> json.to_string
  let pick_ok =
    shop.handle_http(
      site,
      json_req(
        Put,
        "/shipping/shipments/" <> onum <> "/picking-result",
        [#("x-picker-id", actors.picker_sub), #("idempotency-key", "PICK-1")],
        pick_body,
      ),
    )
  assert pick_ok.status == 200
  assert string.contains(pick_ok.body, "\"shipment_stage\":\"picked\"")
  let assert Ok(Nil) = shop.settle(site)

  // 6. Dispatch from fixture
  shop.set_clock(site, wx.dispatch.handed_over_at)
  let disp_body =
    json.object([
      #("tracking_number", json.string(wx.dispatch.tracking_number)),
      #(
        "handed_over_at",
        json.string(timestamp.to_rfc3339_utc(wx.dispatch.handed_over_at)),
      ),
    ])
    |> json.to_string
  let disp =
    shop.handle_http(
      site,
      json_req(
        Put,
        "/shipping/shipments/" <> onum <> "/dispatch",
        [#("x-carrier-id", actors.carrier_sub)],
        disp_body,
      ),
    )
  assert disp.status == 200
  let assert Ok(Nil) = shop.settle(site)

  // 7. Delivery outcome from fixture (first verify missing delivered_at -> 422)
  shop.set_clock(site, wx.delivery.delivered_at)
  let missing_ts =
    shop.handle_http(
      site,
      json_req(
        Put,
        "/shipping/shipments/" <> onum <> "/delivery-outcome",
        [#("x-carrier-id", actors.carrier_sub)],
        "{\"outcome\":\"delivered\"}",
      ),
    )
  assert missing_ts.status == 422
  assert missing_ts.body == "{\"refusal\":\"delivery-timestamp-missing\"}"

  let deliv_body =
    json.object([
      #("outcome", json.string(wx.delivery.outcome)),
      #(
        "delivered_at",
        json.string(timestamp.to_rfc3339_utc(wx.delivery.delivered_at)),
      ),
    ])
    |> json.to_string
  let deliv =
    shop.handle_http(
      site,
      json_req(
        Put,
        "/shipping/shipments/" <> onum <> "/delivery-outcome",
        [#("x-carrier-id", actors.carrier_sub)],
        deliv_body,
      ),
    )
  assert deliv.status == 200
  let assert Ok(Nil) = shop.settle(site)

  // 8. Line refund from fixture
  let assert Ok(t_refund) = timestamp.parse("2026-03-05T09:00:00Z")
  shop.set_clock(site, t_refund)
  let ref_body =
    json.object([
      #("product_code", json.string(wx.line_refund.product_code)),
      #("reason", json.string(wx.line_refund.reason)),
    ])
    |> json.to_string
  let ref_resp =
    shop.handle_http(
      site,
      json_req(
        Post,
        "/ordering/orders/" <> onum <> "/line-refunds",
        [
          #("x-customer-id", actors.customer.sub),
          #("idempotency-key", "REF-REQ-1"),
        ],
        ref_body,
      ),
    )
  assert ref_resp.status == 201
  assert string.contains(
    ref_resp.body,
    "\"reference\":\"" <> wx.line_refund.expected_reference <> "\"",
  )
  assert string.contains(
    ref_resp.body,
    "\"amount_cents\":" <> int.to_string(wx.line_refund.expected_amount_cents),
  )
  let assert Ok(Nil) = shop.settle(site)

  // 9. Track order (UC-010) confirms exact Worked Example financial summary from fixture
  let view =
    shop.handle_http(
      site,
      Request(
        method: Get,
        path: "/ordering/orders/" <> onum,
        headers: [#("x-customer-id", actors.customer.sub)],
        body: "",
      ),
    )
  assert view.status == 200
  assert string.contains(view.body, "\"stage\":\"delivered\"")
  assert string.contains(
    view.body,
    "\"final_total_cents\":"
      <> int.to_string(wx.expected_finalization.final_total_cents),
  )
  assert string.contains(
    view.body,
    "\"authorized_cents\":"
      <> int.to_string(wx.expected_placement.maximum_total_cents),
  )
  assert string.contains(
    view.body,
    "\"captured_cents\":"
      <> int.to_string(wx.expected_finalization.final_total_cents),
  )
  assert string.contains(
    view.body,
    "\"released_cents\":"
      <> int.to_string(wx.expected_finalization.released_cents),
  )
  assert string.contains(
    view.body,
    "\"refunded_cents\":" <> int.to_string(wx.line_refund.expected_amount_cents),
  )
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
  let actors = fixtures.load_actors()
  let wx = fixtures.load_worked_example()
  let site = shop.start(wx.placed_at)
  seed_catalogue_from_fixtures(site, actors.merchandiser_sub)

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
          #("x-customer-id", actors.customer.sub),
          #("x-customer-email", actors.customer.email),
          #("idempotency-key", "K-1"),
          #("content-type", "text/plain"),
        ],
        body: "{}",
      ),
    )
  assert r_media.status == 415
  assert r_media.body == "{\"refusal\":\"unsupported-media-type\"}"

  // Variation 4: Unpaid order lapses at cut-off -> cancelled with payment-lapsed, closed-at-zero
  let p1 = place_order_from_fixture(site, actors, wx, "LAPSE-1")
  assert p1.status == 201
  let assert Ok(Nil) = shop.settle(site)

  shop.set_clock(site, wx.order_cut_off)
  let assert Ok(Nil) = shop.run_scheduled(site)

  let view_lapsed =
    shop.handle_http(
      site,
      Request(
        method: Get,
        path: "/ordering/orders/O-1001",
        headers: [#("x-customer-id", actors.customer.sub)],
        body: "",
      ),
    )
  assert string.contains(view_lapsed.body, "\"stage\":\"cancelled\"")
  assert string.contains(
    view_lapsed.body,
    "\"cancellation_reason\":\"payment-lapsed\"",
  )
  assert string.contains(view_lapsed.body, "\"status\":\"closed-at-zero\"")

  // Variation 8: All-zero picking -> unfulfillable -> auto-cancel -> Billing voids maximum_total_cents
  shop.set_clock(site, wx.placed_at)
  let p2 = place_order_from_fixture(site, actors, wx, "UNF-1")
  assert p2.status == 201
  let assert Ok(Nil) = shop.settle(site)
  let pay =
    shop.handle_http(
      site,
      json_req(
        Post,
        "/billing/payments/O-1002/attempts",
        [
          #("x-customer-id", actors.customer.sub),
          #("idempotency-key", "PAY-UNF"),
        ],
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
        [
          #("x-picker-id", actors.picker_sub),
          #("idempotency-key", "PICK-ZERO"),
        ],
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
        headers: [#("x-customer-id", actors.customer.sub)],
        body: "",
      ),
    )
  assert string.contains(view_unf.body, "\"stage\":\"cancelled\"")
  assert string.contains(
    view_unf.body,
    "\"cancellation_reason\":\"shipment-unfulfillable\"",
  )
  assert string.contains(view_unf.body, "\"status\":\"voided\"")
  assert string.contains(
    view_unf.body,
    "\"released_cents\":"
      <> int.to_string(wx.expected_placement.maximum_total_cents),
  )

  shop.stop(site)
}
