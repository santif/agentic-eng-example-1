//// Billing payment aggregate, stage-typed state machine, and pure decision functions.
//// @implements BR-BIL-001, BR-BIL-002, BR-BIL-003, BR-BIL-004, BR-BIL-005, BR-BIL-006, BR-BIL-007, BR-BIL-008, BR-GEN-002, UC-002, UC-004, BIL-R001, BIL-R002, BIL-R003, BIL-R004, ADR-0007

import gleam/int
import gleam/list
import gleam/option.{type Option, None, Some}
import gleam/string
import timekit/timestamp.{type Timestamp}

pub const default_provider_request_ttl_seconds = 60

pub const default_clock_skew_margin_seconds = 10

pub type AttemptOutcome {
  AttemptAwaitingReply
  AttemptAuthorized(authorized_at: Timestamp)
  AttemptDeclined(reason: String, declined_at: Timestamp)
}

pub type PaymentAttempt {
  PaymentAttempt(
    position: Int,
    identifier: String,
    payment_method: String,
    amount_cents: Int,
    initiated_at: Timestamp,
    valid_until: Timestamp,
    outcome: AttemptOutcome,
  )
}

pub type HeldRefund {
  HeldRefund(reference: String, amount_cents: Int)
}

pub type RefundState {
  RefundPending
  RefundPaid
  RefundFailed
}

pub type BillingRefund {
  BillingRefund(reference: String, amount_cents: Int, state: RefundState)
}

pub type PaymentStage {
  Open
  AwaitingReply(attempt_id: String, cancellation_pending: Bool)
  Authorized
  Capturing(
    final_total_cents: Int,
    instruction_id: String,
    held_refunds: List(HeldRefund),
  )
  CaptureFailed(
    final_total_cents: Int,
    instruction_id: String,
    held_refunds: List(HeldRefund),
  )
  Voiding(instruction_id: String)
  VoidFailed(instruction_id: String)
  Captured(
    captured_cents: Int,
    released_cents: Int,
    refunds: List(BillingRefund),
  )
  Lapsed
  Closed
  Voided(released_cents: Int)
}

pub type Payment {
  Payment(
    order_number: String,
    customer_id: String,
    maximum_total_cents: Int,
    order_cut_off: Timestamp,
    stage: PaymentStage,
    attempts: List(PaymentAttempt),
  )
}

pub type EscalationKind {
  CancelledAfterCapture
  CaptureAboveAuthorization
  RefundAboveCapture
  RefundOnUncapturedPayment
  ProviderInstructionFailed
  ProviderInstructionConflict
}

pub type Escalation {
  Escalation(
    kind: EscalationKind,
    order_number: String,
    instruction_id: Option(String),
    refund_reference: Option(String),
    detail: String,
    recorded_at: Timestamp,
  )
}

pub type ProviderInstruction {
  AuthorizeInstruction(
    id: String,
    order_number: String,
    payment_method: String,
    amount_cents: Int,
    valid_until: Timestamp,
  )
  CaptureInstruction(id: String, order_number: String, amount_cents: Int)
  VoidInstruction(id: String, order_number: String)
  PayOutInstruction(
    id: String,
    order_number: String,
    refund_reference: String,
    amount_cents: Int,
  )
}

pub type ProviderReply {
  ProviderAccepted
  ProviderDeclined(reason: String)
  ProviderPending
  ProviderUnavailable(reason: String)
  ProviderNotFound
  ProviderPermanentError(status: Int, reason: String)
  ProviderConflict(reason: String)
}

pub type BillingEvent {
  PaymentAuthorizedEvent(
    order_number: String,
    authorized_amount_cents: Int,
    occurred_at: Timestamp,
  )
  PaymentDeclinedEvent(
    order_number: String,
    decline_reason: String,
    occurred_at: Timestamp,
  )
  PaymentLapsedEvent(order_number: String, occurred_at: Timestamp)
  PaymentCapturedEvent(
    order_number: String,
    captured_amount_cents: Int,
    released_amount_cents: Int,
    occurred_at: Timestamp,
  )
  PaymentVoidedEvent(
    order_number: String,
    released_amount_cents: Int,
    occurred_at: Timestamp,
  )
  PaymentRefundedEvent(
    order_number: String,
    refund_reference: String,
    amount_cents: Int,
    cumulative_refunded_cents: Int,
    occurred_at: Timestamp,
  )
}

pub type AttemptRefusal {
  PaymentMethodBlank
  PaymentPending
  PaymentClosedToAttempts(stage: String)
  EarlierAttemptAwaitingReply
  PaymentCutOffReached(order_cut_off: Timestamp)
}

pub type AttemptSummary {
  AttemptSummary(
    order_number: String,
    attempt_status: String,
    authorized_cents: Option(Int),
    decline_reason: Option(String),
  )
}

pub type Decision {
  Decision(
    payment: Payment,
    events: List(BillingEvent),
    escalations: List(Escalation),
    instructions: List(ProviderInstruction),
  )
}

pub fn stage_name(stage: PaymentStage) -> String {
  case stage {
    Open -> "open"
    AwaitingReply(..) -> "awaiting-reply"
    Authorized -> "authorized"
    Capturing(..) -> "capturing"
    CaptureFailed(..) -> "capture-failed"
    Voiding(..) -> "voiding"
    VoidFailed(..) -> "void-failed"
    Captured(..) -> "captured"
    Lapsed -> "lapsed"
    Closed -> "closed"
    Voided(..) -> "voided"
  }
}

pub fn is_unsettled(payment: Payment) -> Bool {
  case payment.stage {
    AwaitingReply(..) | Capturing(..) | Voiding(..) -> True
    Captured(refunds:, ..) ->
      list.any(refunds, fn(r) { r.state == RefundPending })
    Open
    | Authorized
    | CaptureFailed(..)
    | VoidFailed(..)
    | Lapsed
    | Closed
    | Voided(..) -> False
  }
}

/// BIL-R001 Open payment on Order Placed.
pub fn open_payment(
  order_number: String,
  customer_id: String,
  maximum_total_cents: Int,
  order_cut_off: Timestamp,
) -> Payment {
  Payment(
    order_number:,
    customer_id:,
    maximum_total_cents:,
    order_cut_off:,
    stage: Open,
    attempts: [],
  )
}

/// UC-002 Initiate a payment authorization attempt (BR-BIL-001, BR-BIL-002, ADR-0007).
pub fn initiate_attempt(
  payment_opt: Option(Payment),
  customer_id: String,
  payment_method: String,
  now: Timestamp,
  ttl_seconds: Int,
) -> Result(#(Payment, ProviderInstruction), AttemptRefusal) {
  case string.is_empty(string.trim(payment_method)) {
    True -> Error(PaymentMethodBlank)
    False ->
      case payment_opt {
        None -> Error(PaymentPending)
        Some(payment) ->
          case payment.customer_id == customer_id {
            False -> Error(PaymentPending)
            True ->
              case payment.stage {
                AwaitingReply(..) -> Error(EarlierAttemptAwaitingReply)
                Open ->
                  case timestamp.is_before(now, payment.order_cut_off) {
                    False -> Error(PaymentCutOffReached(payment.order_cut_off))
                    True -> {
                      let pos = list.length(payment.attempts) + 1
                      let id =
                        "ATT-"
                        <> payment.order_number
                        <> "-"
                        <> int.to_string(pos)
                      let valid_until =
                        timestamp.min(
                          timestamp.add_seconds(now, ttl_seconds),
                          payment.order_cut_off,
                        )
                      let attempt =
                        PaymentAttempt(
                          position: pos,
                          identifier: id,
                          payment_method:,
                          amount_cents: payment.maximum_total_cents,
                          initiated_at: now,
                          valid_until:,
                          outcome: AttemptAwaitingReply,
                        )
                      let updated =
                        Payment(
                          ..payment,
                          stage: AwaitingReply(
                            attempt_id: id,
                            cancellation_pending: False,
                          ),
                          attempts: list.append(payment.attempts, [attempt]),
                        )
                      let instr =
                        AuthorizeInstruction(
                          id:,
                          order_number: payment.order_number,
                          payment_method:,
                          amount_cents: payment.maximum_total_cents,
                          valid_until:,
                        )
                      Ok(#(updated, instr))
                    }
                  }
                other -> Error(PaymentClosedToAttempts(stage_name(other)))
              }
          }
      }
  }
}

/// Settles an authorization attempt reply from either initial `PUT` or reconciliation `GET` (ADR-0007, UC-002, UC-004 1a, BIL-R002).
pub fn settle_attempt_reply(
  payment: Payment,
  reply: ProviderReply,
  now: Timestamp,
  clock_skew_margin_seconds: Int,
) -> Decision {
  case payment.stage {
    AwaitingReply(attempt_id:, cancellation_pending:) ->
      case reply {
        ProviderAccepted -> {
          let attempts =
            update_attempt(payment.attempts, attempt_id, AttemptAuthorized(now))
          let auth_evt =
            PaymentAuthorizedEvent(
              order_number: payment.order_number,
              authorized_amount_cents: payment.maximum_total_cents,
              occurred_at: now,
            )
          case cancellation_pending {
            // Only void post-authorization when cancellation_pending is true (ADR-0007 / BIL-R002)
            True -> {
              let void_id = "VOID-" <> payment.order_number
              let updated =
                Payment(..payment, stage: Voiding(void_id), attempts:)
              Decision(
                payment: updated,
                events: [auth_evt],
                escalations: [],
                instructions: [VoidInstruction(void_id, payment.order_number)],
              )
            }
            // No cancellation pending -> even if now >= order_cut_off, UC-004 1a applies!
            False -> {
              let updated = Payment(..payment, stage: Authorized, attempts:)
              Decision(
                payment: updated,
                events: [auth_evt],
                escalations: [],
                instructions: [],
              )
            }
          }
        }

        ProviderDeclined(reason) ->
          close_attempt_as_declined(
            payment,
            attempt_id,
            cancellation_pending,
            reason,
            now,
            [],
          )

        ProviderPermanentError(status, reason) -> {
          let esc =
            Escalation(
              kind: ProviderInstructionFailed,
              order_number: payment.order_number,
              instruction_id: Some(attempt_id),
              refund_reference: None,
              detail: "authorize rejected HTTP "
                <> int.to_string(status)
                <> ": "
                <> reason,
              recorded_at: now,
            )
          close_attempt_as_declined(
            payment,
            attempt_id,
            cancellation_pending,
            reason,
            now,
            [esc],
          )
        }

        ProviderNotFound ->
          case find_attempt(payment.attempts, attempt_id) {
            None -> Decision(payment, [], [], [])
            Some(attempt) -> {
              let safe_expiry =
                timestamp.add_seconds(
                  attempt.valid_until,
                  clock_skew_margin_seconds,
                )
              case timestamp.is_at_or_after(now, safe_expiry) {
                // Safely past valid_until + clock_skew_margin -> close immediately without waiting for cut-off!
                True ->
                  close_attempt_as_declined(
                    payment,
                    attempt_id,
                    cancellation_pending,
                    "provider unavailable",
                    now,
                    [],
                  )
                False ->
                  // Before valid_until and no cancellation pending -> safe to re-issue PUT with identical valid_until
                  case
                    !cancellation_pending
                    && timestamp.is_before(now, attempt.valid_until)
                  {
                    True ->
                      Decision(
                        payment:,
                        events: [],
                        escalations: [],
                        instructions: [
                          AuthorizeInstruction(
                            id: attempt.identifier,
                            order_number: payment.order_number,
                            payment_method: attempt.payment_method,
                            amount_cents: attempt.amount_cents,
                            valid_until: attempt.valid_until,
                          ),
                        ],
                      )
                    False -> Decision(payment, [], [], [])
                  }
              }
            }
          }

        ProviderPending | ProviderUnavailable(_) | ProviderConflict(_) ->
          Decision(payment, [], [], [])
      }
    _ -> Decision(payment, [], [], [])
  }
}

fn close_attempt_as_declined(
  payment: Payment,
  attempt_id: String,
  cancellation_pending: Bool,
  reason: String,
  now: Timestamp,
  escalations: List(Escalation),
) -> Decision {
  let attempts =
    update_attempt(payment.attempts, attempt_id, AttemptDeclined(reason, now))
  case cancellation_pending {
    // BIL-R002: declined with pending cancellation closes payment without announcing Payment Declined or Payment Lapsed
    True ->
      Decision(
        payment: Payment(..payment, stage: Closed, attempts:),
        events: [],
        escalations:,
        instructions: [],
      )
    False -> {
      let decl_evt =
        PaymentDeclinedEvent(
          order_number: payment.order_number,
          decline_reason: reason,
          occurred_at: now,
        )
      case timestamp.is_at_or_after(now, payment.order_cut_off) {
        // UC-004 1a: declined at or after cut-off lapses immediately
        True ->
          Decision(
            payment: Payment(..payment, stage: Lapsed, attempts:),
            events: [decl_evt, PaymentLapsedEvent(payment.order_number, now)],
            escalations:,
            instructions: [],
          )
        // Before cut-off -> stays open for customer to try another method immediately
        False ->
          Decision(
            payment: Payment(..payment, stage: Open, attempts:),
            events: [decl_evt],
            escalations:,
            instructions: [],
          )
      }
    }
  }
}

/// UC-004 Lapse an open payment at or after order cut-off (BR-BIL-003).
pub fn lapse(payment: Payment, now: Timestamp) -> Decision {
  case payment.stage, timestamp.is_at_or_after(now, payment.order_cut_off) {
    Open, True ->
      Decision(
        payment: Payment(..payment, stage: Lapsed),
        events: [PaymentLapsedEvent(payment.order_number, now)],
        escalations: [],
        instructions: [],
      )
    _, _ -> Decision(payment, [], [], [])
  }
}

/// BIL-R002 Handle Order Cancelled (BR-BIL-006, ADR-0007).
pub fn handle_order_cancelled(payment: Payment, now: Timestamp) -> Decision {
  case payment.stage {
    Open ->
      Decision(
        payment: Payment(..payment, stage: Closed),
        events: [],
        escalations: [],
        instructions: [],
      )
    AwaitingReply(attempt_id:, cancellation_pending: False) ->
      Decision(
        payment: Payment(
          ..payment,
          stage: AwaitingReply(attempt_id:, cancellation_pending: True),
        ),
        events: [],
        escalations: [],
        instructions: [],
      )
    AwaitingReply(cancellation_pending: True, ..) ->
      Decision(payment, [], [], [])
    Authorized -> {
      let void_id = "VOID-" <> payment.order_number
      Decision(
        payment: Payment(..payment, stage: Voiding(void_id)),
        events: [],
        escalations: [],
        instructions: [VoidInstruction(void_id, payment.order_number)],
      )
    }
    Voiding(..) | VoidFailed(..) | Lapsed | Closed | Voided(..) ->
      Decision(payment, [], [], [])
    Capturing(..) | CaptureFailed(..) | Captured(..) ->
      Decision(
        payment:,
        events: [],
        escalations: [
          Escalation(
            kind: CancelledAfterCapture,
            order_number: payment.order_number,
            instruction_id: None,
            refund_reference: None,
            detail: "Order Cancelled received while payment stands in "
              <> stage_name(payment.stage),
            recorded_at: now,
          ),
        ],
        instructions: [],
      )
  }
}

/// Settles a void instruction reply (`VOID-<order>`).
pub fn settle_void_reply(
  payment: Payment,
  reply: ProviderReply,
  now: Timestamp,
) -> Decision {
  case payment.stage {
    Voiding(instruction_id) ->
      case reply {
        ProviderAccepted ->
          Decision(
            payment: Payment(
              ..payment,
              stage: Voided(released_cents: payment.maximum_total_cents),
            ),
            events: [
              PaymentVoidedEvent(
                order_number: payment.order_number,
                released_amount_cents: payment.maximum_total_cents,
                occurred_at: now,
              ),
            ],
            escalations: [],
            instructions: [],
          )
        ProviderDeclined(reason) ->
          Decision(
            payment: Payment(..payment, stage: VoidFailed(instruction_id)),
            events: [],
            escalations: [
              Escalation(
                kind: ProviderInstructionFailed,
                order_number: payment.order_number,
                instruction_id: Some(instruction_id),
                refund_reference: None,
                detail: "void declined: " <> reason,
                recorded_at: now,
              ),
            ],
            instructions: [],
          )
        ProviderPermanentError(status, reason) ->
          Decision(
            payment: Payment(..payment, stage: VoidFailed(instruction_id)),
            events: [],
            escalations: [
              Escalation(
                kind: ProviderInstructionFailed,
                order_number: payment.order_number,
                instruction_id: Some(instruction_id),
                refund_reference: None,
                detail: "void rejected HTTP "
                  <> int.to_string(status)
                  <> ": "
                  <> reason,
                recorded_at: now,
              ),
            ],
            instructions: [],
          )
        ProviderNotFound ->
          Decision(payment:, events: [], escalations: [], instructions: [
            VoidInstruction(instruction_id, payment.order_number),
          ])
        ProviderPending | ProviderUnavailable(_) | ProviderConflict(_) ->
          Decision(payment, [], [], [])
      }
    _ -> Decision(payment, [], [], [])
  }
}

/// BIL-R003 Initiate capture on Order Total Finalized (BR-BIL-004, BR-BIL-005, ADR-0007).
pub fn start_capture(
  payment: Payment,
  final_total_cents: Int,
  now: Timestamp,
) -> Decision {
  case payment.stage {
    Authorized ->
      case final_total_cents > payment.maximum_total_cents {
        True ->
          Decision(
            payment:,
            events: [],
            escalations: [
              Escalation(
                kind: CaptureAboveAuthorization,
                order_number: payment.order_number,
                instruction_id: None,
                refund_reference: None,
                detail: "final_total_cents "
                  <> int.to_string(final_total_cents)
                  <> " exceeds authorized "
                  <> int.to_string(payment.maximum_total_cents),
                recorded_at: now,
              ),
            ],
            instructions: [],
          )
        False ->
          case final_total_cents == 0 {
            True -> {
              let id = "VOID-" <> payment.order_number
              Decision(
                payment: Payment(
                  ..payment,
                  stage: Capturing(
                    final_total_cents: 0,
                    instruction_id: id,
                    held_refunds: [],
                  ),
                ),
                events: [],
                escalations: [],
                instructions: [VoidInstruction(id, payment.order_number)],
              )
            }
            False -> {
              let id = "CAP-" <> payment.order_number
              Decision(
                payment: Payment(
                  ..payment,
                  stage: Capturing(
                    final_total_cents:,
                    instruction_id: id,
                    held_refunds: [],
                  ),
                ),
                events: [],
                escalations: [],
                instructions: [
                  CaptureInstruction(
                    id,
                    payment.order_number,
                    final_total_cents,
                  ),
                ],
              )
            }
          }
      }
    _ -> Decision(payment, [], [], [])
  }
}

/// Settles a capture (or 0.00 void) instruction reply (`CAP-<order>` / `VOID-<order>`).
pub fn settle_capture_reply(
  payment: Payment,
  reply: ProviderReply,
  now: Timestamp,
) -> Decision {
  case payment.stage {
    Capturing(final_total_cents:, instruction_id:, held_refunds:) ->
      case reply {
        ProviderAccepted -> {
          let released = payment.maximum_total_cents - final_total_cents
          // Move held refunds within captured balance to pending payouts; escalate any excess
          let #(pending_refunds, payout_instrs, escs, _) =
            list.fold(held_refunds, #([], [], [], 0), fn(acc, hr) {
              let #(refs, instrs, es, sum) = acc
              case sum + hr.amount_cents <= final_total_cents {
                True -> #(
                  list.append(refs, [
                    BillingRefund(hr.reference, hr.amount_cents, RefundPending),
                  ]),
                  list.append(instrs, [
                    PayOutInstruction(
                      id: hr.reference,
                      order_number: payment.order_number,
                      refund_reference: hr.reference,
                      amount_cents: hr.amount_cents,
                    ),
                  ]),
                  es,
                  sum + hr.amount_cents,
                )
                False -> #(
                  refs,
                  instrs,
                  list.append(es, [
                    Escalation(
                      kind: RefundAboveCapture,
                      order_number: payment.order_number,
                      instruction_id: Some(hr.reference),
                      refund_reference: Some(hr.reference),
                      detail: "held refund exceeds captured amount",
                      recorded_at: now,
                    ),
                  ]),
                  sum,
                )
              }
            })
          Decision(
            payment: Payment(
              ..payment,
              stage: Captured(
                captured_cents: final_total_cents,
                released_cents: released,
                refunds: pending_refunds,
              ),
            ),
            events: [
              PaymentCapturedEvent(
                order_number: payment.order_number,
                captured_amount_cents: final_total_cents,
                released_amount_cents: released,
                occurred_at: now,
              ),
            ],
            escalations: escs,
            instructions: payout_instrs,
          )
        }
        ProviderDeclined(reason) ->
          Decision(
            payment: Payment(
              ..payment,
              stage: CaptureFailed(
                final_total_cents:,
                instruction_id:,
                held_refunds:,
              ),
            ),
            events: [],
            escalations: [
              Escalation(
                kind: ProviderInstructionFailed,
                order_number: payment.order_number,
                instruction_id: Some(instruction_id),
                refund_reference: None,
                detail: "capture declined: " <> reason,
                recorded_at: now,
              ),
            ],
            instructions: [],
          )
        ProviderPermanentError(status, reason) ->
          Decision(
            payment: Payment(
              ..payment,
              stage: CaptureFailed(
                final_total_cents:,
                instruction_id:,
                held_refunds:,
              ),
            ),
            events: [],
            escalations: [
              Escalation(
                kind: ProviderInstructionFailed,
                order_number: payment.order_number,
                instruction_id: Some(instruction_id),
                refund_reference: None,
                detail: "capture rejected HTTP "
                  <> int.to_string(status)
                  <> ": "
                  <> reason,
                recorded_at: now,
              ),
            ],
            instructions: [],
          )
        ProviderNotFound -> {
          let instr = case final_total_cents == 0 {
            True -> VoidInstruction(instruction_id, payment.order_number)
            False ->
              CaptureInstruction(
                instruction_id,
                payment.order_number,
                final_total_cents,
              )
          }
          Decision(payment:, events: [], escalations: [], instructions: [instr])
        }
        ProviderPending | ProviderUnavailable(_) | ProviderConflict(_) ->
          Decision(payment, [], [], [])
      }
    _ -> Decision(payment, [], [], [])
  }
}

/// BIL-R004 Pay refund on Refund Granted (strictly top-to-bottom priorities 1..7).
pub fn handle_refund_granted(
  payment: Payment,
  refund_reference: String,
  amount_cents: Int,
  now: Timestamp,
) -> Decision {
  case payment.stage {
    Captured(captured_cents:, released_cents:, refunds:) ->
      case list.find(refunds, fn(r) { r.reference == refund_reference }) {
        // Priority 1 & 2: paid, permanently failed, or already pending -> preserve
        Ok(_) -> Decision(payment, [], [], [])
        Error(Nil) -> {
          let committed_sum =
            list.fold(refunds, 0, fn(acc, r) {
              case r.state {
                RefundPaid | RefundPending -> acc + r.amount_cents
                RefundFailed -> acc
              }
            })
          case committed_sum + amount_cents <= captured_cents {
            // Priority 3: within captured balance
            True -> {
              let next_refunds =
                list.append(refunds, [
                  BillingRefund(refund_reference, amount_cents, RefundPending),
                ])
              Decision(
                payment: Payment(
                  ..payment,
                  stage: Captured(
                    captured_cents:,
                    released_cents:,
                    refunds: next_refunds,
                  ),
                ),
                events: [],
                escalations: [],
                instructions: [
                  PayOutInstruction(
                    id: refund_reference,
                    order_number: payment.order_number,
                    refund_reference:,
                    amount_cents:,
                  ),
                ],
              )
            }
            // Priority 4: exceeds captured balance -> escalate
            False ->
              Decision(
                payment:,
                events: [],
                escalations: [
                  Escalation(
                    kind: RefundAboveCapture,
                    order_number: payment.order_number,
                    instruction_id: Some(refund_reference),
                    refund_reference: Some(refund_reference),
                    detail: "refund exceeds captured balance",
                    recorded_at: now,
                  ),
                ],
                instructions: [],
              )
          }
        }
      }

    // Priority 5: capture in progress -> hold refund (deduplicated by reference)
    Capturing(final_total_cents:, instruction_id:, held_refunds:) ->
      case list.any(held_refunds, fn(h) { h.reference == refund_reference }) {
        True -> Decision(payment, [], [], [])
        False ->
          Decision(
            payment: Payment(
              ..payment,
              stage: Capturing(
                final_total_cents:,
                instruction_id:,
                held_refunds: list.append(held_refunds, [
                  HeldRefund(refund_reference, amount_cents),
                ]),
              ),
            ),
            events: [],
            escalations: [],
            instructions: [],
          )
      }

    // Priority 6 & 7: authorized (awaiting capture), capture-failed, void-failed, or non-captured stage -> escalate!
    Authorized
    | CaptureFailed(..)
    | VoidFailed(..)
    | Open
    | AwaitingReply(..)
    | Voiding(..)
    | Lapsed
    | Closed
    | Voided(..) ->
      Decision(
        payment:,
        events: [],
        escalations: [
          Escalation(
            kind: RefundOnUncapturedPayment,
            order_number: payment.order_number,
            instruction_id: None,
            refund_reference: Some(refund_reference),
            detail: "Refund Granted received while payment stands in "
              <> stage_name(payment.stage),
            recorded_at: now,
          ),
        ],
        instructions: [],
      )
  }
}

/// Settles a refund payout reply (`<refund-ref>`).
pub fn settle_refund_reply(
  payment: Payment,
  refund_reference: String,
  reply: ProviderReply,
  now: Timestamp,
) -> Decision {
  case payment.stage {
    Captured(captured_cents:, released_cents:, refunds:) ->
      case list.find(refunds, fn(r) { r.reference == refund_reference }) {
        Ok(BillingRefund(amount_cents:, state: RefundPending, ..)) ->
          case reply {
            ProviderAccepted -> {
              let updated_refunds =
                list.map(refunds, fn(r) {
                  case r.reference == refund_reference {
                    True -> BillingRefund(..r, state: RefundPaid)
                    False -> r
                  }
                })
              let cumulative =
                list.fold(updated_refunds, 0, fn(acc, r) {
                  case r.state {
                    RefundPaid -> acc + r.amount_cents
                    _ -> acc
                  }
                })
              Decision(
                payment: Payment(
                  ..payment,
                  stage: Captured(
                    captured_cents:,
                    released_cents:,
                    refunds: updated_refunds,
                  ),
                ),
                events: [
                  PaymentRefundedEvent(
                    order_number: payment.order_number,
                    refund_reference:,
                    amount_cents:,
                    cumulative_refunded_cents: cumulative,
                    occurred_at: now,
                  ),
                ],
                escalations: [],
                instructions: [],
              )
            }
            ProviderDeclined(reason) ->
              mark_refund_failed(
                payment,
                captured_cents,
                released_cents,
                refunds,
                refund_reference,
                "refund payout declined: " <> reason,
                now,
              )
            ProviderPermanentError(status, reason) ->
              mark_refund_failed(
                payment,
                captured_cents,
                released_cents,
                refunds,
                refund_reference,
                "refund payout rejected HTTP "
                  <> int.to_string(status)
                  <> ": "
                  <> reason,
                now,
              )
            ProviderNotFound ->
              Decision(payment:, events: [], escalations: [], instructions: [
                PayOutInstruction(
                  id: refund_reference,
                  order_number: payment.order_number,
                  refund_reference:,
                  amount_cents:,
                ),
              ])
            ProviderPending | ProviderUnavailable(_) | ProviderConflict(_) ->
              Decision(payment, [], [], [])
          }
        _ -> Decision(payment, [], [], [])
      }
    _ -> Decision(payment, [], [], [])
  }
}

fn mark_refund_failed(
  payment: Payment,
  captured_cents: Int,
  released_cents: Int,
  refunds: List(BillingRefund),
  refund_reference: String,
  detail: String,
  now: Timestamp,
) -> Decision {
  let updated_refunds =
    list.map(refunds, fn(r) {
      case r.reference == refund_reference {
        True -> BillingRefund(..r, state: RefundFailed)
        False -> r
      }
    })
  Decision(
    payment: Payment(
      ..payment,
      stage: Captured(
        captured_cents:,
        released_cents:,
        refunds: updated_refunds,
      ),
    ),
    events: [],
    escalations: [
      Escalation(
        kind: ProviderInstructionFailed,
        order_number: payment.order_number,
        instruction_id: Some(refund_reference),
        refund_reference: Some(refund_reference),
        detail:,
        recorded_at: now,
      ),
    ],
    instructions: [],
  )
}

pub fn find_attempt(
  attempts: List(PaymentAttempt),
  id: String,
) -> Option(PaymentAttempt) {
  list.find(attempts, fn(a) { a.identifier == id }) |> option.from_result
}

fn update_attempt(
  attempts: List(PaymentAttempt),
  id: String,
  outcome: AttemptOutcome,
) -> List(PaymentAttempt) {
  list.map(attempts, fn(a) {
    case a.identifier == id {
      True -> PaymentAttempt(..a, outcome:)
      False -> a
    }
  })
}

pub fn summary_for_attempt(
  payment: Payment,
  attempt_id: String,
) -> AttemptSummary {
  case find_attempt(payment.attempts, attempt_id) {
    Some(PaymentAttempt(outcome: AttemptAuthorized(..), amount_cents:, ..)) ->
      AttemptSummary(
        order_number: payment.order_number,
        attempt_status: "authorized",
        authorized_cents: Some(amount_cents),
        decline_reason: None,
      )
    Some(PaymentAttempt(outcome: AttemptDeclined(reason:, ..), ..)) ->
      AttemptSummary(
        order_number: payment.order_number,
        attempt_status: "declined",
        authorized_cents: None,
        decline_reason: Some(reason),
      )
    _ ->
      AttemptSummary(
        order_number: payment.order_number,
        attempt_status: "processing",
        authorized_cents: None,
        decline_reason: None,
      )
  }
}
