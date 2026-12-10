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
  shop.stop(site)
}

pub fn duplicate_event_delivery_is_no_op_across_all_four_contexts_test() {
  let #(site, actors, wx) = setup_site_with_catalogue()
  advance_to_dispatched(site, actors, wx)

  let ord_before = ord_store.snapshot(site.ordering.store)
  let bil_before = bil_store.snapshot(site.billing.store)
  let shp_before = shp_store.snapshot(site.shipping.store)
  let ntf_emails_before =
    list.length(ntf_store.sent_letters(site.notifications.mail_sink))
  let provider_calls_before =
    list.length(simulator.received_instructions(site.billing.provider))

  // Re-publish EVERY previously handled message across all 4 contexts with identical event_id!
  let duplicates = [
    // Ordering handled Billing/Shipping events
    bus.Message(
      id: "bil-evt-1",
      topic: "billing.payment-authorized",
      key: "O-1001",
      payload: "{\"event_id\":\"bil-evt-1\",\"event_type\":\"payment-authorized\",\"order_number\":\"O-1001\",\"occurred_at\":\"2026-03-02T10:15:00Z\",\"data\":{\"authorized_amount_cents\":2491}}",
    ),
    bus.Message(
      id: "shp-evt-1",
      topic: "shipping.shipment-picked",
      key: "O-1001",
      payload: "{\"event_id\":\"shp-evt-1\",\"event_type\":\"shipment-picked\",\"order_number\":\"O-1001\",\"occurred_at\":\"2026-03-04T07:40:00Z\",\"data\":{\"lines\":[{\"product_code\":\"PEAR-CONF\",\"picked_quantity\":{\"grams\":540}}]}}",
    ),
    // Billing & Notifications handled Ordering events
    bus.Message(
      id: "ord-evt-1",
      topic: "ordering.order-placed",
      key: "O-1001",
      payload: "{\"event_id\":\"ord-evt-1\",\"event_type\":\"order-placed\",\"order_number\":\"O-1001\",\"occurred_at\":\"2026-03-02T10:15:00Z\",\"data\":{\"customer_id\":\"CUST-1\",\"customer_email\":\"ada@example.com\",\"delivery_date\":\"2026-03-04\",\"order_cut_off\":\"2026-03-03T20:00:00Z\",\"delivery_address\":{\"recipient_name\":\"Ada Lovelace\",\"street_and_number\":\"12 High St\",\"city\":\"London\",\"postcode\":\"SW1A 1AA\"},\"lines\":[],\"delivery_fee_cents\":490,\"estimated_total_cents\":2471,\"maximum_total_cents\":2491}}",
    ),
    bus.Message(
      id: "ord-evt-2",
      topic: "ordering.order-confirmed",
      key: "O-1001",
      payload: "{\"event_id\":\"ord-evt-2\",\"event_type\":\"order-confirmed\",\"order_number\":\"O-1001\",\"occurred_at\":\"2026-03-02T10:15:00Z\",\"data\":{\"delivery_date\":\"2026-03-04\",\"order_cut_off\":\"2026-03-03T20:00:00Z\",\"delivery_address\":{\"recipient_name\":\"Ada Lovelace\",\"street_and_number\":\"12 High St\",\"city\":\"London\",\"postcode\":\"SW1A 1AA\"},\"lines\":[]}}",
    ),
    bus.Message(
      id: "ord-evt-3",
      topic: "ordering.order-total-finalized",
      key: "O-1001",
      payload: "{\"event_id\":\"ord-evt-3\",\"event_type\":\"order-total-finalized\",\"order_number\":\"O-1001\",\"occurred_at\":\"2026-03-04T07:40:00Z\",\"data\":{\"lines\":[],\"delivery_fee_cents\":490,\"final_merchandise_total_cents\":1889,\"final_total_cents\":2379}}",
    ),
    // Shipping & Notifications handled Dispatched
    bus.Message(
      id: "shp-evt-2",
      topic: "shipping.shipment-dispatched",
      key: "O-1001",
      payload: "{\"event_id\":\"shp-evt-2\",\"event_type\":\"shipment-dispatched\",\"order_number\":\"O-1001\",\"occurred_at\":\"2026-03-04T08:30:00Z\",\"data\":{\"carrier_id\":\"C-1\",\"tracking_number\":\"TRACK-22\",\"handed_over_at\":\"2026-03-04T08:30:00Z\"}}",
    ),
  ]
  list.each(duplicates, fn(m) {
    let assert Ok(Nil) = bus.publish(site.bus, m)
    Nil
  })
  let assert Ok(Nil) = shop.settle(site)

  assert ord_store.snapshot(site.ordering.store) == ord_before
  assert bil_store.snapshot(site.billing.store) == bil_before
  assert shp_store.snapshot(site.shipping.store) == shp_before
  assert list.length(ntf_store.sent_letters(site.notifications.mail_sink))
    == ntf_emails_before
  assert list.length(simulator.received_instructions(site.billing.provider))
    == provider_calls_before
  shop.stop(site)
}
