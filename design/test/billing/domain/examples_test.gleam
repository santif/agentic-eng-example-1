//// One domain test per `# Examples` row across BR-BIL-001 through BR-BIL-008 (29 rows).

import billing/application/ports as bil_ports
import billing/application/use_cases as bil_uc
import billing/domain/payment.{
  type Payment, AttemptDeclined, AuthorizeInstruction, Authorized, AwaitingReply,
  BillingRefund, CaptureAboveAuthorization, CaptureInstruction, Captured,
  Capturing, Closed, EarlierAttemptAwaitingReply, Lapsed, Open,
  PayOutInstruction, PaymentAuthorizedEvent, PaymentCapturedEvent,
  PaymentClosedToAttempts, PaymentCutOffReached, PaymentLapsedEvent,
  PaymentRefundedEvent, PaymentVoidedEvent, ProviderAccepted, ProviderConflict,
  ProviderDeclined, ProviderUnavailable, RefundAboveCapture, RefundPaid,
  VoidInstruction, Voided,
}
import billing/infra/persistence/store as bil_store
import billing/infra/provider/simulator
import gleam/dict
import gleam/list
import gleam/option.{Some}
import timekit/clock
import timekit/timestamp

fn ts(s: String) -> timestamp.Timestamp {
  let assert Ok(t) = timestamp.parse(s)
  t
}

fn open_2491() -> Payment {
  payment.open_payment("O-1001", "CUST-1", 2491, ts("2026-03-03T20:00:00Z"))
}

fn authorized_2491() -> Payment {
  let p = open_2491()
  let assert Ok(#(p1, _)) =
    payment.initiate_attempt(
      Some(p),
      "CUST-1",
      "pm-2",
      ts("2026-03-02T10:17:00Z"),
      180,
    )
  let dec =
    payment.settle_attempt_reply(
      p1,
      ProviderAccepted,
      ts("2026-03-02T10:17:01Z"),
      15,
    )
  dec.payment
}

fn captured_2379() -> Payment {
  let p = authorized_2491()
  let dec1 = payment.start_capture(p, 2379, ts("2026-03-04T07:40:01Z"))
  let dec2 =
    payment.settle_capture_reply(
      dec1.payment,
      ProviderAccepted,
      ts("2026-03-04T07:40:02Z"),
    )
  dec2.payment
}

// --- BR-BIL-001 (2 rows) ---

pub fn br_bil_001_row_1_authorize_exact_maximum_total_allowed_test() {
  let p = open_2491()
  let assert Ok(#(_, AuthorizeInstruction(amount_cents:, ..))) =
    payment.initiate_attempt(
      Some(p),
      "CUST-1",
      "pm-1",
      ts("2026-03-02T10:17:00Z"),
      180,
    )
  assert amount_cents == 2491
}

pub fn br_bil_001_row_2_authorize_non_maximum_amount_refused_test() {
  let p = open_2491()
  let assert Ok(#(_, AuthorizeInstruction(id:, amount_cents:, valid_until:, ..))) =
    payment.initiate_attempt(
      Some(p),
      "CUST-1",
      "pm-1",
      ts("2026-03-02T10:17:00Z"),
      180,
    )
  assert amount_cents == 2491
  assert amount_cents != 2471
  // Provider enforces parameter immutability: submitting 2471 under the same instruction ID yields 409 conflict
  let clk = clock.fixed(ts("2026-03-02T10:17:00Z"))
  let sim = simulator.new(clk)
  let port = simulator.as_port(sim)
  assert port.instruct(AuthorizeInstruction(
      id,
      "O-1001",
      "pm-1",
      2491,
      valid_until,
    ))
    == ProviderAccepted
  let assert ProviderConflict(_) =
    port.instruct(AuthorizeInstruction(id, "O-1001", "pm-1", 2471, valid_until))
  simulator.stop(sim)
}

// --- BR-BIL-002 (4 rows) ---

pub fn br_bil_002_row_1_open_all_declined_before_cutoff_allowed_test() {
  let p0 = open_2491()
  let assert Ok(#(p1, _)) =
    payment.initiate_attempt(
      Some(p0),
      "CUST-1",
      "pm-1",
      ts("2026-03-03T19:50:00Z"),
      180,
    )
  let p2 =
    payment.settle_attempt_reply(
      p1,
      ProviderDeclined("insufficient funds"),
      ts("2026-03-03T19:51:00Z"),
      15,
    ).payment
  assert p2.stage == Open
  let assert Ok(#(p3, AuthorizeInstruction(id: "ATT-O-1001-2", ..))) =
    payment.initiate_attempt(
      Some(p2),
      "CUST-1",
      "pm-2",
      ts("2026-03-03T19:59:00Z"),
      180,
    )
  assert payment.stage_name(p3.stage) == "awaiting-reply"
}

pub fn br_bil_002_row_2_attempt_awaiting_reply_refused_test() {
  let p0 = open_2491()
  let assert Ok(#(p1, _)) =
    payment.initiate_attempt(
      Some(p0),
      "CUST-1",
      "pm-1",
      ts("2026-03-03T19:58:00Z"),
      180,
    )
  assert payment.initiate_attempt(
      Some(p1),
      "CUST-1",
      "pm-2",
      ts("2026-03-03T19:59:00Z"),
      180,
    )
    == Error(EarlierAttemptAwaitingReply)
}

pub fn br_bil_002_row_3_at_exact_cutoff_refused_test() {
  let p0 = open_2491()
  let assert Ok(#(p1, _)) =
    payment.initiate_attempt(
      Some(p0),
      "CUST-1",
      "pm-1",
      ts("2026-03-03T19:50:00Z"),
      180,
    )
  let p2 =
    payment.settle_attempt_reply(
      p1,
      ProviderDeclined("declined"),
      ts("2026-03-03T19:51:00Z"),
      15,
    ).payment
  assert payment.initiate_attempt(
      Some(p2),
      "CUST-1",
      "pm-2",
      ts("2026-03-03T20:00:00Z"),
      180,
    )
    == Error(PaymentCutOffReached(ts("2026-03-03T20:00:00Z")))
}

pub fn br_bil_002_row_4_already_authorized_refused_test() {
  let p = authorized_2491()
  assert payment.initiate_attempt(
      Some(p),
      "CUST-1",
      "pm-3",
      ts("2026-03-03T19:59:00Z"),
      180,
    )
    == Error(PaymentClosedToAttempts("authorized"))
}

// --- BR-BIL-003 (5 rows) ---

pub fn br_bil_003_row_1_open_settled_at_cutoff_lapses_test() {
  let dec = payment.lapse(open_2491(), ts("2026-03-03T20:00:00Z"))
  assert dec.payment.stage == Lapsed
  assert dec.events
    == [PaymentLapsedEvent("O-1001", ts("2026-03-03T20:00:00Z"))]
}

pub fn br_bil_003_row_2_awaiting_reply_at_cutoff_resolves_authorized_test() {
  let assert Ok(#(p1, _)) =
    payment.initiate_attempt(
      Some(open_2491()),
      "CUST-1",
      "pm-1",
      ts("2026-03-03T19:59:30Z"),
      180,
    )
  // Lapse does NOT preempt awaiting-reply
  let lapse_dec = payment.lapse(p1, ts("2026-03-03T20:00:00Z"))
  assert lapse_dec.payment.stage == p1.stage
  // Provider accepts after cut-off -> Authorized (UC-004 1a)
  let settle_dec =
    payment.settle_attempt_reply(
      p1,
      ProviderAccepted,
      ts("2026-03-03T20:00:05Z"),
      15,
    )
  assert settle_dec.payment.stage == Authorized
  assert settle_dec.events
    == [PaymentAuthorizedEvent("O-1001", 2491, ts("2026-03-03T20:00:05Z"))]
}

pub fn br_bil_003_row_3_awaiting_reply_at_cutoff_resolves_declined_then_lapsed_test() {
  let assert Ok(#(p1, _)) =
    payment.initiate_attempt(
      Some(open_2491()),
      "CUST-1",
      "pm-1",
      ts("2026-03-03T19:59:30Z"),
      180,
    )
  let settle_dec =
    payment.settle_attempt_reply(
      p1,
      ProviderDeclined("insufficient funds"),
      ts("2026-03-03T20:00:05Z"),
      15,
    )
  assert settle_dec.payment.stage == Lapsed
  assert list.length(settle_dec.events) == 2
}

pub fn br_bil_003_row_4_awaiting_reply_pending_cancellation_handled_by_bil_r002_test() {
  let assert Ok(#(p1, _)) =
    payment.initiate_attempt(
      Some(open_2491()),
      "CUST-1",
      "pm-1",
      ts("2026-03-03T19:59:30Z"),
      180,
    )
  let p_can =
    payment.handle_order_cancelled(p1, ts("2026-03-03T19:59:45Z")).payment
  assert p_can.stage
    == AwaitingReply(attempt_id: "ATT-O-1001-1", cancellation_pending: True)
  // Declined after cut-off -> closed (no lapse)
  let d_dec =
    payment.settle_attempt_reply(
      p_can,
      ProviderDeclined("card"),
      ts("2026-03-03T20:00:05Z"),
      15,
    )
  assert d_dec.payment.stage == Closed
  assert d_dec.events == []
  // Authorized after cut-off -> voiding -> voided
  let a_dec =
    payment.settle_attempt_reply(
      p_can,
      ProviderAccepted,
      ts("2026-03-03T20:00:05Z"),
      15,
    )
  assert a_dec.instructions == [VoidInstruction("VOID-O-1001", "O-1001")]
  let v_dec =
    payment.settle_void_reply(
      a_dec.payment,
      ProviderAccepted,
      ts("2026-03-03T20:00:06Z"),
    )
  assert v_dec.payment.stage == Voided(2491)
}

pub fn br_bil_003_row_5_authorized_at_cutoff_remains_authorized_test() {
  let dec = payment.lapse(authorized_2491(), ts("2026-03-03T20:00:00Z"))
  assert dec.payment.stage == Authorized
  assert dec.events == []
}

// --- BR-BIL-004 (3 rows) ---

pub fn br_bil_004_row_1_capture_2379_releases_112_test() {
  let dec1 =
    payment.start_capture(authorized_2491(), 2379, ts("2026-03-04T07:40:01Z"))
  assert dec1.instructions == [CaptureInstruction("CAP-O-1001", "O-1001", 2379)]
  let dec2 =
    payment.settle_capture_reply(
      dec1.payment,
      ProviderAccepted,
      ts("2026-03-04T07:40:02Z"),
    )
  assert dec2.payment.stage == Captured(2379, 112, [])
  assert dec2.events
    == [PaymentCapturedEvent("O-1001", 2379, 112, ts("2026-03-04T07:40:02Z"))]
}

pub fn br_bil_004_row_2_capture_exact_2491_releases_0_test() {
  let dec1 =
    payment.start_capture(authorized_2491(), 2491, ts("2026-03-04T07:40:01Z"))
  let dec2 =
    payment.settle_capture_reply(
      dec1.payment,
      ProviderAccepted,
      ts("2026-03-04T07:40:02Z"),
    )
  assert dec2.payment.stage == Captured(2491, 0, [])
  assert dec2.events
    == [PaymentCapturedEvent("O-1001", 2491, 0, ts("2026-03-04T07:40:02Z"))]
}

pub fn br_bil_004_row_3_capture_0_uses_void_and_releases_4000_test() {
  let p0 =
    payment.open_payment("O-1009", "CUST-1", 4000, ts("2026-03-03T20:00:00Z"))
  let assert Ok(#(p1, _)) =
    payment.initiate_attempt(
      Some(p0),
      "CUST-1",
      "pm-1",
      ts("2026-03-02T10:17:00Z"),
      180,
    )
  let p_auth =
    payment.settle_attempt_reply(
      p1,
      ProviderAccepted,
      ts("2026-03-02T10:17:01Z"),
      15,
    ).payment
  let dec1 = payment.start_capture(p_auth, 0, ts("2026-03-04T07:40:01Z"))
  assert dec1.instructions == [VoidInstruction("VOID-O-1009", "O-1009")]
  let dec2 =
    payment.settle_capture_reply(
      dec1.payment,
      ProviderAccepted,
      ts("2026-03-04T07:40:02Z"),
    )
  assert dec2.payment.stage == Captured(0, 4000, [])
  assert dec2.events
    == [PaymentCapturedEvent("O-1009", 0, 4000, ts("2026-03-04T07:40:02Z"))]
}

// --- BR-BIL-005 (2 rows) ---

pub fn br_bil_005_row_1_capture_equal_to_authorized_allowed_test() {
  let dec =
    payment.start_capture(authorized_2491(), 2491, ts("2026-03-04T07:40:01Z"))
  assert dec.escalations == []
  assert dec.payment.stage == Capturing(2491, "CAP-O-1001", [])
}

pub fn br_bil_005_row_2_capture_above_authorized_refused_and_escalated_test() {
  let dec =
    payment.start_capture(authorized_2491(), 2492, ts("2026-03-04T07:40:01Z"))
  assert dec.payment.stage == Authorized
  assert dec.instructions == []
  let assert [esc] = dec.escalations
  assert esc.kind == CaptureAboveAuthorization
}

// --- BR-BIL-006 (5 rows) ---

pub fn br_bil_006_row_1_open_cancelled_becomes_closed_test() {
  let dec =
    payment.handle_order_cancelled(open_2491(), ts("2026-03-03T18:00:00Z"))
  assert dec.payment.stage == Closed
  assert dec.events == []
}

pub fn br_bil_006_row_2_awaiting_reply_cancelled_then_declined_closes_silently_test() {
  let assert Ok(#(p1, _)) =
    payment.initiate_attempt(
      Some(open_2491()),
      "CUST-1",
      "pm-1",
      ts("2026-03-03T19:59:00Z"),
      180,
    )
  let p_can =
    payment.handle_order_cancelled(p1, ts("2026-03-03T19:59:10Z")).payment
  let dec =
    payment.settle_attempt_reply(
      p_can,
      ProviderDeclined("declined"),
      ts("2026-03-03T20:00:10Z"),
      15,
    )
  assert dec.payment.stage == Closed
  assert dec.events == []
  let assert [a] = dec.payment.attempts
  let assert AttemptDeclined("declined", _) = a.outcome
}

pub fn br_bil_006_row_3_awaiting_reply_cancelled_then_authorized_voids_test() {
  let assert Ok(#(p1, _)) =
    payment.initiate_attempt(
      Some(open_2491()),
      "CUST-1",
      "pm-1",
      ts("2026-03-03T19:59:00Z"),
      180,
    )
  let p_can =
    payment.handle_order_cancelled(p1, ts("2026-03-03T19:59:10Z")).payment
  let d_auth =
    payment.settle_attempt_reply(
      p_can,
      ProviderAccepted,
      ts("2026-03-03T19:59:20Z"),
      15,
    )
  assert d_auth.events
    == [PaymentAuthorizedEvent("O-1001", 2491, ts("2026-03-03T19:59:20Z"))]
  assert d_auth.instructions == [VoidInstruction("VOID-O-1001", "O-1001")]
  let d_void =
    payment.settle_void_reply(
      d_auth.payment,
      ProviderAccepted,
      ts("2026-03-03T19:59:21Z"),
    )
  assert d_void.payment.stage == Voided(2491)
  assert d_void.events
    == [PaymentVoidedEvent("O-1001", 2491, ts("2026-03-03T19:59:21Z"))]
}

pub fn br_bil_006_row_4_authorized_cancelled_voids_test() {
  let d1 =
    payment.handle_order_cancelled(
      authorized_2491(),
      ts("2026-03-03T19:00:00Z"),
    )
  assert d1.instructions == [VoidInstruction("VOID-O-1001", "O-1001")]
  let d2 =
    payment.settle_void_reply(
      d1.payment,
      ProviderAccepted,
      ts("2026-03-03T19:00:01Z"),
    )
  assert d2.payment.stage == Voided(2491)
  assert d2.events
    == [PaymentVoidedEvent("O-1001", 2491, ts("2026-03-03T19:00:01Z"))]
}

pub fn br_bil_006_row_5_terminal_stages_preserved_on_cancel_test() {
  let lapsed = payment.lapse(open_2491(), ts("2026-03-03T20:00:00Z")).payment
  let closed =
    payment.handle_order_cancelled(open_2491(), ts("2026-03-03T18:00:00Z")).payment
  let voided =
    payment.handle_order_cancelled(
      authorized_2491(),
      ts("2026-03-03T19:00:00Z"),
    ).payment
    |> payment.settle_void_reply(ProviderAccepted, ts("2026-03-03T19:00:01Z"))
  list.each([lapsed, closed, voided.payment], fn(p) {
    let dec = payment.handle_order_cancelled(p, ts("2026-03-03T19:30:00Z"))
    assert dec.payment.stage == p.stage
    assert dec.events == []
    assert dec.instructions == []
  })
}

// --- BR-BIL-007 (4 rows) ---

pub fn br_bil_007_row_1_first_line_refund_109_allowed_test() {
  let d1 =
    payment.handle_refund_granted(
      captured_2379(),
      "REF-1",
      109,
      ts("2026-03-05T09:00:00Z"),
    )
  assert d1.instructions == [PayOutInstruction("REF-1", "O-1001", "REF-1", 109)]
  let d2 =
    payment.settle_refund_reply(
      d1.payment,
      "REF-1",
      ProviderAccepted,
      ts("2026-03-05T09:00:01Z"),
    )
  assert d2.events
    == [
      PaymentRefundedEvent(
        "O-1001",
        "REF-1",
        109,
        109,
        ts("2026-03-05T09:00:01Z"),
      ),
    ]
}

pub fn br_bil_007_row_2_second_line_refund_1780_cumulative_1889_allowed_test() {
  let p1 =
    payment.handle_refund_granted(
      captured_2379(),
      "REF-1",
      109,
      ts("2026-03-05T09:00:00Z"),
    ).payment
    |> payment.settle_refund_reply(
      "REF-1",
      ProviderAccepted,
      ts("2026-03-05T09:00:01Z"),
    )
  let d2 =
    payment.handle_refund_granted(
      p1.payment,
      "REF-2",
      1780,
      ts("2026-03-05T09:05:00Z"),
    )
  let d3 =
    payment.settle_refund_reply(
      d2.payment,
      "REF-2",
      ProviderAccepted,
      ts("2026-03-05T09:05:01Z"),
    )
  assert d3.events
    == [
      PaymentRefundedEvent(
        "O-1001",
        "REF-2",
        1780,
        1889,
        ts("2026-03-05T09:05:01Z"),
      ),
    ]
}

pub fn br_bil_007_row_3_full_delivery_refund_2379_exact_ceiling_allowed_test() {
  let d1 =
    payment.handle_refund_granted(
      captured_2379(),
      "REF-DEL",
      2379,
      ts("2026-03-04T11:20:01Z"),
    )
  assert d1.escalations == []
  let d2 =
    payment.settle_refund_reply(
      d1.payment,
      "REF-DEL",
      ProviderAccepted,
      ts("2026-03-04T11:20:02Z"),
    )
  assert d2.events
    == [
      PaymentRefundedEvent(
        "O-1001",
        "REF-DEL",
        2379,
        2379,
        ts("2026-03-04T11:20:02Z"),
      ),
    ]
}

pub fn br_bil_007_row_4_refund_exceeding_captured_ceiling_refused_test() {
  let p1 =
    payment.handle_refund_granted(
      captured_2379(),
      "REF-1",
      109,
      ts("2026-03-05T09:00:00Z"),
    ).payment
    |> payment.settle_refund_reply(
      "REF-1",
      ProviderAccepted,
      ts("2026-03-05T09:00:01Z"),
    )
  let p2 =
    payment.handle_refund_granted(
      p1.payment,
      "REF-2",
      1780,
      ts("2026-03-05T09:05:00Z"),
    ).payment
    |> payment.settle_refund_reply(
      "REF-2",
      ProviderAccepted,
      ts("2026-03-05T09:05:01Z"),
    )
  let excess =
    payment.handle_refund_granted(
      p2.payment,
      "REF-3",
      1780,
      ts("2026-03-05T09:06:00Z"),
    )
  assert excess.instructions == []
  let assert [esc] = excess.escalations
  assert esc.kind == RefundAboveCapture
}

// --- BR-BIL-008 (4 rows) ---

fn make_billing_deps(now: timestamp.Timestamp) {
  let clk = clock.fixed(now)
  let store = bil_store.new()
  let sim = simulator.new(clk)
  let deps =
    bil_ports.BillingDeps(
      store: bil_store.as_port(store),
      provider: simulator.as_port(sim),
      clock: clk,
      provider_request_ttl_seconds: 180,
      clock_skew_margin_seconds: 15,
    )
  #(deps, store, sim)
}

pub fn br_bil_008_row_1_authorize_timeout_blocks_second_attempt_until_settled_declined_test() {
  let #(deps, store, sim) = make_billing_deps(ts("2026-03-02T10:15:00Z"))
  let assert Ok(Nil) =
    bil_uc.handle_event(
      deps,
      bil_ports.OrderPlacedIn(
        "e-1",
        "O-1001",
        "CUST-1",
        2491,
        ts("2026-03-03T20:00:00Z"),
      ),
    )
  simulator.script_instruction(sim, "ATT-O-1001-1", [
    ProviderUnavailable("timeout"),
    ProviderDeclined("declined"),
  ])
  let assert Ok(#(202, _)) =
    bil_uc.pay_for_order(deps, "CUST-1", "PAY-1", "O-1001", "pm-1")
  // While ATT-1 is awaiting reply, second attempt is refused
  let assert Error(_) =
    bil_uc.pay_for_order(deps, "CUST-1", "PAY-2", "O-1001", "pm-2")
  // Reconcile GET settles ATT-1 as declined -> second attempt now succeeds
  let assert Ok(Nil) = bil_uc.run_scheduled_tasks(deps)
  let assert Ok(#(201, s2)) =
    bil_uc.pay_for_order(deps, "CUST-1", "PAY-2", "O-1001", "pm-2")
  assert s2.attempt_status == "authorized"
  bil_store.stop(store)
  simulator.stop(sim)
}

pub fn br_bil_008_row_2_capture_timeout_reconciled_to_single_capture_test() {
  let #(deps, store, sim) = make_billing_deps(ts("2026-03-02T10:15:00Z"))
  let assert Ok(Nil) =
    bil_uc.handle_event(
      deps,
      bil_ports.OrderPlacedIn(
        "e-1",
        "O-1001",
        "CUST-1",
        2491,
        ts("2026-03-03T20:00:00Z"),
      ),
    )
  let assert Ok(#(201, _)) =
    bil_uc.pay_for_order(deps, "CUST-1", "PAY-1", "O-1001", "pm-1")
  simulator.script_instruction(sim, "CAP-O-1001", [
    ProviderUnavailable("timeout"),
    ProviderAccepted,
  ])
  let assert Ok(Nil) =
    bil_uc.handle_event(
      deps,
      bil_ports.OrderTotalFinalizedIn("e-2", "O-1001", 2379),
    )
  let assert Ok(Nil) = bil_uc.run_scheduled_tasks(deps)
  let assert Ok(p) = dict.get(bil_store.snapshot(store).payments, "O-1001")
  assert p.stage == Captured(2379, 112, [])
  bil_store.stop(store)
  simulator.stop(sim)
}

pub fn br_bil_008_row_3_void_timeout_reconciled_to_single_void_test() {
  let #(deps, store, sim) = make_billing_deps(ts("2026-03-02T10:15:00Z"))
  let assert Ok(Nil) =
    bil_uc.handle_event(
      deps,
      bil_ports.OrderPlacedIn(
        "e-1",
        "O-1001",
        "CUST-1",
        2491,
        ts("2026-03-03T20:00:00Z"),
      ),
    )
  let assert Ok(#(201, _)) =
    bil_uc.pay_for_order(deps, "CUST-1", "PAY-1", "O-1001", "pm-1")
  simulator.script_instruction(sim, "VOID-O-1001", [
    ProviderUnavailable("timeout"),
    ProviderAccepted,
  ])
  let assert Ok(Nil) =
    bil_uc.handle_event(deps, bil_ports.OrderCancelledIn("e-2", "O-1001"))
  let assert Ok(Nil) = bil_uc.run_scheduled_tasks(deps)
  let assert Ok(p) = dict.get(bil_store.snapshot(store).payments, "O-1001")
  assert p.stage == Voided(2491)
  bil_store.stop(store)
  simulator.stop(sim)
}

pub fn br_bil_008_row_4_duplicate_refund_granted_or_timeout_single_payout_test() {
  let #(deps, store, sim) = make_billing_deps(ts("2026-03-02T10:15:00Z"))
  let assert Ok(Nil) =
    bil_uc.handle_event(
      deps,
      bil_ports.OrderPlacedIn(
        "e-1",
        "O-1001",
        "CUST-1",
        2491,
        ts("2026-03-03T20:00:00Z"),
      ),
    )
  let assert Ok(#(201, _)) =
    bil_uc.pay_for_order(deps, "CUST-1", "PAY-1", "O-1001", "pm-1")
  let assert Ok(Nil) =
    bil_uc.handle_event(
      deps,
      bil_ports.OrderTotalFinalizedIn("e-2", "O-1001", 2379),
    )
  simulator.script_instruction(sim, "REF-1", [
    ProviderUnavailable("timeout"),
    ProviderAccepted,
  ])
  let assert Ok(Nil) =
    bil_uc.handle_event(
      deps,
      bil_ports.RefundGrantedIn("e-3", "O-1001", "REF-1", 109),
    )
  // Duplicate event with distinct event_id for same REF-1 must not issue duplicate payout
  let assert Ok(Nil) =
    bil_uc.handle_event(
      deps,
      bil_ports.RefundGrantedIn("e-3-dup", "O-1001", "REF-1", 109),
    )
  let assert Ok(Nil) = bil_uc.run_scheduled_tasks(deps)
  let assert Ok(p) = dict.get(bil_store.snapshot(store).payments, "O-1001")
  assert p.stage
    == Captured(2379, 112, [BillingRefund("REF-1", 109, RefundPaid)])
  bil_store.stop(store)
  simulator.stop(sim)
}
