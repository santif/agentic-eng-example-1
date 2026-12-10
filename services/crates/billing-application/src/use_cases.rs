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
                (
                    ProviderInstruction::Authorize { id, .. },
                    PaymentStage::AwaitingReply { attempt_id, .. },
                ) if id == attempt_id => {
                    payment::settle_attempt_reply(&p, reply, now, self.clock_skew_margin_seconds)
                }
                (
                    ProviderInstruction::Void { id, .. },
                    PaymentStage::Voiding { instruction_id },
                ) if id == instruction_id => payment::settle_void_reply(&p, reply, now),
                (
                    ProviderInstruction::Capture { id, .. } | ProviderInstruction::Void { id, .. },
                    PaymentStage::Capturing { instruction_id, .. },
                ) if id == instruction_id => payment::settle_capture_reply(&p, reply, now),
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

#[cfg(test)]
mod tests {
    use std::collections::{BTreeMap, BTreeSet};
    use std::sync::{Arc, Mutex};

    use async_trait::async_trait;
    use billing_domain::payment::{BillingEvent, Escalation};
    use chrono::{DateTime, Utc};
    use clock::ManualClock;
    use tokio::sync::Notify;

    use super::*;
    use crate::ports::RequestRecord;

    #[derive(Default)]
    struct MemBillingState {
        payments: BTreeMap<String, Payment>,
        requests: BTreeMap<(String, String), RequestRecord>,
        handled_events: BTreeSet<String>,
        escalations: Vec<Escalation>,
        events: Vec<BillingEvent>,
    }

    #[derive(Clone, Default)]
    struct MemBillingStore(Arc<Mutex<MemBillingState>>);

    struct MemBillingTx {
        store: MemBillingStore,
        staged: MemBillingState,
    }

    #[async_trait]
    impl BillingStore for MemBillingStore {
        type Tx = MemBillingTx;

        async fn begin(&self) -> Result<Self::Tx, CommitError> {
            let g = self.0.lock().unwrap();
            let staged = MemBillingState {
                payments: g.payments.clone(),
                requests: g.requests.clone(),
                handled_events: g.handled_events.clone(),
                escalations: g.escalations.clone(),
                events: g.events.clone(),
            };
            Ok(MemBillingTx {
                store: self.clone(),
                staged,
            })
        }

        async fn read_payment(&self, order_number: &str) -> Result<Option<Payment>, CommitError> {
            Ok(self.0.lock().unwrap().payments.get(order_number).cloned())
        }

        async fn list_unsettled_order_numbers(&self) -> Result<Vec<String>, CommitError> {
            Ok(self
                .0
                .lock()
                .unwrap()
                .payments
                .values()
                .filter(|p| p.is_unsettled())
                .map(|p| p.order_number.clone())
                .collect())
        }

        async fn list_open_due_for_lapse(
            &self,
            now: DateTime<Utc>,
        ) -> Result<Vec<String>, CommitError> {
            Ok(self
                .0
                .lock()
                .unwrap()
                .payments
                .values()
                .filter(|p| matches!(p.stage, PaymentStage::Open) && p.order_cut_off <= now)
                .map(|p| p.order_number.clone())
                .collect())
        }
    }

    #[async_trait]
    impl BillingTx for MemBillingTx {
        async fn lookup_request(
            &mut self,
            requester: &str,
            request_id: &str,
        ) -> Result<Option<RequestRecord>, CommitError> {
            Ok(self
                .staged
                .requests
                .get(&(requester.to_owned(), request_id.to_owned()))
                .cloned())
        }

        async fn record_request(
            &mut self,
            requester: &str,
            request_id: &str,
            kind: &str,
            fingerprint: &str,
            subject: &str,
            outcome: &str,
            reference: Option<&str>,
            _recorded_at: DateTime<Utc>,
        ) -> Result<(), CommitError> {
            self.staged.requests.insert(
                (requester.to_owned(), request_id.to_owned()),
                RequestRecord {
                    kind: kind.to_owned(),
                    fingerprint: fingerprint.to_owned(),
                    subject: subject.to_owned(),
                    outcome: outcome.to_owned(),
                    reference: reference.map(str::to_owned),
                },
            );
            Ok(())
        }

        async fn is_event_handled(&mut self, event_id: &str) -> Result<bool, CommitError> {
            Ok(self.staged.handled_events.contains(event_id))
        }

        async fn mark_event_handled(
            &mut self,
            event_id: &str,
            _handled_at: DateTime<Utc>,
        ) -> Result<(), CommitError> {
            self.staged.handled_events.insert(event_id.to_owned());
            Ok(())
        }

        async fn load_payment(
            &mut self,
            order_number: &str,
        ) -> Result<Option<Payment>, CommitError> {
            Ok(self.staged.payments.get(order_number).cloned())
        }

        async fn insert_payment(&mut self, payment: &Payment) -> Result<(), CommitError> {
            self.staged
                .payments
                .insert(payment.order_number.clone(), payment.clone());
            Ok(())
        }

        async fn update_payment(
            &mut self,
            payment: &Payment,
            expected_version: i32,
        ) -> Result<(), CommitError> {
            let cur = self.staged.payments.get(&payment.order_number);
            if cur.map(|p| p.version) != Some(expected_version) {
                return Err(CommitError::Conflict);
            }
            self.staged
                .payments
                .insert(payment.order_number.clone(), payment.clone());
            Ok(())
        }

        async fn record_escalations(
            &mut self,
            escalations: &[Escalation],
        ) -> Result<(), CommitError> {
            self.staged.escalations.extend(escalations.iter().cloned());
            Ok(())
        }

        async fn append_events(
            &mut self,
            events: &[BillingEvent],
            _recorded_at: DateTime<Utc>,
        ) -> Result<(), CommitError> {
            self.staged.events.extend(events.iter().cloned());
            Ok(())
        }

        async fn commit(self) -> Result<(), CommitError> {
            let mut g = self.store.0.lock().unwrap();
            *g = self.staged;
            Ok(())
        }
    }

    struct DelayedAtt1Provider {
        att1_entered: Arc<Notify>,
        att1_release: Arc<Notify>,
    }

    #[async_trait]
    impl PaymentProviderPort for DelayedAtt1Provider {
        async fn instruct(&self, instruction: &ProviderInstruction) -> ProviderReply {
            match instruction.id() {
                "ATT-O-1001-1" => {
                    self.att1_entered.notify_one();
                    self.att1_release.notified().await;
                    ProviderReply::Declined("delayed network decline".to_owned())
                }
                "ATT-O-1001-2" => ProviderReply::Pending,
                _ => ProviderReply::Accepted,
            }
        }

        async fn inquire(&self, instruction_id: &str) -> ProviderReply {
            match instruction_id {
                "ATT-O-1001-1" => ProviderReply::NotFound,
                _ => ProviderReply::Pending,
            }
        }
    }

    #[tokio::test]
    async fn late_decline_for_att1_does_not_overwrite_pending_att2() {
        let t0 = clock::parse_rfc3339_utc("2026-03-02T10:15:00Z").unwrap();
        let cut_off = clock::parse_rfc3339_utc("2026-03-03T20:00:00Z").unwrap();
        let clk = ManualClock::new(t0);
        let store = MemBillingStore::default();
        let att1_entered = Arc::new(Notify::new());
        let att1_release = Arc::new(Notify::new());
        let provider = DelayedAtt1Provider {
            att1_entered: Arc::clone(&att1_entered),
            att1_release: Arc::clone(&att1_release),
        };
        let svc = Arc::new(BillingService::new(
            store.clone(),
            provider,
            clk.clone(),
            60,
            10,
        ));

        // Open payment via OrderPlaced
        svc.handle_event(IncomingEvent::OrderPlaced {
            event_id: "evt-1".to_owned(),
            order_number: "O-1001".to_owned(),
            customer_id: "CUST-1".to_owned(),
            maximum_total_cents: 2491,
            order_cut_off: cut_off,
        })
        .await
        .unwrap();

        // Start ATT-1 in background; its PUT pauses after committing AwaitingReply(ATT-O-1001-1)
        let svc_att1 = Arc::clone(&svc);
        let att1_handle = tokio::spawn(async move {
            svc_att1
                .pay_for_order("CUST-1", "PAY-1", "O-1001", "pm-1")
                .await
        });
        att1_entered.notified().await;

        // Advance past valid_until (60s) + clock_skew (10s) = 70s; scheduler closes ATT-1 as declined on 404
        clk.advance_seconds(75);
        svc.run_scheduled_tasks().await.unwrap();
        let p_after_sched = store.read_payment("O-1001").await.unwrap().unwrap();
        assert_eq!(p_after_sched.stage, PaymentStage::Open);

        // Customer starts ATT-2 -> provider returns 202 Pending -> stage is AwaitingReply(ATT-O-1001-2)
        let (status2, summary2) = svc
            .pay_for_order("CUST-1", "PAY-2", "O-1001", "pm-2")
            .await
            .unwrap();
        assert_eq!(status2, 202);
        assert_eq!(summary2.attempt_status, "processing");

        // Now release the delayed Declined reply from ATT-1's PUT!
        att1_release.notify_one();
        let _ = att1_handle.await.unwrap();

        // ATT-2 MUST STILL be AwaitingReply (pending / processing)!
        let p_final = store.read_payment("O-1001").await.unwrap().unwrap();
        assert_eq!(
            p_final.stage,
            PaymentStage::AwaitingReply {
                attempt_id: "ATT-O-1001-2".to_owned(),
                cancellation_pending: false,
            }
        );
        assert_eq!(
            p_final.summary_for_attempt("ATT-O-1001-2").attempt_status,
            "processing"
        );
    }
}
