//// One test per `# Examples` row for BR-GEN-001 (7 rows) & BR-GEN-002 (2 rows),
//// plus exhaustive cross-context idempotence, duplicate-event, and cross-customer isolation tests.

import billing/domain/payment.{ProviderAccepted, ProviderUnavailable}
import billing/infra/persistence/store as bil_store
import billing/infra/provider/simulator
import fixtures
import gleam/dict
import gleam/int
import gleam/json
import gleam/list
import gleam/option.{None, Some}
import gleam/string
import httpkit/request.{type Request, Get, Post, Put, Request}
import memstore/bus
import notifications/infra/persistence/store as ntf_store
import ordering/infra/persistence/store as ord_store
import ordering/presentation/http/dto as ord_http
import shipping/infra/persistence/store as shp_store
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

fn setup_site_with_catalogue() -> #(
  Shop,
  fixtures.ActorsFixture,
  fixtures.WorkedExampleFixture,
) {
  let actors = fixtures.load_actors()
  let wx = fixtures.load_worked_example()
  let site = shop.start(wx.placed_at)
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
            #("x-merchandiser-id", actors.merchandiser_sub),
            #("idempotency-key", "CAT-" <> int.to_string(idx)),
          ],
          body,
        ),
      )
    assert r.status == 201
  })
  #(site, actors, wx)
}

fn place_wx(
  site: Shop,
  actors: fixtures.ActorsFixture,
  wx: fixtures.WorkedExampleFixture,
  key: String,
) {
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

fn advance_to_dispatched(
  site: Shop,
  actors: fixtures.ActorsFixture,
  wx: fixtures.WorkedExampleFixture,
) -> Nil {
  let r1 = place_wx(site, actors, wx, "REQ-100")
  assert r1.status == 201
  let assert Ok(Nil) = shop.settle(site)
  let pay =
    shop.handle_http(
      site,
      json_req(
        Post,
        "/billing/payments/O-1001/attempts",
        [
          #("x-customer-id", actors.customer.sub),
          #("idempotency-key", "PAY-OK"),
        ],
        "{\"payment_method\":\"pm-1\"}",
      ),
    )
  assert pay.status == 201
  let assert Ok(Nil) = shop.settle(site)
  let assert Ok(t_pick) = timestamp.parse("2026-03-04T07:40:00Z")
  shop.set_clock(site, t_pick)
  let pick =
    shop.handle_http(
      site,
      json_req(
        Put,
        "/shipping/shipments/O-1001/picking-result",
        [#("x-picker-id", actors.picker_sub), #("idempotency-key", "PICK-OK")],
        "{\"lines\":[{\"product_code\":\"PEAR-CONF\",\"picked_quantity\":{\"grams\":540}},{\"product_code\":\"APPL-GALA\",\"picked_quantity\":{\"grams\":0}},{\"product_code\":\"OIL-OLIV-1L\",\"picked_quantity\":{\"pieces\":2}}]}",
      ),
    )
  assert pick.status == 200
  let assert Ok(Nil) = shop.settle(site)
  shop.set_clock(site, wx.dispatch.handed_over_at)
  let disp =
    shop.handle_http(
      site,
      json_req(
        Put,
        "/shipping/shipments/O-1001/dispatch",
        [#("x-carrier-id", actors.carrier_sub)],
        "{\"tracking_number\":\"TRACK-22\",\"handed_over_at\":\"2026-03-04T08:30:00Z\"}",
      ),
    )
  assert disp.status == 200
  let assert Ok(Nil) = shop.settle(site)
  Nil
}

// --- BR-GEN-001 (7 rows) ---

pub fn br_gen_001_row_1_identical_place_order_replay_returns_original_test() {
  let #(site, actors, wx) = setup_site_with_catalogue()
  let r1 = place_wx(site, actors, wx, "REQ-100")
  let r2 = place_wx(site, actors, wx, "REQ-100")
  assert r1.status == 201
  assert r2.status == 201
  assert r1.body == r2.body
  assert dict.size(ord_store.snapshot(site.ordering.store).orders) == 1
  shop.stop(site)
}

pub fn br_gen_001_row_2_conflicting_place_order_payload_returns_409_test() {
  let #(site, actors, wx) = setup_site_with_catalogue()
  let r1 = place_wx(site, actors, wx, "REQ-100")
  assert r1.status == 201
  let r2 =
    shop.handle_http(
      site,
      json_req(
        Post,
        "/ordering/orders",
        [
          #("x-customer-id", actors.customer.sub),
          #("x-customer-email", actors.customer.email),
          #("idempotency-key", "REQ-100"),
        ],
        "{\"delivery_date\":\"2026-03-04\",\"delivery_address\":{\"recipient_name\":\"Ada Lovelace\",\"street_and_number\":\"12 High St\",\"city\":\"London\",\"postcode\":\"SW1A 1AA\"},\"lines\":[{\"product_code\":\"PEAR-CONF\",\"requested_quantity\":{\"grams\":600}},{\"product_code\":\"APPL-GALA\",\"requested_quantity\":{\"grams\":500}},{\"product_code\":\"OIL-OLIV-1L\",\"requested_quantity\":{\"pieces\":2}}]}",
      ),
    )
  assert r2.status == 409
  assert r2.body == "{\"refusal\":\"request-identifier-conflict\"}"
  shop.stop(site)
}

pub fn br_gen_001_row_3_uc002_replay_reflects_live_status_with_single_instruction_test() {
  let #(site, actors, wx) = setup_site_with_catalogue()
  let _ = place_wx(site, actors, wx, "REQ-100")
  let assert Ok(Nil) = shop.settle(site)

  simulator.script_instruction(site.billing.provider, "ATT-O-1001-1", [
    ProviderUnavailable("timeout"),
    ProviderAccepted,
  ])
  let p1 =
    shop.handle_http(
      site,
      json_req(
        Post,
        "/billing/payments/O-1001/attempts",
        [
          #("x-customer-id", actors.customer.sub),
          #("idempotency-key", "REQ-200"),
        ],
        "{\"payment_method\":\"pm-1\"}",
      ),
    )
  assert p1.status == 202
  assert string.contains(p1.body, "\"attempt_status\":\"processing\"")

  // Replay while still processing -> 202, still single provider instruction
  let p2 =
    shop.handle_http(
      site,
      json_req(
        Post,
        "/billing/payments/O-1001/attempts",
        [
          #("x-customer-id", actors.customer.sub),
          #("idempotency-key", "REQ-200"),
        ],
        "{\"payment_method\":\"pm-1\"}",
      ),
    )
  assert p2.status == 202
  assert list.length(simulator.received_instructions(site.billing.provider))
    == 1

  // Reconcile -> settled authorized; replay with REQ-200 now returns 201 authorized
  let assert Ok(Nil) = shop.run_scheduled(site)
  let p3 =
    shop.handle_http(
      site,
      json_req(
        Post,
        "/billing/payments/O-1001/attempts",
        [
          #("x-customer-id", actors.customer.sub),
          #("idempotency-key", "REQ-200"),
        ],
        "{\"payment_method\":\"pm-1\"}",
      ),
    )
  assert p3.status == 201
  assert string.contains(p3.body, "\"attempt_status\":\"authorized\"")
  assert list.length(simulator.received_instructions(site.billing.provider))
    == 1
  shop.stop(site)
}

pub fn br_gen_001_row_4_uc002_payment_pending_does_not_consume_key_test() {
  let #(site, actors, wx) = setup_site_with_catalogue()
  let _ = place_wx(site, actors, wx, "REQ-100")
  // Before settle: 404 payment-pending
  let r1 =
    shop.handle_http(
      site,
      json_req(
        Post,
        "/billing/payments/O-1001/attempts",
        [
          #("x-customer-id", actors.customer.sub),
          #("idempotency-key", "REQ-201"),
        ],
        "{\"payment_method\":\"pm-1\"}",
      ),
    )
  assert r1.status == 404
  let assert Ok(Nil) = shop.settle(site)
  // After BIL-R001: same REQ-201 processed normally
  let r2 =
    shop.handle_http(
      site,
      json_req(
        Post,
        "/billing/payments/O-1001/attempts",
        [
          #("x-customer-id", actors.customer.sub),
          #("idempotency-key", "REQ-201"),
        ],
        "{\"payment_method\":\"pm-1\"}",
      ),
    )
  assert r2.status == 201
  shop.stop(site)
}

pub fn br_gen_001_row_5_identical_dispatch_replay_returns_200_test() {
  let #(site, actors, wx) = setup_site_with_catalogue()
  advance_to_dispatched(site, actors, wx)
  let replay =
    shop.handle_http(
      site,
      json_req(
        Put,
        "/shipping/shipments/O-1001/dispatch",
        [#("x-carrier-id", actors.carrier_sub)],
        "{\"tracking_number\":\"TRACK-22\",\"handed_over_at\":\"2026-03-04T08:30:00Z\"}",
      ),
    )
  assert replay.status == 200
  shop.stop(site)
}

pub fn br_gen_001_row_6_dispatch_tracking_conflict_returns_409_test() {
  let #(site, actors, wx) = setup_site_with_catalogue()
  advance_to_dispatched(site, actors, wx)
  let conflict =
    shop.handle_http(
      site,
      json_req(
        Put,
        "/shipping/shipments/O-1001/dispatch",
        [#("x-carrier-id", actors.carrier_sub)],
        "{\"tracking_number\":\"TRACK-23\",\"handed_over_at\":\"2026-03-04T08:30:00Z\"}",
      ),
    )
  assert conflict.status == 409
  assert conflict.body == "{\"refusal\":\"dispatch-conflict\"}"
  shop.stop(site)
}

pub fn br_gen_001_row_7_dispatch_handover_conflict_returns_409_test() {
  let #(site, actors, wx) = setup_site_with_catalogue()
  advance_to_dispatched(site, actors, wx)
  let conflict =
    shop.handle_http(
      site,
      json_req(
        Put,
        "/shipping/shipments/O-1001/dispatch",
        [#("x-carrier-id", actors.carrier_sub)],
        "{\"tracking_number\":\"TRACK-22\",\"handed_over_at\":\"2026-03-04T08:45:00Z\"}",
      ),
    )
  assert conflict.status == 409
  assert conflict.body == "{\"refusal\":\"dispatch-conflict\"}"
  shop.stop(site)
}

// --- BR-GEN-002 (2 rows + all customer-scoped UCs: UC-002, UC-003, UC-009, UC-010) ---

pub fn br_gen_002_row_1_order_owner_allowed_across_customer_ucs_test() {
  let #(site, actors, wx) = setup_site_with_catalogue()
  advance_to_dispatched(site, actors, wx)
  shop.set_clock(site, wx.delivery.delivered_at)
  let del =
    shop.handle_http(
      site,
      json_req(
        Put,
        "/shipping/shipments/O-1001/delivery-outcome",
        [#("x-carrier-id", actors.carrier_sub)],
        "{\"outcome\":\"delivered\",\"delivered_at\":\"2026-03-04T11:20:00Z\"}",
      ),
    )
  assert del.status == 200
  let assert Ok(Nil) = shop.settle(site)

  let view =
    shop.handle_http(
      site,
      Request(
        method: Get,
        path: "/ordering/orders/O-1001",
        headers: [#("x-customer-id", actors.customer.sub)],
        body: "",
      ),
    )
  assert view.status == 200

  let refund =
    shop.handle_http(
      site,
      json_req(
        Post,
        "/ordering/orders/O-1001/line-refunds",
        [
          #("x-customer-id", actors.customer.sub),
          #("idempotency-key", "OWN-REF"),
        ],
        "{\"product_code\":\"PEAR-CONF\",\"reason\":\"poor-quality\"}",
      ),
    )
  assert refund.status == 201
  shop.stop(site)
}

pub fn br_gen_002_row_2_other_customer_uniformly_refused_across_uc002_uc003_uc009_uc010_test() {
  let #(site, actors, wx) = setup_site_with_catalogue()
  let _ = place_wx(site, actors, wx, "REQ-100")
  let assert Ok(Nil) = shop.settle(site)

  // CUST-2 on UC-010 Track -> 404 order-not-found (same as nonexistent order)
  let track_other =
    shop.handle_http(
      site,
      Request(
        method: Get,
        path: "/ordering/orders/O-1001",
        headers: [#("x-customer-id", actors.other_customer.sub)],
        body: "",
      ),
    )
  assert track_other.status == 404
  assert track_other.body == "{\"refusal\":\"order-not-found\"}"

  // CUST-2 on UC-002 Pay -> 404 payment-pending (uniform ownership refusal)
  let pay_other =
    shop.handle_http(
      site,
      json_req(
        Post,
        "/billing/payments/O-1001/attempts",
        [
          #("x-customer-id", actors.other_customer.sub),
          #("idempotency-key", "OTHER-PAY"),
        ],
        "{\"payment_method\":\"pm-1\"}",
      ),
    )
  assert pay_other.status == 404
  assert pay_other.body == "{\"refusal\":\"payment-pending\"}"

  // CUST-2 on UC-003 Cancel -> 404 order-not-found
  let cancel_other =
    shop.handle_http(
      site,
      Request(
        method: Put,
        path: "/ordering/orders/O-1001/cancellation",
        headers: [
          #("x-customer-id", actors.other_customer.sub),
          #("idempotency-key", "OTHER-CAN"),
        ],
        body: "",
      ),
    )
  assert cancel_other.status == 404
  assert cancel_other.body == "{\"refusal\":\"order-not-found\"}"

  // Advance order to delivered, then CUST-2 tries UC-009 Line Refund -> 404 order-not-found
  let _ =
    shop.handle_http(
      site,
      json_req(
        Post,
        "/billing/payments/O-1001/attempts",
        [
          #("x-customer-id", actors.customer.sub),
          #("idempotency-key", "PAY-1"),
        ],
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
        [#("x-picker-id", actors.picker_sub), #("idempotency-key", "PK-1")],
        "{\"lines\":[{\"product_code\":\"PEAR-CONF\",\"picked_quantity\":{\"grams\":540}},{\"product_code\":\"APPL-GALA\",\"picked_quantity\":{\"grams\":0}},{\"product_code\":\"OIL-OLIV-1L\",\"picked_quantity\":{\"pieces\":2}}]}",
      ),
    )
  let assert Ok(Nil) = shop.settle(site)
  shop.set_clock(site, wx.dispatch.handed_over_at)
  let _ =
    shop.handle_http(
      site,
      json_req(
        Put,
        "/shipping/shipments/O-1001/dispatch",
        [#("x-carrier-id", actors.carrier_sub)],
        "{\"tracking_number\":\"TRACK-OWN\",\"handed_over_at\":\"2026-03-04T08:30:00Z\"}",
      ),
    )
  let assert Ok(Nil) = shop.settle(site)
  shop.set_clock(site, wx.delivery.delivered_at)
  let _ =
    shop.handle_http(
      site,
      json_req(
        Put,
        "/shipping/shipments/O-1001/delivery-outcome",
        [#("x-carrier-id", actors.carrier_sub)],
        "{\"outcome\":\"delivered\",\"delivered_at\":\"2026-03-04T11:20:00Z\"}",
      ),
    )
  let assert Ok(Nil) = shop.settle(site)

  let refund_other =
    shop.handle_http(
      site,
      json_req(
        Post,
        "/ordering/orders/O-1001/line-refunds",
        [
          #("x-customer-id", actors.other_customer.sub),
          #("idempotency-key", "OTHER-REF"),
        ],
        "{\"product_code\":\"PEAR-CONF\",\"reason\":\"poor-quality\"}",
      ),
    )
  assert refund_other.status == 404
  assert refund_other.body == "{\"refusal\":\"order-not-found\"}"
  shop.stop(site)
}

// ============================================================================
// Additional Cross-Context Idempotence & Duplicate-Event Coverage (All 4 Contexts)
// ============================================================================

pub fn cross_context_command_idempotence_and_conflict_test() {
  let #(site, actors, wx) = setup_site_with_catalogue()

  // 1. Catalogue UC-011/012/013 replay & conflict
  let add1 =
    shop.handle_http(
      site,
      json_req(
        Post,
        "/ordering/products",
        [
          #("x-merchandiser-id", actors.merchandiser_sub),
          #("idempotency-key", "CAT-0"),
        ],
        "{\"code\":\"PEAR-CONF\",\"name\":\"Conference pears\",\"selling_method\":\"weighed\",\"price_cents\":201}",
      ),
    )
  assert add1.status == 201
  let add_conflict =
    shop.handle_http(
      site,
      json_req(
        Post,
        "/ordering/products",
        [
          #("x-merchandiser-id", actors.merchandiser_sub),
          #("idempotency-key", "CAT-0"),
        ],
        "{\"code\":\"PEAR-CONF\",\"name\":\"Different\",\"selling_method\":\"weighed\",\"price_cents\":201}",
      ),
    )
  assert add_conflict.status == 409

  // 2. Ordering UC-003 cancel replay & cross-op conflict (reusing REQ-100 on cancel!)
  let _ = place_wx(site, actors, wx, "REQ-100")
  let cross_op =
    shop.handle_http(
      site,
      Request(
        method: Put,
        path: "/ordering/orders/O-1001/cancellation",
        headers: [
          #("x-customer-id", actors.customer.sub),
          #("idempotency-key", "REQ-100"),
        ],
        body: "",
      ),
    )
  assert cross_op.status == 409
  assert cross_op.body == "{\"refusal\":\"request-identifier-conflict\"}"

  let c1 =
    shop.handle_http(
      site,
      Request(
        method: Put,
        path: "/ordering/orders/O-1001/cancellation",
        headers: [
          #("x-customer-id", actors.customer.sub),
          #("idempotency-key", "CAN-1"),
        ],
        body: "",
      ),
    )
  let c2 =
    shop.handle_http(
      site,
      Request(
        method: Put,
        path: "/ordering/orders/O-1001/cancellation",
        headers: [
          #("x-customer-id", actors.customer.sub),
          #("idempotency-key", "CAN-1"),
        ],
        body: "",
      ),
    )
  assert c1.status == 200
  assert c2.status == 200
  assert c1.body == c2.body

  // 3. Billing UC-002 conflict on different payment method for same key
  let _ = place_wx(site, actors, wx, "REQ-102")
  let assert Ok(Nil) = shop.settle(site)
  let pay1 =
    shop.handle_http(
      site,
      json_req(
        Post,
        "/billing/payments/O-1002/attempts",
        [
          #("x-customer-id", actors.customer.sub),
          #("idempotency-key", "PAY-K"),
        ],
        "{\"payment_method\":\"pm-1\"}",
      ),
    )
  assert pay1.status == 201
  let pay_conflict =
    shop.handle_http(
      site,
      json_req(
        Post,
        "/billing/payments/O-1002/attempts",
        [
          #("x-customer-id", actors.customer.sub),
          #("idempotency-key", "PAY-K"),
        ],
        "{\"payment_method\":\"pm-2\"}",
      ),
    )
  assert pay_conflict.status == 409
  let assert Ok(Nil) = shop.settle(site)

  // 4. Shipping UC-006 pick replay & conflict (different picked grams under same key)
  let assert Ok(t_pick) = timestamp.parse("2026-03-04T07:40:00Z")
  shop.set_clock(site, t_pick)
  let pk1 =
    shop.handle_http(
      site,
      json_req(
        Put,
        "/shipping/shipments/O-1002/picking-result",
        [#("x-picker-id", actors.picker_sub), #("idempotency-key", "PK-K")],
        "{\"lines\":[{\"product_code\":\"PEAR-CONF\",\"picked_quantity\":{\"grams\":540}},{\"product_code\":\"APPL-GALA\",\"picked_quantity\":{\"grams\":0}},{\"product_code\":\"OIL-OLIV-1L\",\"picked_quantity\":{\"pieces\":2}}]}",
      ),
    )
  let pk_replay =
    shop.handle_http(
      site,
      json_req(
        Put,
        "/shipping/shipments/O-1002/picking-result",
        [#("x-picker-id", actors.picker_sub), #("idempotency-key", "PK-K")],
        "{\"lines\":[{\"product_code\":\"PEAR-CONF\",\"picked_quantity\":{\"grams\":540}},{\"product_code\":\"APPL-GALA\",\"picked_quantity\":{\"grams\":0}},{\"product_code\":\"OIL-OLIV-1L\",\"picked_quantity\":{\"pieces\":2}}]}",
      ),
    )
  let pk_conflict =
    shop.handle_http(
      site,
      json_req(
        Put,
        "/shipping/shipments/O-1002/picking-result",
        [#("x-picker-id", actors.picker_sub), #("idempotency-key", "PK-K")],
        "{\"lines\":[{\"product_code\":\"PEAR-CONF\",\"picked_quantity\":{\"grams\":500}},{\"product_code\":\"APPL-GALA\",\"picked_quantity\":{\"grams\":0}},{\"product_code\":\"OIL-OLIV-1L\",\"picked_quantity\":{\"pieces\":2}}]}",
      ),
    )
  assert pk1.status == 200
  assert pk_replay.status == 200
  assert pk_conflict.status == 409

  // 5. Ordering UC-009 line-refund Idempotency-Key replay & conflict
  let assert Ok(Nil) = shop.settle(site)
  shop.set_clock(site, wx.dispatch.handed_over_at)
  let _ =
    shop.handle_http(
      site,
      json_req(
        Put,
        "/shipping/shipments/O-1002/dispatch",
        [#("x-carrier-id", actors.carrier_sub)],
        "{\"tracking_number\":\"TRACK-IDEM\",\"handed_over_at\":\"2026-03-04T08:30:00Z\"}",
      ),
    )
  let assert Ok(Nil) = shop.settle(site)
  shop.set_clock(site, wx.delivery.delivered_at)
  let _ =
    shop.handle_http(
      site,
      json_req(
        Put,
        "/shipping/shipments/O-1002/delivery-outcome",
        [#("x-carrier-id", actors.carrier_sub)],
        "{\"outcome\":\"delivered\",\"delivered_at\":\"2026-03-04T11:20:00Z\"}",
      ),
    )
  let assert Ok(Nil) = shop.settle(site)
  let assert Ok(t_ref) = timestamp.parse("2026-03-05T09:00:00Z")
  shop.set_clock(site, t_ref)
  let ref1 =
    shop.handle_http(
      site,
      json_req(
        Post,
        "/ordering/orders/O-1002/line-refunds",
        [
          #("x-customer-id", actors.customer.sub),
          #("idempotency-key", "REF-KEY-1"),
        ],
        "{\"product_code\":\"PEAR-CONF\",\"reason\":\"poor-quality\"}",
      ),
    )
  let ref_replay =
    shop.handle_http(
      site,
      json_req(
        Post,
        "/ordering/orders/O-1002/line-refunds",
        [
          #("x-customer-id", actors.customer.sub),
          #("idempotency-key", "REF-KEY-1"),
        ],
        "{\"product_code\":\"PEAR-CONF\",\"reason\":\"poor-quality\"}",
      ),
    )
  let ref_conflict =
    shop.handle_http(
      site,
      json_req(
        Post,
        "/ordering/orders/O-1002/line-refunds",
        [
          #("x-customer-id", actors.customer.sub),
          #("idempotency-key", "REF-KEY-1"),
        ],
        "{\"product_code\":\"OIL-OLIV-1L\",\"reason\":\"damaged\"}",
      ),
    )
  assert ref1.status == 201
  assert ref_replay.status == 201
  assert ref_replay.body == ref1.body
  assert ref_conflict.status == 409
  assert ref_conflict.body == "{\"refusal\":\"request-identifier-conflict\"}"
  shop.stop(site)
}

pub fn duplicate_event_delivery_is_no_op_across_all_four_contexts_test() {
  let #(site, actors, wx) = setup_site_with_catalogue()
  // Run a complete order lifecycle (including decline, authorize, pick, dispatch, deliver, line refund)
  // so every one of the four contexts processes real bus deliveries.
  simulator.script_method(
    site.billing.provider,
    "pm-decline",
    payment.ProviderDeclined("insufficient funds"),
  )
  let r1 = place_wx(site, actors, wx, "REQ-DUP-1")
  assert r1.status == 201
  let assert Ok(Nil) = shop.settle(site)

  let _ =
    shop.handle_http(
      site,
      json_req(
        Post,
        "/billing/payments/O-1001/attempts",
        [
          #("x-customer-id", actors.customer.sub),
          #("idempotency-key", "PAY-D1"),
        ],
        "{\"payment_method\":\"pm-decline\"}",
      ),
    )
  let assert Ok(Nil) = shop.settle(site)

  let _ =
    shop.handle_http(
      site,
      json_req(
        Post,
        "/billing/payments/O-1001/attempts",
        [
          #("x-customer-id", actors.customer.sub),
          #("idempotency-key", "PAY-D2"),
        ],
        "{\"payment_method\":\"pm-ok\"}",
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
        [#("x-picker-id", actors.picker_sub), #("idempotency-key", "PK-D1")],
        "{\"lines\":[{\"product_code\":\"PEAR-CONF\",\"picked_quantity\":{\"grams\":540}},{\"product_code\":\"APPL-GALA\",\"picked_quantity\":{\"grams\":0}},{\"product_code\":\"OIL-OLIV-1L\",\"picked_quantity\":{\"pieces\":2}}]}",
      ),
    )
  let assert Ok(Nil) = shop.settle(site)

  shop.set_clock(site, wx.dispatch.handed_over_at)
  let _ =
    shop.handle_http(
      site,
      json_req(
        Put,
        "/shipping/shipments/O-1001/dispatch",
        [#("x-carrier-id", actors.carrier_sub)],
        "{\"tracking_number\":\"TRACK-DUP\",\"handed_over_at\":\"2026-03-04T08:30:00Z\"}",
      ),
    )
  let assert Ok(Nil) = shop.settle(site)

  shop.set_clock(site, wx.delivery.delivered_at)
  let _ =
    shop.handle_http(
      site,
      json_req(
        Put,
        "/shipping/shipments/O-1001/delivery-outcome",
        [#("x-carrier-id", actors.carrier_sub)],
        "{\"outcome\":\"delivered\",\"delivered_at\":\"2026-03-04T11:20:00Z\"}",
      ),
    )
  let assert Ok(Nil) = shop.settle(site)

  let assert Ok(t_ref) = timestamp.parse("2026-03-05T09:00:00Z")
  shop.set_clock(site, t_ref)
  let _ =
    shop.handle_http(
      site,
      json_req(
        Post,
        "/ordering/orders/O-1001/line-refunds",
        [
          #("x-customer-id", actors.customer.sub),
          #("idempotency-key", "REF-DUP-1"),
        ],
        "{\"product_code\":\"PEAR-CONF\",\"reason\":\"poor-quality\"}",
      ),
    )
  let assert Ok(Nil) = shop.settle(site)

  let real_deliveries = bus.delivered(site.bus)
  // Confirm every bounded context actually received real deliveries from the bus
  assert list.any(real_deliveries, fn(d) { d.subscription == "ordering" })
  assert list.any(real_deliveries, fn(d) { d.subscription == "billing" })
  assert list.any(real_deliveries, fn(d) { d.subscription == "shipping" })
  assert list.any(real_deliveries, fn(d) { d.subscription == "notifications" })

  let ord_before = ord_store.snapshot(site.ordering.store)
  let bil_before = bil_store.snapshot(site.billing.store)
  let shp_before = shp_store.snapshot(site.shipping.store)
  let ntf_before = ntf_store.snapshot(site.notifications.store)
  let ntf_emails_before =
    list.length(ntf_store.sent_letters(site.notifications.mail_sink))
  let provider_calls_before =
    list.length(simulator.received_instructions(site.billing.provider))

  // Re-deliver every real delivery via bus.enqueue_duplicate (bypasses bus publish dedup!)
  list.each(real_deliveries, fn(d) { bus.enqueue_duplicate(site.bus, d) })
  let assert Ok(Nil) = shop.settle(site)

  assert ord_store.snapshot(site.ordering.store) == ord_before
  assert bil_store.snapshot(site.billing.store) == bil_before
  assert shp_store.snapshot(site.shipping.store) == shp_before
  assert ntf_store.snapshot(site.notifications.store) == ntf_before
  assert list.length(ntf_store.sent_letters(site.notifications.mail_sink))
    == ntf_emails_before
  assert list.length(simulator.received_instructions(site.billing.provider))
    == provider_calls_before
  shop.stop(site)
}

pub fn delivery_note_null_idempotence_and_shipping_propagation_test() {
  let #(site, actors, wx) = setup_site_with_catalogue()

  // 1. Place order without delivery_note, then replay with explicit `"delivery_note": null`
  //    under the same Idempotency-Key -> MUST replay 201 (not 409)!
  let r_absent = place_wx(site, actors, wx, "REQ-DN-NULL")
  assert r_absent.status == 201
  assert !string.contains(r_absent.body, "delivery_note")

  let null_body =
    "{\"delivery_date\":\"2026-03-04\",\"delivery_address\":{\"recipient_name\":\"Ada Lovelace\",\"street_and_number\":\"12 High St\",\"city\":\"London\",\"postcode\":\"SW1A 1AA\"},\"delivery_note\":null,\"lines\":[{\"product_code\":\"PEAR-CONF\",\"requested_quantity\":{\"grams\":500}},{\"product_code\":\"APPL-GALA\",\"requested_quantity\":{\"grams\":500}},{\"product_code\":\"OIL-OLIV-1L\",\"requested_quantity\":{\"pieces\":2}}]}"
  let r_null_replay =
    shop.handle_http(
      site,
      json_req(
        Post,
        "/ordering/orders",
        [
          #("x-customer-id", actors.customer.sub),
          #("x-customer-email", actors.customer.email),
          #("idempotency-key", "REQ-DN-NULL"),
        ],
        null_body,
      ),
    )
  assert r_null_replay.status == 201
  assert r_null_replay.body == r_absent.body

  // Replaying same Idempotency-Key with a non-null note conflicts (409)!
  let with_note_body =
    ord_http.encode_place_order_body(ord_http.PlaceOrderBody(
      delivery_date: wx.delivery_date,
      delivery_address: wx.delivery_address,
      delivery_note: Some("Leave by the back gate"),
      lines: wx.order_lines,
    ))
    |> json.to_string
  let r_conflict =
    shop.handle_http(
      site,
      json_req(
        Post,
        "/ordering/orders",
        [
          #("x-customer-id", actors.customer.sub),
          #("x-customer-email", actors.customer.email),
          #("idempotency-key", "REQ-DN-NULL"),
        ],
        with_note_body,
      ),
    )
  assert r_conflict.status == 409
  assert string.contains(r_conflict.body, "request-identifier-conflict")

  // 2. Place a second order WITH a delivery note -> visible in UC-001, UC-010, and UC-005!
  let r_with_note =
    shop.handle_http(
      site,
      json_req(
        Post,
        "/ordering/orders",
        [
          #("x-customer-id", actors.customer.sub),
          #("x-customer-email", actors.customer.email),
          #("idempotency-key", "REQ-DN-WITH"),
        ],
        with_note_body,
      ),
    )
  assert r_with_note.status == 201
  assert string.contains(r_with_note.body, "Leave by the back gate")
  let assert Ok(Nil) = shop.settle(site)

  // Track O-1002 (with note) and O-1001 (without note)
  let track_with =
    shop.handle_http(
      site,
      Request(
        method: Get,
        path: "/ordering/orders/O-1002",
        headers: [#("x-customer-id", actors.customer.sub)],
        body: "",
      ),
    )
  assert track_with.status == 200
  assert string.contains(track_with.body, "Leave by the back gate")

  let track_without =
    shop.handle_http(
      site,
      Request(
        method: Get,
        path: "/ordering/orders/O-1001",
        headers: [#("x-customer-id", actors.customer.sub)],
        body: "",
      ),
    )
  assert track_without.status == 200
  assert !string.contains(track_without.body, "delivery_note")

  // Authorize both orders so Order Confirmed reaches Shipping (with and without note) & Notifications
  let pay1 =
    shop.handle_http(
      site,
      json_req(
        Post,
        "/billing/payments/O-1001/attempts",
        [
          #("x-customer-id", actors.customer.sub),
          #("idempotency-key", "PAY-DN-1"),
        ],
        "{\"payment_method\":\"pm-1\"}",
      ),
    )
  assert pay1.status == 201
  let pay2 =
    shop.handle_http(
      site,
      json_req(
        Post,
        "/billing/payments/O-1002/attempts",
        [
          #("x-customer-id", actors.customer.sub),
          #("idempotency-key", "PAY-DN-2"),
        ],
        "{\"payment_method\":\"pm-1\"}",
      ),
    )
  assert pay2.status == 201
  let assert Ok(Nil) = shop.settle(site)

  // Advance past cut-off -> UC-005 picking list shows O-1002 with delivery_note and O-1001 without
  let assert Ok(t_pick) = timestamp.parse("2026-03-04T07:40:00Z")
  shop.set_clock(site, t_pick)
  let pick_list =
    shop.handle_http(
      site,
      Request(
        method: Get,
        path: "/shipping/picking-list",
        headers: [#("x-picker-id", actors.picker_sub)],
        body: "",
      ),
    )
  assert pick_list.status == 200
  assert string.contains(pick_list.body, "O-1001")
  assert string.contains(pick_list.body, "O-1002")
  assert string.contains(
    pick_list.body,
    "\"delivery_note\":\"Leave by the back gate\"",
  )

  // 3. Invalid delivery note (leading U+0020) returns 422 order-request-invalid with delivery-note-invalid
  let bad_note_body =
    ord_http.encode_place_order_body(ord_http.PlaceOrderBody(
      delivery_date: wx.delivery_date,
      delivery_address: wx.delivery_address,
      delivery_note: Some(" Leading space"),
      lines: wx.order_lines,
    ))
    |> json.to_string
  let r_bad =
    shop.handle_http(
      site,
      json_req(
        Post,
        "/ordering/orders",
        [
          #("x-customer-id", actors.customer.sub),
          #("x-customer-email", actors.customer.email),
          #("idempotency-key", "REQ-DN-BAD"),
        ],
        bad_note_body,
      ),
    )
  assert r_bad.status == 422
  assert string.contains(r_bad.body, "delivery-note-invalid")
  assert string.contains(r_bad.body, "delivery_note")

  shop.stop(site)
}
