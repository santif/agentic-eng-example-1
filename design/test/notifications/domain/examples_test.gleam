//// One domain test per `# Examples` row across BR-NTF-001 through BR-NTF-003 (14 rows).

import gleam/option.{None, Some}
import notifications/domain/recipient.{
  Active, AttemptDeclinedLetter, AwaitingPaymentLetter, CancelledLetter,
  DispatchedLetter, OfCancelledOrder, RefundedLetter, Unknown, WindowClosed,
  WindowOpenUntil,
}
import timekit/timestamp

fn ts(s: String) -> timestamp.Timestamp {
  let assert Ok(t) = timestamp.parse(s)
  t
}

fn active_recipient() -> recipient.Recipient {
  let #(r, _) =
    recipient.on_order_placed(
      None,
      "O-1001",
      "e-0",
      "ada@example.com",
      2471,
      2491,
      ts("2026-03-03T20:00:00Z"),
      ts("2026-03-02T10:15:00Z"),
    )
  r
}

fn cancelled_recipient() -> recipient.Recipient {
  let assert #(Some(r), _) =
    recipient.on_order_cancelled(
      Some(active_recipient()),
      "O-1001",
      "e-can",
      "customer-request",
      ts("2026-03-03T18:00:00Z"),
    )
  r
}

// --- BR-NTF-001 (3 rows) ---

pub fn br_ntf_001_row_1_absent_payment_declined_held_in_unknown_test() {
  let #(r, letters) =
    recipient.on_payment_declined(
      None,
      "O-1001",
      "e-decl",
      "insufficient funds",
      ts("2026-03-02T10:17:00Z"),
    )
  assert letters == []
  let assert Unknown([_]) = r.standing
}

pub fn br_ntf_001_row_2_unknown_flushes_on_order_placed_in_order_test() {
  let #(u, _) =
    recipient.on_payment_declined(
      None,
      "O-1001",
      "e-decl",
      "insufficient funds",
      ts("2026-03-02T10:17:00Z"),
    )
  let #(r, letters) =
    recipient.on_order_placed(
      Some(u),
      "O-1001",
      "e-placed",
      "ada@example.com",
      2471,
      2491,
      ts("2026-03-03T20:00:00Z"),
      ts("2026-03-02T10:15:00Z"),
    )
  let assert Active("ada@example.com", _) = r.standing
  let assert [l1, l2] = letters
  assert l1.kind == AwaitingPaymentLetter
  assert l2.kind == AttemptDeclinedLetter
}

pub fn br_ntf_001_row_3_absent_order_placed_becomes_active_and_composes_awaiting_test() {
  let #(r, letters) =
    recipient.on_order_placed(
      None,
      "O-1001",
      "e-placed",
      "ada@example.com",
      2471,
      2491,
      ts("2026-03-03T20:00:00Z"),
      ts("2026-03-02T10:15:00Z"),
    )
  let assert Active("ada@example.com", _) = r.standing
  let assert [l1] = letters
  assert l1.kind == AwaitingPaymentLetter
}

// --- BR-NTF-002 (6 rows) ---

pub fn br_ntf_002_row_1_active_order_cancelled_transitions_and_composes_cancelled_test() {
  let assert #(Some(r), [l]) =
    recipient.on_order_cancelled(
      Some(active_recipient()),
      "O-1001",
      "e-can",
      "customer-request",
      ts("2026-03-03T18:00:00Z"),
    )
  let assert OfCancelledOrder(..) = r.standing
  assert l.kind == CancelledLetter
}

pub fn br_ntf_002_row_2_cancelled_suppresses_shipment_dispatched_test() {
  let #(r, letters) =
    recipient.on_shipment_dispatched(
      Some(cancelled_recipient()),
      "O-1001",
      "e-disp",
      "C-1",
      "TRACK-22",
      ts("2026-03-04T08:30:00Z"),
    )
  let assert OfCancelledOrder(..) = r.standing
  assert letters == []
}

pub fn br_ntf_002_row_3_cancelled_suppresses_shipment_delivered_test() {
  let #(r, letters) =
    recipient.on_shipment_delivered(
      Some(cancelled_recipient()),
      "O-1001",
      "e-del",
      ts("2026-03-04T11:20:00Z"),
      ts("2026-03-04T11:20:00Z"),
    )
  let assert OfCancelledOrder(..) = r.standing
  assert letters == []
}

pub fn br_ntf_002_row_4_cancelled_suppresses_payment_declined_test() {
  let #(r, letters) =
    recipient.on_payment_declined(
      Some(cancelled_recipient()),
      "O-1001",
      "e-decl",
      "card",
      ts("2026-03-03T19:00:00Z"),
    )
  let assert OfCancelledOrder(..) = r.standing
  assert letters == []
}

pub fn br_ntf_002_row_5_cancelled_never_suppresses_payment_refunded_test() {
  let #(r, letters) =
    recipient.on_payment_refunded(
      Some(cancelled_recipient()),
      "O-1001",
      "e-ref",
      109,
      ts("2026-03-05T09:00:01Z"),
    )
  let assert OfCancelledOrder(..) = r.standing
  let assert [l] = letters
  assert l.kind == RefundedLetter
}

pub fn br_ntf_002_row_6_active_dispatched_then_cancelled_composes_both_in_order_test() {
  let #(r1, ls1) =
    recipient.on_shipment_dispatched(
      Some(active_recipient()),
      "O-1001",
      "e-disp",
      "C-1",
      "TRACK-22",
      ts("2026-03-04T08:30:00Z"),
    )
  let assert [ld] = ls1
  assert ld.kind == DispatchedLetter
  let assert #(Some(r2), [lc]) =
    recipient.on_order_cancelled(
      Some(r1),
      "O-1001",
      "e-can",
      "customer-request",
      ts("2026-03-04T08:31:00Z"),
    )
  let assert OfCancelledOrder(..) = r2.standing
  assert lc.kind == CancelledLetter
}

// --- BR-NTF-003 (5 rows: GMT winter & BST summer exact boundaries) ---

pub fn br_ntf_003_row_1_winter_1s_before_cutoff_open_test() {
  let co = ts("2026-03-03T20:00:00Z")
  let w = recipient.classify_window(co, ts("2026-03-03T19:59:59Z"))
  assert w == WindowOpenUntil(co)
  assert recipient.window_phrase(w) == "open until 2026-03-03 20:00:00 GMT"
}

pub fn br_ntf_003_row_2_winter_at_exact_cutoff_closed_test() {
  let co = ts("2026-03-03T20:00:00Z")
  assert recipient.classify_window(co, ts("2026-03-03T20:00:00Z"))
    == WindowClosed
}

pub fn br_ntf_003_row_3_winter_after_cutoff_closed_test() {
  let co = ts("2026-03-03T20:00:00Z")
  assert recipient.classify_window(co, ts("2026-03-03T20:01:00Z"))
    == WindowClosed
}

pub fn br_ntf_003_row_4_summer_bst_1s_before_cutoff_open_test() {
  let co = ts("2026-07-03T19:00:00Z")
  let w = recipient.classify_window(co, ts("2026-07-03T18:59:59Z"))
  assert w == WindowOpenUntil(co)
  assert recipient.window_phrase(w) == "open until 2026-07-03 20:00:00 BST"
}

pub fn br_ntf_003_row_5_summer_bst_at_exact_cutoff_closed_test() {
  let co = ts("2026-07-03T19:00:00Z")
  assert recipient.classify_window(co, ts("2026-07-03T19:00:00Z"))
    == WindowClosed
}
