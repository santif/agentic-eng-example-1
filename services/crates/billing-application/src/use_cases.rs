//! Billing use cases (UC-002, UC-004), event reactions (BIL-R001..R004), and provider reconciliation.
//! @implements UC-002, UC-004, BIL-R001, BIL-R002, BIL-R003, BIL-R004, BR-GEN-001, FR-GEN-008, ADR-0007

use billing_domain::payment::{
    self, AttemptRefusal, AttemptSummary, Escalation, EscalationKind, Payment, PaymentStage,
    ProviderInstruction, ProviderReply, RefundState,
};
use clock::Clock;
use workflow::command::{self, TxOutcome};
use workflow::{CommitError, Failure, commit, reaction};

use crate::fingerprints;
use crate::ports::{BillingStore, BillingTx, IncomingEvent, PaymentProviderPort};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PayFailureRefusal {
    RequestConflict,
    Failed(AttemptRefusal),
}

enum PayTxResult {
    Replayed(AttemptSummary),
    Started {
        attempt_id: String,
        instruction: ProviderInstruction,
    },
}

/// Application service for the Billing bounded context.
pub struct BillingService<S, P, C> {
    store: S,
    provider: P,
    clock: C,
    provider_request_ttl_seconds: i64,
    clock_skew_margin_seconds: i64,
}

impl<S, P, C> BillingService<S, P, C>
where
    S: BillingStore,
    P: PaymentProviderPort,
    C: Clock,
{
    pub fn new(
        store: S,
        provider: P,
        clock: C,
        provider_request_ttl_seconds: i64,
        clock_skew_margin_seconds: i64,
    ) -> Self {
        Self {
            store,
            provider,
            clock,
            provider_request_ttl_seconds,
            clock_skew_margin_seconds,
        }
    }

    /// UC-002 Pay for an order.
    /// Returns `(http_status, AttemptSummary)`: `201` if settled, `202` if awaiting provider settlement.
    pub async fn pay_for_order(
        &self,
        customer_id: &str,
        request_id: &str,
        order_number: &str,
        payment_method: &str,
    ) -> Result<(u16, AttemptSummary), Failure<PayFailureRefusal>> {
        let fp = fingerprints::pay_for_order(order_number, payment_method);
        let tx_res = command::once(3, || async {
            let now = self.clock.now();
            let mut tx = match self.store.begin().await {
                Ok(t) => t,
                Err(e) => return TxOutcome::Commit(e),
            };
            let existing = match tx.lookup_request(customer_id, request_id).await {
                Ok(rec) => rec,
                Err(e) => return TxOutcome::Commit(e),
            };
            match command::check_journal(
                existing.map(|r| (r.fingerprint.clone(), r)),
                &fp,
                PayFailureRefusal::RequestConflict,
            ) {
                Err(r) => return TxOutcome::Refusal(r),
                Ok(Some(rec)) => {
                    if rec.kind != "pay-for-order" {
                        return TxOutcome::Refusal(PayFailureRefusal::RequestConflict);
                    }
                    let attempt_id = rec.reference.unwrap_or_default();
                    let summary = match tx.load_payment(order_number).await {
                        Ok(Some(p)) => p.summary_for_attempt(&attempt_id),
                        Ok(None) => AttemptSummary {
                            order_number: order_number.to_owned(),
                            attempt_status: "processing".to_owned(),
                            authorized_cents: None,
                            decline_reason: None,
                        },
                        Err(e) => return TxOutcome::Commit(e),
                    };
                    if let Err(e) = tx.commit().await {
                        return TxOutcome::Commit(e);
                    }
                    return TxOutcome::Committed(PayTxResult::Replayed(summary));
                }
                Ok(None) => {}
            }

            let payment_opt = match tx.load_payment(order_number).await {
                Ok(p) => p,
                Err(e) => return TxOutcome::Commit(e),
            };
            let prev_version = payment_opt.as_ref().map(|p| p.version).unwrap_or(0);
            let (updated, instruction) = match payment::initiate_attempt(
                payment_opt.as_ref(),
                customer_id,
                payment_method,
                now,
                self.provider_request_ttl_seconds,
            ) {
                Ok(pair) => pair,
                Err(r) => return TxOutcome::Refusal(PayFailureRefusal::Failed(r)),
            };
            let attempt_id = instruction.id().to_owned();
            if let Err(e) = tx.update_payment(&updated, prev_version).await {
                return TxOutcome::Commit(e);
            }
            if let Err(e) = tx
                .record_request(
                    customer_id,
                    request_id,
                    "pay-for-order",
                    &fp,
                    order_number,
                    "started",
                    Some(&attempt_id),
                    now,
                )
                .await
            {
                return TxOutcome::Commit(e);
            }
            match tx.commit().await {
                Ok(()) => TxOutcome::Committed(PayTxResult::Started {
                    attempt_id,
                    instruction,
                }),
                Err(e) => TxOutcome::Commit(e),
            }
        })
        .await?;

        match tx_res {
            PayTxResult::Replayed(summary) => Ok((status_for_summary(&summary), summary)),
            PayTxResult::Started {
                attempt_id,
                instruction,
            } => {
                let reply = self
                    .execute_instruction_with_conflict_check(&instruction)
                    .await;
                let _ = self
                    .settle_instruction(order_number, &instruction, &reply, false)
                    .await;
                match self.store.read_payment(order_number).await {
                    Ok(Some(p)) => {
                        let summary = p.summary_for_attempt(&attempt_id);
                        Ok((status_for_summary(&summary), summary))
                    }
                    Ok(None) => Err(Failure::Unavailable("payment record missing".to_owned())),
                    Err(e) => Err(Failure::Unavailable(e.to_string())),
                }
            }
        }
    }

    /// Handles incoming Ordering events (BIL-R001..BIL-R004) idempotently and executes emitted provider instructions.
    pub async fn handle_event(&self, incoming: IncomingEvent) -> Result<(), CommitError> {
        let event_id = incoming.event_id().to_owned();
        let instructions = reaction::once(3, || async {
            let now = self.clock.now();
            let mut tx = self.store.begin().await?;
            if tx.is_event_handled(&event_id).await? {
                tx.commit().await?;
                return Ok(Vec::new());
            }

            let emitted_instructions = match &incoming {
                IncomingEvent::OrderPlaced {
                    order_number,
                    customer_id,
                    maximum_total_cents,
                    order_cut_off,
                    ..
                } => {
                    if tx.load_payment(order_number).await?.is_none() {
                        let p = payment::open_payment(
                            order_number.clone(),
                            customer_id.clone(),
                            *maximum_total_cents,
                            *order_cut_off,
                        );
                        tx.insert_payment(&p).await?;
                    }
                    Vec::new()
                }
                IncomingEvent::OrderCancelled { order_number, .. } => {
                    self.apply_decision_in_tx(&mut tx, order_number, now, |p| {
                        payment::handle_order_cancelled(p, now)
                    })
                    .await?
                }
                IncomingEvent::OrderTotalFinalized {
                    order_number,
                    final_total_cents,
                    ..
                } => {
                    self.apply_decision_in_tx(&mut tx, order_number, now, |p| {
                        payment::start_capture(p, *final_total_cents, now)
                    })
                    .await?
                }
                IncomingEvent::RefundGranted {
                    order_number,
                    refund_reference,
                    amount_cents,
                    ..
                } => {
                    self.apply_decision_in_tx(&mut tx, order_number, now, |p| {
                        payment::handle_refund_granted(p, refund_reference, *amount_cents, now)
                    })
                    .await?
                }
            };

            tx.mark_event_handled(&event_id, now).await?;
            tx.commit().await?;
            Ok(emitted_instructions)
        })
        .await?;

        self.run_instructions(&instructions, false).await;
        Ok(())
    }

    /// Scheduled pass (`billing-scheduler`):
    /// 1. Reconciles every unsettled payment via `GET /instructions/{id}`; on `404`, re-issues `PUT`
    ///    once from durable payment state in the same pass (ADR-0007).
    /// 2. Sweeps open payments at or after order cut-off (UC-004).
    pub async fn run_scheduled_tasks(&self) -> Result<(), CommitError> {
        let unsettled = self.store.list_unsettled_order_numbers().await?;
        for order_number in unsettled {
            if let Ok(Some(p)) = self.store.read_payment(&order_number).await
                && p.is_unsettled()
            {
                let _ = self.reconcile_payment(&p).await;
            }
        }

        let now = self.clock.now();
        let due_for_lapse = self.store.list_open_due_for_lapse(now).await?;
        for order_number in due_for_lapse {
            let _ = commit::attempt(3, || async {
                let mut tx = self.store.begin().await?;
                if let Some(p) = tx.load_payment(&order_number).await? {
                    let prev_version = p.version;
                    let dec = payment::lapse(&p, now);
                    if dec.payment.version != prev_version {
                        tx.update_payment(&dec.payment, prev_version).await?;
                    }
                    if !dec.events.is_empty() {
                        tx.append_events(&dec.events, now).await?;
                    }
                }
                tx.commit().await
            })
            .await;
        }
        Ok(())
    }

    async fn reconcile_payment(&self, p: &Payment) -> Result<(), CommitError> {
        match &p.stage {
            PaymentStage::AwaitingReply { attempt_id, .. } => {
                let reply = self.provider.inquire(attempt_id).await;
                let instr = match p.find_attempt(attempt_id) {
                    Some(a) => ProviderInstruction::Authorize {
                        id: a.identifier.clone(),
                        order_number: p.order_number.clone(),
                        payment_method: a.payment_method.clone(),
                        amount_cents: a.amount_cents,
                        valid_until: a.valid_until,
                    },
                    None => ProviderInstruction::Void {
                        id: attempt_id.clone(),
                        order_number: p.order_number.clone(),
                    },
                };
                self.settle_instruction(&p.order_number, &instr, &reply, true)
                    .await
            }
            PaymentStage::Capturing {
                final_total_cents,
                instruction_id,
                ..
            } => {
                let reply = self.provider.inquire(instruction_id).await;
                let instr = if *final_total_cents == 0 {
                    ProviderInstruction::Void {
                        id: instruction_id.clone(),
                        order_number: p.order_number.clone(),
                    }
                } else {
                    ProviderInstruction::Capture {
                        id: instruction_id.clone(),
                        order_number: p.order_number.clone(),
                        amount_cents: *final_total_cents,
                    }
                };
                self.settle_instruction(&p.order_number, &instr, &reply, true)
                    .await
            }
            PaymentStage::Voiding { instruction_id } => {
                let reply = self.provider.inquire(instruction_id).await;
                let instr = ProviderInstruction::Void {
                    id: instruction_id.clone(),
                    order_number: p.order_number.clone(),
                };
                self.settle_instruction(&p.order_number, &instr, &reply, true)
                    .await
            }
            PaymentStage::Captured { refunds, .. } => {
                for r in refunds {
                    if r.state == RefundState::Pending {
                        let reply = self.provider.inquire(&r.reference).await;
                        let instr = ProviderInstruction::PayOut {
                            id: r.reference.clone(),
                            order_number: p.order_number.clone(),
                            refund_reference: r.reference.clone(),
                            amount_cents: r.amount_cents,
                        };
                        let _ = self
                            .settle_instruction(&p.order_number, &instr, &reply, true)
                            .await;
                    }
                }
                Ok(())
            }
            _ => Ok(()),
        }
    }

    async fn run_instructions(&self, instructions: &[ProviderInstruction], allow_reissue: bool) {
        let mut queue: Vec<(ProviderInstruction, bool)> = instructions
            .iter()
            .cloned()
            .map(|i| (i, allow_reissue))
            .collect();
        let mut idx = 0;
        while idx < queue.len() {
            let (instr, reissue) = queue[idx].clone();
            idx += 1;
            let onum = instr.order_number().to_owned();
            let reply = self.execute_instruction_with_conflict_check(&instr).await;
            if let Ok(follow_ups) = self
                .settle_instruction_collecting(&onum, &instr, &reply, reissue)
                .await
            {
                for next in follow_ups {
                    queue.push((next, false));
                }
            }
        }
    }

    /// Executes `PUT /instructions/{id}`; on `409 instruction-conflict`, records an escalation
    /// and queries `GET /instructions/{id}` before settling (ADR-0007).
    async fn execute_instruction_with_conflict_check(
        &self,
        instr: &ProviderInstruction,
    ) -> ProviderReply {
        match self.provider.instruct(instr).await {
            ProviderReply::Conflict(reason) => {
                let now = self.clock.now();
                let esc = Escalation {
                    kind: EscalationKind::ProviderInstructionConflict,
                    order_number: instr.order_number().to_owned(),
                    final_total_cents: None,
                    authorized_cents: None,
                    refund_reference: instr.refund_reference().map(str::to_owned),
                    refund_cents: None,
                    captured_cents: None,
                    instruction_identifier: Some(instr.id().to_owned()),
                    detail: format!("409 instruction-conflict: {reason}"),
                    recorded_at: now,
                };
                let _ = commit::attempt(3, || async {
                    let mut tx = self.store.begin().await?;
                    tx.record_escalations(std::slice::from_ref(&esc)).await?;
                    tx.commit().await
                })
                .await;
                self.provider.inquire(instr.id()).await
            }
            other => other,
        }
    }

    async fn settle_instruction(
        &self,
        order_number: &str,
        instr: &ProviderInstruction,
        reply: &ProviderReply,
        allow_reissue: bool,
    ) -> Result<(), CommitError> {
        let follow_ups = self
            .settle_instruction_collecting(order_number, instr, reply, allow_reissue)
            .await?;
        if !follow_ups.is_empty() {
            self.run_instructions(&follow_ups, false).await;
        }
        Ok(())
    }

    async fn settle_instruction_collecting(
        &self,
        order_number: &str,
        instr: &ProviderInstruction,
        reply: &ProviderReply,
        allow_reissue: bool,
    ) -> Result<Vec<ProviderInstruction>, CommitError> {
        let now = self.clock.now();
        let follow_ups = commit::attempt(3, || async {
            let mut tx = self.store.begin().await?;
            let Some(p) = tx.load_payment(order_number).await? else {
                tx.commit().await?;
                return Ok(Vec::new());
            };
            let prev_version = p.version;
            let dec = match (instr, &p.stage) {
                (ProviderInstruction::Authorize { .. }, PaymentStage::AwaitingReply { .. }) => {
                    payment::settle_attempt_reply(&p, reply, now, self.clock_skew_margin_seconds)
                }
                (ProviderInstruction::Void { .. }, PaymentStage::Voiding { .. }) => {
                    payment::settle_void_reply(&p, reply, now)
                }
                (
                    ProviderInstruction::Capture { .. } | ProviderInstruction::Void { .. },
                    PaymentStage::Capturing { .. },
                ) => payment::settle_capture_reply(&p, reply, now),
                (
                    ProviderInstruction::PayOut {
                        refund_reference, ..
                    },
                    PaymentStage::Captured { .. },
                ) => payment::settle_refund_reply(&p, refund_reference, reply, now),
                _ => payment::Decision {
                    payment: p,
                    events: Vec::new(),
                    instructions: Vec::new(),
                    escalations: Vec::new(),
                },
            };
            if dec.payment.version != prev_version {
                tx.update_payment(&dec.payment, prev_version).await?;
            }
            if !dec.escalations.is_empty() {
                tx.record_escalations(&dec.escalations).await?;
            }
            if !dec.events.is_empty() {
                tx.append_events(&dec.events, now).await?;
            }
            tx.commit().await?;
            Ok(dec.instructions)
        })
        .await?;

        match (reply, allow_reissue) {
            // Re-issue PUT once in the same scheduler pass on GET 404; never recurse if PUT itself gets 404.
            (ProviderReply::NotFound, true) => Ok(follow_ups),
            (ProviderReply::NotFound, false) => Ok(Vec::new()),
            _ => Ok(follow_ups),
        }
    }

    async fn apply_decision_in_tx<F>(
        &self,
        tx: &mut S::Tx,
        order_number: &str,
        now: chrono::DateTime<chrono::Utc>,
        decide: F,
    ) -> Result<Vec<ProviderInstruction>, CommitError>
    where
        F: FnOnce(&Payment) -> payment::Decision,
    {
        let Some(p) = tx.load_payment(order_number).await? else {
            return Ok(Vec::new());
        };
        let prev_version = p.version;
        let dec = decide(&p);
        if dec.payment.version != prev_version {
            tx.update_payment(&dec.payment, prev_version).await?;
        }
        if !dec.escalations.is_empty() {
            tx.record_escalations(&dec.escalations).await?;
        }
        if !dec.events.is_empty() {
            tx.append_events(&dec.events, now).await?;
        }
        Ok(dec.instructions)
    }
}

fn status_for_summary(summary: &AttemptSummary) -> u16 {
    if summary.attempt_status == "processing" {
        202
    } else {
        201
    }
}
