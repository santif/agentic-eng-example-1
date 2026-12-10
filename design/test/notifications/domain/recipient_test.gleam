import gleam/option.{None, Some}
import gleam/string
import notifications/domain/recipient.{
  AttemptDeclinedLetter, AwaitingPaymentLetter, CancelledLetter, ConfirmedLetter,
  RefundedLetter, WindowClosed, WindowOpenUntil,
}
import timekit/timestamp

pub fn waiting_news_cancellation_suppression_and_window_wording_test() {
  let assert Ok(cut_off) = timestamp.parse("2026-03-03T20:00:00Z")
  let assert Ok(t_before) = timestamp.parse("2026-03-03T19:59:59Z")
  let assert Ok(t_at_co) = timestamp.parse("2026-03-03T20:00:00Z")

  // BR-NTF-003 window classification
  assert recipient.classify_window(cut_off, t_before)
    == WindowOpenUntil(cut_off)
  assert recipient.classify_window(cut_off, t_at_co) == WindowClosed

  // BR-NTF-001: Payment Declined arriving before Order Placed is held and flushed with BR-NTF-003 wording!
  let #(unknown_r, early_letters) =
    recipient.on_payment_declined(
      None,
      "O-1001",
      "e-decl-1",
      "insufficient funds",
      t_at_co,
    )
  assert early_letters == []

  let #(active_r, flushed_letters) =
    recipient.on_order_placed(
      Some(unknown_r),
      "O-1001",
      "e-placed",
      "ada@example.com",
      2471,
      2491,
      cut_off,
      t_before,
    )
  let assert [l1, l2] = flushed_letters
  assert l1.kind == AwaitingPaymentLetter
  assert l2.kind == AttemptDeclinedLetter
  // Waiting declined occurred at cut-off -> window must be classified as "closed"!
  assert string.contains(l2.body, "closed")

  // Order confirmed before cut-off -> open until cut-off in Shop time (GMT in March)
  let #(_, conf_letters) =
    recipient.on_order_confirmed(Some(active_r), "O-1001", "e-conf", t_before)
  let assert [cl] = conf_letters
  assert cl.kind == ConfirmedLetter
  assert string.contains(cl.body, "open until 2026-03-03 20:00:00 GMT")

  // BR-NTF-002: After Order Cancelled, suppress Declined/Dispatched/Delivered, keep Refunded!
  let assert #(Some(cancelled_r), cancel_letters) =
    recipient.on_order_cancelled(
      Some(active_r),
      "O-1001",
      "e-cancel",
      "customer-request",
      t_before,
    )
  let assert [can_l] = cancel_letters
  assert can_l.kind == CancelledLetter

  let #(_, sup_decl) =
    recipient.on_payment_declined(
      Some(cancelled_r),
      "O-1001",
      "e-decl-2",
      "card",
      t_before,
    )
  assert sup_decl == []
  let #(_, sup_disp) =
    recipient.on_shipment_dispatched(
      Some(cancelled_r),
      "O-1001",
      "e-disp",
      "C-1",
      "TRACK-1",
      t_before,
    )
  assert sup_disp == []
  let #(_, sup_del) =
    recipient.on_shipment_delivered(
      Some(cancelled_r),
      "O-1001",
      "e-del",
      t_before,
      t_before,
    )
  assert sup_del == []
  let #(_, ref_letters) =
    recipient.on_payment_refunded(
      Some(cancelled_r),
      "O-1001",
      "e-ref",
      109,
      t_before,
    )
  let assert [rl] = ref_letters
  assert rl.kind == RefundedLetter
}

pub fn multiple_waiting_news_flushed_in_arrival_order_test() {
  let assert Ok(cut_off) = timestamp.parse("2026-03-03T20:00:00Z")
  let assert Ok(t1) = timestamp.parse("2026-03-02T10:16:00Z")
  let assert Ok(t2) = timestamp.parse("2026-03-02T10:17:00Z")
  let assert Ok(t3) = timestamp.parse("2026-03-02T10:18:00Z")
  let assert Ok(t_placed) = timestamp.parse("2026-03-02T10:15:00Z")

  let #(u1, l1) =
    recipient.on_payment_declined(None, "O-WAIT", "e-d1", "card expired", t1)
  assert l1 == []
  let #(u2, l2) =
    recipient.on_payment_declined(
      Some(u1),
      "O-WAIT",
      "e-d2",
      "insufficient funds",
      t2,
    )
  assert l2 == []
  let #(u3, l3) =
    recipient.on_payment_refunded(Some(u2), "O-WAIT", "e-r1", 109, t3)
  assert l3 == []

  let #(_, flushed) =
    recipient.on_order_placed(
      Some(u3),
      "O-WAIT",
      "e-p",
      "ada@example.com",
      2471,
      2491,
      cut_off,
      t_placed,
    )
  let assert [a, b, c, d] = flushed
  assert a.kind == AwaitingPaymentLetter
  assert b.kind == AttemptDeclinedLetter
  assert string.contains(b.body, "card expired")
  assert c.kind == AttemptDeclinedLetter
  assert string.contains(c.body, "insufficient funds")
  assert d.kind == RefundedLetter
  assert string.contains(d.body, "1.09")
}
