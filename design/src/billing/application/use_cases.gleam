//// Billing use cases (UC-002, UC-004), event reactions (BIL-R001..R004), and provider reconciliation.
//// @implements UC-002, UC-004, BIL-R001, BIL-R002, BIL-R003, BIL-R004, BR-GEN-001, FR-GEN-008, ADR-0007

import billing/application/ports.{
  type BillingDeps, type BillingSnapshot, type IncomingEvent, BillingSnapshot,
  JournalEntry, OrderCancelledIn, OrderPlacedIn, OrderTotalFinalizedIn,
  PayCommit, PayDomainRefusal, PayIdempotenceConflict, RefundGrantedIn,
  ReplayedAttempt, StartedAttempt, TxOutput,
}
import billing/domain/payment.{
  type AttemptRefusal, type AttemptSummary, type BillingEvent, type Decision,
  type Payment, type ProviderInstruction, type ProviderReply,
  AuthorizeInstruction, AwaitingReply, CaptureInstruction, Captured, Capturing,
  Escalation, PayOutInstruction, ProviderConflict, ProviderInstructionConflict,
  ProviderNotFound, RefundPending, VoidInstruction, Voiding,
}
import gleam/dict
import gleam/list
import gleam/option.{None, Some}
import timekit/timestamp.{type Timestamp}
import workflow/command.{type Failure, Refusal, Unavailable}
import workflow/commit
import workflow/reaction

pub type PayFailureRefusal {
  PayRequestConflict
  PayFailed(AttemptRefusal)
}

/// UC-002 Pay for an order.
/// Returns `#(http_status, AttemptSummary)` where settled attempts return `201` and
/// unsettled `Unknown`/`Unavailable` attempts return `202`.
pub fn pay_for_order(
  deps: BillingDeps,
  customer_id: String,
  request_id: String,
  order_number: String,
  payment_method: String,
) -> Result(#(Int, AttemptSummary), Failure(PayFailureRefusal)) {
  let fp = ports.pay_fingerprint(order_number, payment_method)
  let now = deps.clock.now()
  case
    deps.store.transact_pay(fn(snap) {
      case
        command.once(
          snap,
          fn(s) {
            case ports.lookup_journal(s, customer_id, request_id) {
              Some(JournalEntry(fingerprint:, attempt_id:, summary:)) -> {
                // Return live status if attempt settled asynchronously since initial 202
                let live = case dict.get(s.payments, order_number) {
                  Ok(p) -> payment.summary_for_attempt(p, attempt_id)
                  Error(Nil) -> summary
                }
                Some(#(fingerprint, ReplayedAttempt(live)))
              }
              None -> None
            }
          },
          fp,
          PayIdempotenceConflict,
          fn(s) {
            let p_opt = dict.get(s.payments, order_number) |> option.from_result
            case
              payment.initiate_attempt(
                p_opt,
                customer_id,
                payment_method,
                now,
                deps.provider_request_ttl_seconds,
              )
            {
              // Note: PaymentPending (404) and other refusals do NOT consume Idempotency-Key
              Error(r) -> Error(PayDomainRefusal(r))
              Ok(#(updated, instr)) -> {
                let attempt_id = instruction_id(instr)
                let next_snap =
                  BillingSnapshot(
                    ..s,
                    payments: dict.insert(s.payments, order_number, updated),
                  )
                Ok(
                  #(
                    next_snap,
                    StartedAttempt(attempt_id:, instruction: instr),
                    [],
                  ),
                )
              }
            }
          },
          fn(next_snap, fingerprint, outcome) {
            case outcome {
              StartedAttempt(attempt_id:, ..) -> {
                let initial_summary = case
                  dict.get(next_snap.payments, order_number)
                {
                  Ok(p) -> payment.summary_for_attempt(p, attempt_id)
                  Error(Nil) ->
                    payment.AttemptSummary(
                      order_number,
                      "processing",
                      None,
                      None,
                    )
                }
                BillingSnapshot(
                  ..next_snap,
                  journal: dict.insert(
                    next_snap.journal,
                    #(customer_id, request_id),
                    JournalEntry(
                      fingerprint:,
                      attempt_id:,
                      summary: initial_summary,
                    ),
                  ),
                )
              }
              ReplayedAttempt(_) -> next_snap
            }
          },
        )
      {
        Error(e) -> Error(e)
        Ok(#(next, value, events)) -> Ok(TxOutput(next:, events:, value:))
      }
    })
  {
    Error(PayIdempotenceConflict) -> Error(Refusal(PayRequestConflict))
    Error(PayDomainRefusal(r)) -> Error(Refusal(PayFailed(r)))
    Error(PayCommit(commit.Conflict)) ->
      Error(Unavailable("optimistic concurrency conflict"))
    Error(PayCommit(commit.Unavailable(reason))) -> Error(Unavailable(reason))
    Ok(ReplayedAttempt(summary)) -> Ok(#(status_for_summary(summary), summary))
    Ok(StartedAttempt(attempt_id:, instruction:)) -> {
      // Execute external provider call outside DB transaction, then persist settlement
      let reply = execute_instruction_with_conflict_check(deps, instruction)
      let _ = settle_instruction(deps, order_number, instruction, reply, False)
      case deps.store.read_snapshot() {
        Error(reason) -> Error(Unavailable(reason))
        Ok(snap) ->
          case dict.get(snap.payments, order_number) {
            Ok(p) -> {
              let summary = payment.summary_for_attempt(p, attempt_id)
              Ok(#(status_for_summary(summary), summary))
            }
            Error(Nil) -> Error(Unavailable("payment record missing"))
          }
      }
    }
  }
}

fn status_for_summary(summary: AttemptSummary) -> Int {
  case summary.attempt_status {
    "processing" -> 202
    _ -> 201
  }
}

/// Handles incoming Ordering events (BIL-R001 .. BIL-R004) idempotently and executes any emitted instructions.
pub fn handle_event(
  deps: BillingDeps,
  incoming: IncomingEvent,
) -> Result(Nil, String) {
  let event_id = incoming_event_id(incoming)
  let now = deps.clock.now()
  let tx_res =
    commit.attempt(3, fn() {
      deps.store.transact_state(fn(snap) {
        let #(next_snap, events, instructions) =
          reaction.once(
            snap,
            event_id,
            fn(s, id) { list.contains(s.handled_events, id) },
            fn(s, id) {
              BillingSnapshot(..s, handled_events: [id, ..s.handled_events])
            },
            [],
            fn(s) { apply_incoming(s, incoming, now) },
          )
        Ok(TxOutput(next: next_snap, events:, value: instructions))
      })
    })

  case tx_res {
    Error(reason) -> Error(reason)
    Ok(instructions) -> run_instructions(deps, instructions, False)
  }
}

fn apply_incoming(
  snap: BillingSnapshot,
  incoming: IncomingEvent,
  now: Timestamp,
) -> #(BillingSnapshot, List(BillingEvent), List(ProviderInstruction)) {
  case incoming {
    OrderPlacedIn(
      order_number:,
      customer_id:,
      maximum_total_cents:,
      order_cut_off:,
      ..,
    ) -> {
      let next_payments = case dict.has_key(snap.payments, order_number) {
        True -> snap.payments
        False ->
          dict.insert(
            snap.payments,
            order_number,
            payment.open_payment(
              order_number,
              customer_id,
              maximum_total_cents,
              order_cut_off,
            ),
          )
      }
      #(BillingSnapshot(..snap, payments: next_payments), [], [])
    }
    OrderCancelledIn(order_number:, ..) ->
      apply_decision_to_snap(snap, order_number, fn(p) {
        payment.handle_order_cancelled(p, now)
      })
    OrderTotalFinalizedIn(order_number:, final_total_cents:, ..) ->
      apply_decision_to_snap(snap, order_number, fn(p) {
        payment.start_capture(p, final_total_cents, now)
      })
    RefundGrantedIn(order_number:, refund_reference:, amount_cents:, ..) ->
      apply_decision_to_snap(snap, order_number, fn(p) {
        payment.handle_refund_granted(p, refund_reference, amount_cents, now)
      })
  }
}

/// Scheduled task entrypoint (`billing-scheduler`):
/// 1. Reconciles every unsettled payment via GET /instructions/{id}; on 404, re-issues PUT
///    from durable payment state in the same scheduler pass (at most once per pass, ADR-0007).
/// 2. Sweeps open payments at or after order cut-off (UC-004).
pub fn run_scheduled_tasks(deps: BillingDeps) -> Result(Nil, String) {
  case deps.store.read_snapshot() {
    Error(reason) -> Error(reason)
    Ok(snap) -> {
      let _ =
        list.each(dict.values(snap.payments), fn(p) {
          case payment.is_unsettled(p) {
            False -> Nil
            True -> {
              let _ = reconcile_payment(deps, p)
              Nil
            }
          }
        })
      let now = deps.clock.now()
      let _ =
        commit.attempt(3, fn() {
          deps.store.transact_state(fn(cur) {
            let #(next_payments, all_events) =
              dict.fold(cur.payments, #(cur.payments, []), fn(acc, onum, p) {
                let #(pmap, evts) = acc
                let dec = payment.lapse(p, now)
                #(
                  dict.insert(pmap, onum, dec.payment),
                  list.append(evts, dec.events),
                )
              })
            Ok(
              TxOutput(
                next: BillingSnapshot(..cur, payments: next_payments),
                events: all_events,
                value: [],
              ),
            )
          })
        })
      Ok(Nil)
    }
  }
}

fn reconcile_payment(deps: BillingDeps, p: Payment) -> Result(Nil, String) {
  case p.stage {
    AwaitingReply(attempt_id:, ..) -> {
      let reply = deps.provider.inquire(attempt_id)
      let instr = case payment.find_attempt(p.attempts, attempt_id) {
        Some(a) ->
          AuthorizeInstruction(
            a.identifier,
            p.order_number,
            a.payment_method,
            a.amount_cents,
            a.valid_until,
          )
        None -> VoidInstruction(attempt_id, p.order_number)
      }
      settle_instruction(deps, p.order_number, instr, reply, True)
    }
    Capturing(final_total_cents:, instruction_id:, ..) -> {
      let reply = deps.provider.inquire(instruction_id)
      let instr = case final_total_cents == 0 {
        True -> VoidInstruction(instruction_id, p.order_number)
        False ->
          CaptureInstruction(instruction_id, p.order_number, final_total_cents)
      }
      settle_instruction(deps, p.order_number, instr, reply, True)
    }
    Voiding(instruction_id:) -> {
      let reply = deps.provider.inquire(instruction_id)
      settle_instruction(
        deps,
        p.order_number,
        VoidInstruction(instruction_id, p.order_number),
        reply,
        True,
      )
    }
    Captured(refunds:, ..) -> {
      list.each(refunds, fn(r) {
        case r.state {
          RefundPending -> {
            let reply = deps.provider.inquire(r.reference)
            let _ =
              settle_instruction(
                deps,
                p.order_number,
                PayOutInstruction(
                  r.reference,
                  p.order_number,
                  r.reference,
                  r.amount_cents,
                ),
                reply,
                True,
              )
            Nil
          }
          _ -> Nil
        }
      })
      Ok(Nil)
    }
    _ -> Ok(Nil)
  }
}

fn run_instructions(
  deps: BillingDeps,
  instructions: List(ProviderInstruction),
  allow_reissue: Bool,
) -> Result(Nil, String) {
  case instructions {
    [] -> Ok(Nil)
    [instr, ..rest] -> {
      let onum = instruction_order_number(instr)
      let reply = execute_instruction_with_conflict_check(deps, instr)
      let _ = settle_instruction(deps, onum, instr, reply, allow_reissue)
      run_instructions(deps, rest, allow_reissue)
    }
  }
}

/// Executes PUT /instructions/{id}; on 409 instruction-conflict, records a conflict escalation
/// and immediately reconciles via GET /instructions/{id} (ADR-0007).
fn execute_instruction_with_conflict_check(
  deps: BillingDeps,
  instr: ProviderInstruction,
) -> ProviderReply {
  case deps.provider.instruct(instr) {
    ProviderConflict(reason) -> {
      let now = deps.clock.now()
      let id = instruction_id(instr)
      let onum = instruction_order_number(instr)
      let esc =
        Escalation(
          kind: ProviderInstructionConflict,
          order_number: onum,
          instruction_id: Some(id),
          refund_reference: instruction_refund_ref(instr),
          detail: "409 instruction-conflict: " <> reason,
          recorded_at: now,
        )
      let _ =
        commit.attempt(3, fn() {
          deps.store.transact_state(fn(snap) {
            Ok(
              TxOutput(
                next: BillingSnapshot(
                  ..snap,
                  escalations: list.append(snap.escalations, [esc]),
                ),
                events: [],
                value: [],
              ),
            )
          })
        })
      // Query real state at provider before deciding next transition
      deps.provider.inquire(id)
    }
    other -> other
  }
}

fn settle_instruction(
  deps: BillingDeps,
  order_number: String,
  instr: ProviderInstruction,
  reply: ProviderReply,
  allow_reissue: Bool,
) -> Result(Nil, String) {
  let now = deps.clock.now()
  let res =
    commit.attempt(3, fn() {
      deps.store.transact_state(fn(snap) {
        case dict.get(snap.payments, order_number) {
          Error(Nil) -> Ok(TxOutput(next: snap, events: [], value: []))
          Ok(p) -> {
            let dec = case instr, p.stage {
              AuthorizeInstruction(id: instr_id, ..),
                AwaitingReply(attempt_id:, ..)
                if instr_id == attempt_id
              ->
                payment.settle_attempt_reply(
                  p,
                  reply,
                  now,
                  deps.clock_skew_margin_seconds,
                )
              VoidInstruction(id: instr_id, ..), Voiding(instruction_id:)
                if instr_id == instruction_id
              -> payment.settle_void_reply(p, reply, now)
              CaptureInstruction(id: instr_id, ..),
                Capturing(instruction_id:, ..)
                if instr_id == instruction_id
              -> payment.settle_capture_reply(p, reply, now)
              VoidInstruction(id: instr_id, ..), Capturing(instruction_id:, ..)
                if instr_id == instruction_id
              -> payment.settle_capture_reply(p, reply, now)
              PayOutInstruction(refund_reference:, ..), Captured(..) ->
                payment.settle_refund_reply(p, refund_reference, reply, now)
              _, _ -> payment.Decision(p, [], [], [])
            }
            let next_snap =
              BillingSnapshot(
                ..snap,
                payments: dict.insert(snap.payments, order_number, dec.payment),
                escalations: list.append(snap.escalations, dec.escalations),
              )
            Ok(TxOutput(
              next: next_snap,
              events: dec.events,
              value: dec.instructions,
            ))
          }
        }
      })
    })
  case res {
    Error(reason) -> Error(reason)
    Ok(follow_ups) ->
      case reply, allow_reissue {
        // Re-issue PUT once in the same scheduler pass on GET 404; never recurse if PUT itself gets 404.
        ProviderNotFound, True -> run_instructions(deps, follow_ups, False)
        ProviderNotFound, False -> Ok(Nil)
        _, _ -> run_instructions(deps, follow_ups, False)
      }
  }
}

fn apply_decision_to_snap(
  snap: BillingSnapshot,
  order_number: String,
  decide: fn(Payment) -> Decision,
) -> #(BillingSnapshot, List(BillingEvent), List(ProviderInstruction)) {
  case dict.get(snap.payments, order_number) {
    Error(Nil) -> #(snap, [], [])
    Ok(p) -> {
      let dec = decide(p)
      #(
        BillingSnapshot(
          ..snap,
          payments: dict.insert(snap.payments, order_number, dec.payment),
          escalations: list.append(snap.escalations, dec.escalations),
        ),
        dec.events,
        dec.instructions,
      )
    }
  }
}

fn incoming_event_id(ev: IncomingEvent) -> String {
  case ev {
    OrderPlacedIn(event_id:, ..) -> event_id
    OrderCancelledIn(event_id:, ..) -> event_id
    OrderTotalFinalizedIn(event_id:, ..) -> event_id
    RefundGrantedIn(event_id:, ..) -> event_id
  }
}

fn instruction_id(instr: ProviderInstruction) -> String {
  case instr {
    AuthorizeInstruction(id:, ..) -> id
    CaptureInstruction(id:, ..) -> id
    VoidInstruction(id:, ..) -> id
    PayOutInstruction(id:, ..) -> id
  }
}

fn instruction_order_number(instr: ProviderInstruction) -> String {
  case instr {
    AuthorizeInstruction(order_number:, ..) -> order_number
    CaptureInstruction(order_number:, ..) -> order_number
    VoidInstruction(order_number:, ..) -> order_number
    PayOutInstruction(order_number:, ..) -> order_number
  }
}

fn instruction_refund_ref(instr: ProviderInstruction) -> option.Option(String) {
  case instr {
    PayOutInstruction(refund_reference:, ..) -> Some(refund_reference)
    _ -> None
  }
}
