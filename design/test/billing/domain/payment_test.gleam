import billing/domain/payment.{
  AuthorizeInstruction, Authorized, AwaitingReply, BillingRefund,
  CaptureAboveAuthorization, CaptureFailed, CaptureInstruction, Captured,
  Capturing, Closed, EarlierAttemptAwaitingReply, Lapsed, Open,
  PayOutInstruction, PaymentAuthorizedEvent, PaymentCapturedEvent,
  PaymentClosedToAttempts, PaymentCutOffReached, PaymentDeclinedEvent,
  PaymentLapsedEvent, PaymentMethodBlank, PaymentPending, PaymentRefundedEvent,
  PaymentVoidedEvent, ProviderAccepted, ProviderDeclined,
  ProviderInstructionFailed, ProviderNotFound, ProviderPermanentError,
  RefundAboveCapture, RefundFailed, RefundOnUncapturedPayment, RefundPaid,
  VoidFailed, VoidInstruction, Voided, Voiding,
}
import gleam/list
import gleam/option.{None, Some}
import timekit/timestamp

pub fn attempt_window_valid_until_and_404_expiry_test() {
  let assert Ok(t0) = timestamp.parse("2026-03-02T10:15:00Z")
  let assert Ok(cut_off) = timestamp.parse("2026-03-03T20:00:00Z")
  let p = payment.open_payment("O-1001", "CUST-1", 2491, cut_off)

  assert payment.initiate_attempt(None, "CUST-1", "pm-1", t0, 60)
    == Error(PaymentPending)
  assert payment.initiate_attempt(Some(p), "OTHER", "pm-1", t0, 60)
    == Error(PaymentPending)
  assert payment.initiate_attempt(Some(p), "CUST-1", "   ", t0, 60)
    == Error(PaymentMethodBlank)
  assert payment.initiate_attempt(Some(p), "CUST-1", "\u{00A0}", t0, 60)
    == Error(PaymentMethodBlank)
  assert payment.initiate_attempt(Some(p), "CUST-1", "pm-1", cut_off, 60)
    == Error(PaymentCutOffReached(cut_off))

  let assert Ok(#(awaiting, instr)) =
    payment.initiate_attempt(Some(p), "CUST-1", "pm-1", t0, 60)
  let assert Ok(expected_valid_until) = timestamp.parse("2026-03-02T10:16:00Z")
  assert instr
    == AuthorizeInstruction(
      "ATT-O-1001-1",
      "O-1001",
      "pm-1",
      2491,
      expected_valid_until,
    )
  assert payment.is_unsettled(awaiting)
  assert payment.initiate_attempt(Some(awaiting), "CUST-1", "pm-2", t0, 60)
    == Error(EarlierAttemptAwaitingReply)

  // Before valid_until + clock_skew_margin (10s), 404 keeps attempt awaiting reply (and re-issues before valid_until)
  let assert Ok(t_mid) = timestamp.parse("2026-03-02T10:16:05Z")
  let dec_mid =
    payment.settle_attempt_reply(awaiting, ProviderNotFound, t_mid, 10)
  assert dec_mid.payment.stage == AwaitingReply("ATT-O-1001-1", False)
  assert dec_mid.events == []

  // At valid_until + clock_skew_margin (10:16:10Z), 404 closes immediately as declined without waiting for cut-off!
  let assert Ok(t_expired) = timestamp.parse("2026-03-02T10:16:10Z")
  let dec_exp =
    payment.settle_attempt_reply(awaiting, ProviderNotFound, t_expired, 10)
  assert dec_exp.payment.stage == Open
  assert dec_exp.events
    == [PaymentDeclinedEvent("O-1001", "provider unavailable", t_expired)]

  // valid_until is capped by order_cut_off when now + ttl exceeds cut-off (ADR-0007)
  let assert Ok(t_near_cutoff) = timestamp.parse("2026-03-03T19:59:30Z")
  let assert Ok(#(near_awaiting, near_instr)) =
    payment.initiate_attempt(Some(p), "CUST-1", "pm-1", t_near_cutoff, 180)
  assert near_instr
    == AuthorizeInstruction("ATT-O-1001-1", "O-1001", "pm-1", 2491, cut_off)
  let assert [near_attempt] = near_awaiting.attempts
  assert near_attempt.valid_until == cut_off
}

pub fn post_cutoff_authorized_counts_unless_cancellation_pending_test() {
  let assert Ok(t_before) = timestamp.parse("2026-03-03T19:59:30Z")
  let assert Ok(cut_off) = timestamp.parse("2026-03-03T20:00:00Z")
  let assert Ok(t_after) = timestamp.parse("2026-03-03T20:00:05Z")
  let p = payment.open_payment("O-1001", "CUST-1", 2491, cut_off)
  let assert Ok(#(awaiting, _)) =
    payment.initiate_attempt(Some(p), "CUST-1", "pm-1", t_before, 60)

  // No cancellation pending -> post-cut-off authorization counts (UC-004 1a)
  let dec_auth =
    payment.settle_attempt_reply(awaiting, ProviderAccepted, t_after, 10)
  assert dec_auth.payment.stage == Authorized
  assert dec_auth.events == [PaymentAuthorizedEvent("O-1001", 2491, t_after)]
  assert dec_auth.instructions == []

  // With cancellation pending -> authorizes and immediately voids (BIL-R002)
  let pending_cancel = payment.handle_order_cancelled(awaiting, t_after).payment
  let dec_void =
    payment.settle_attempt_reply(pending_cancel, ProviderAccepted, t_after, 10)
  assert dec_void.payment.stage == Voiding("VOID-O-1001")
  assert dec_void.events == [PaymentAuthorizedEvent("O-1001", 2491, t_after)]
  assert dec_void.instructions == [VoidInstruction("VOID-O-1001", "O-1001")]

  // Permanent 422 on authorize closes attempt as declined and records escalation
  let dec_422 =
    payment.settle_attempt_reply(
      awaiting,
      ProviderPermanentError(422, "bad payload"),
      t_before,
      10,
    )
  assert dec_422.payment.stage == Open
  assert list.length(dec_422.escalations) == 1
  let assert [esc] = dec_422.escalations
  assert esc.kind == ProviderInstructionFailed
}

pub fn capture_zero_void_failed_stages_and_refund_rules_test() {
  let assert Ok(t0) = timestamp.parse("2026-03-02T10:15:00Z")
  let assert Ok(cut_off) = timestamp.parse("2026-03-03T20:00:00Z")
  let p = payment.open_payment("O-1001", "CUST-1", 2491, cut_off)
  let assert Ok(#(awaiting, _)) =
    payment.initiate_attempt(Some(p), "CUST-1", "pm-1", t0, 60)
  let authorized =
    payment.settle_attempt_reply(awaiting, ProviderAccepted, t0, 10).payment

  // Closed to new attempts once authorized
  assert payment.initiate_attempt(Some(authorized), "CUST-1", "pm-2", t0, 60)
    == Error(PaymentClosedToAttempts("authorized"))

  // Capture above authorization -> escalated, stage preserved
  let over = payment.start_capture(authorized, 2492, t0)
  assert over.payment.stage == Authorized
  let assert [over_esc] = over.escalations
  assert over_esc.kind == CaptureAboveAuthorization

  // Refund on uncaptured authorized payment -> escalated (BIL-R004 priority 6)
  let uncap_ref = payment.handle_refund_granted(authorized, "REF-1", 100, t0)
  let assert [uncap_esc] = uncap_ref.escalations
  assert uncap_esc.kind == RefundOnUncapturedPayment

  // Zero-total capture uses VOID-<order>
  let zero_cap = payment.start_capture(authorized, 0, t0)
  assert zero_cap.instructions == [VoidInstruction("VOID-O-1001", "O-1001")]
  let zero_settled =
    payment.settle_capture_reply(zero_cap.payment, ProviderAccepted, t0)
  assert zero_settled.events == [PaymentCapturedEvent("O-1001", 0, 2491, t0)]

  // Capture failure -> CaptureFailed with unsettled = false, Refund Granted escalates
  let cap_started = payment.start_capture(authorized, 2379, t0)
  assert cap_started.instructions
    == [CaptureInstruction("CAP-O-1001", "O-1001", 2379)]
  let cap_failed =
    payment.settle_capture_reply(
      cap_started.payment,
      ProviderDeclined("card expired"),
      t0,
    )
  assert cap_failed.payment.stage == CaptureFailed(2379, "CAP-O-1001", [])
  assert !payment.is_unsettled(cap_failed.payment)
  let ref_on_failed =
    payment.handle_refund_granted(cap_failed.payment, "REF-1", 109, t0)
  let assert [ref_failed_esc] = ref_on_failed.escalations
  assert ref_failed_esc.kind == RefundOnUncapturedPayment

  // Void failure -> VoidFailed with unsettled = false
  let void_started = payment.handle_order_cancelled(authorized, t0)
  let void_failed =
    payment.settle_void_reply(
      void_started.payment,
      ProviderPermanentError(422, "cannot void"),
      t0,
    )
  assert void_failed.payment.stage == VoidFailed("VOID-O-1001")
  assert !payment.is_unsettled(void_failed.payment)

  // Held refund during Capturing settles after capture + refund limit + failed refund
  let held =
    payment.handle_refund_granted(cap_started.payment, "REF-1", 109, t0).payment
  assert held.stage
    == Capturing(2379, "CAP-O-1001", [payment.HeldRefund("REF-1", 109)])
  let cap_done = payment.settle_capture_reply(held, ProviderAccepted, t0)
  assert cap_done.events == [PaymentCapturedEvent("O-1001", 2379, 112, t0)]
  assert cap_done.instructions
    == [PayOutInstruction("REF-1", "O-1001", "REF-1", 109)]

  let ref_paid =
    payment.settle_refund_reply(cap_done.payment, "REF-1", ProviderAccepted, t0)
  assert ref_paid.events
    == [PaymentRefundedEvent("O-1001", "REF-1", 109, 109, t0)]
  assert !payment.is_unsettled(ref_paid.payment)

  // Over-limit second refund -> RefundAboveCapture escalation
  let ref_over =
    payment.handle_refund_granted(ref_paid.payment, "REF-2", 2271, t0)
  let assert [ref_over_esc] = ref_over.escalations
  assert ref_over_esc.kind == RefundAboveCapture

  // Permanent failure on valid second refund -> RefundFailed, unsettled = false
  let ref2_started =
    payment.handle_refund_granted(ref_paid.payment, "REF-2", 100, t0)
  let ref2_failed =
    payment.settle_refund_reply(
      ref2_started.payment,
      "REF-2",
      ProviderDeclined("closed account"),
      t0,
    )
  assert ref2_failed.payment.stage
    == Captured(2379, 112, [
      BillingRefund("REF-1", 109, RefundPaid),
      BillingRefund("REF-2", 100, RefundFailed),
    ])
  assert !payment.is_unsettled(ref2_failed.payment)

  // Pending refunds count toward the BR-BIL-007 captured ceiling BEFORE settlement!
  let cap_clean =
    payment.settle_capture_reply(cap_started.payment, ProviderAccepted, t0).payment
  let pend1 = payment.handle_refund_granted(cap_clean, "REF-P1", 1500, t0)
  assert pend1.escalations == []
  assert pend1.instructions
    == [PayOutInstruction("REF-P1", "O-1001", "REF-P1", 1500)]
  // 1500 (pending) + 879 = 2379 exact ceiling -> allowed
  let pend2 = payment.handle_refund_granted(pend1.payment, "REF-P2", 879, t0)
  assert pend2.escalations == []
  assert pend2.instructions
    == [PayOutInstruction("REF-P2", "O-1001", "REF-P2", 879)]
  // 1500 (pending) + 879 (pending) + 1 = 2380 > 2379 -> refused & escalated!
  let pend_over = payment.handle_refund_granted(pend2.payment, "REF-P3", 1, t0)
  assert pend_over.instructions == []
  let assert [pend_esc] = pend_over.escalations
  assert pend_esc.kind == RefundAboveCapture

  // Open payment lapses at cut-off; cancelled open payment closes without events
  let lapsed = payment.lapse(p, cut_off)
  assert lapsed.payment.stage == Lapsed
  assert lapsed.events == [PaymentLapsedEvent("O-1001", cut_off)]
  assert payment.handle_order_cancelled(p, t0).payment.stage == Closed
  let void_ok =
    payment.settle_void_reply(void_started.payment, ProviderAccepted, t0)
  assert void_ok.payment.stage == Voided(2491)
  assert void_ok.events == [PaymentVoidedEvent("O-1001", 2491, t0)]
}
