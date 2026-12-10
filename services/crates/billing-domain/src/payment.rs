//! Billing payment aggregate, stage-typed state machine, and pure decision functions.
//! @implements BR-BIL-001, BR-BIL-002, BR-BIL-003, BR-BIL-004, BR-BIL-005, BR-BIL-006, BR-BIL-007, BR-BIL-008, BR-GEN-002, UC-002, UC-004, BIL-R001, BIL-R002, BIL-R003, BIL-R004, ADR-0007

use chrono::{DateTime, Duration, Utc};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AttemptOutcome {
    AwaitingReply,
    Authorized(DateTime<Utc>),
    Declined {
        reason: String,
        declined_at: DateTime<Utc>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PaymentAttempt {
    pub position: i32,
    pub identifier: String,
    pub payment_method: String,
    pub amount_cents: i64,
    pub initiated_at: DateTime<Utc>,
    pub valid_until: DateTime<Utc>,
    pub outcome: AttemptOutcome,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefundState {
    Pending,
    Paid,
    Failed,
}

impl RefundState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Paid => "paid",
            Self::Failed => "failed",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BillingRefund {
    pub reference: String,
    pub amount_cents: i64,
    pub state: RefundState,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HeldRefund {
    pub reference: String,
    pub amount_cents: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PaymentStage {
    Open,
    AwaitingReply {
        attempt_id: String,
        cancellation_pending: bool,
    },
    Authorized,
    Capturing {
        final_total_cents: i64,
        instruction_id: String,
        held_refunds: Vec<HeldRefund>,
    },
    CaptureFailed {
        final_total_cents: i64,
        instruction_id: String,
        held_refunds: Vec<HeldRefund>,
    },
    Voiding {
        instruction_id: String,
    },
    VoidFailed {
        instruction_id: String,
    },
    Captured {
        captured_cents: i64,
        released_cents: i64,
        refunds: Vec<BillingRefund>,
    },
    Lapsed,
    Closed,
    Voided {
        released_cents: i64,
    },
}

impl PaymentStage {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::AwaitingReply { .. } => "awaiting-reply",
            Self::Authorized => "authorized",
            Self::Capturing { .. } => "capturing",
            Self::CaptureFailed { .. } => "capture-failed",
            Self::Voiding { .. } => "voiding",
            Self::VoidFailed { .. } => "void-failed",
            Self::Captured { .. } => "captured",
            Self::Lapsed => "lapsed",
            Self::Closed => "closed",
            Self::Voided { .. } => "voided",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Payment {
    pub order_number: String,
    pub version: i32,
    pub customer_id: String,
    pub maximum_total_cents: i64,
    pub order_cut_off: DateTime<Utc>,
    pub stage: PaymentStage,
    pub attempts: Vec<PaymentAttempt>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EscalationKind {
    CancelledAfterCapture,
    CaptureAboveAuthorization,
    RefundAboveCapture,
    RefundOnUncapturedPayment,
    ProviderInstructionFailed,
    ProviderInstructionConflict,
}

impl EscalationKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::CancelledAfterCapture => "cancelled-after-capture",
            Self::CaptureAboveAuthorization => "capture-above-authorization",
            Self::RefundAboveCapture => "refund-above-capture",
            Self::RefundOnUncapturedPayment => "refund-on-uncaptured-payment",
            Self::ProviderInstructionFailed => "provider-instruction-failed",
            Self::ProviderInstructionConflict => "provider-instruction-conflict",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Escalation {
    pub kind: EscalationKind,
    pub order_number: String,
    pub final_total_cents: Option<i64>,
    pub authorized_cents: Option<i64>,
    pub refund_reference: Option<String>,
    pub refund_cents: Option<i64>,
    pub captured_cents: Option<i64>,
    pub instruction_identifier: Option<String>,
    pub detail: String,
    pub recorded_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProviderInstruction {
    Authorize {
        id: String,
        order_number: String,
        payment_method: String,
        amount_cents: i64,
        valid_until: DateTime<Utc>,
    },
    Capture {
        id: String,
        order_number: String,
        amount_cents: i64,
    },
    Void {
        id: String,
        order_number: String,
    },
    PayOut {
        id: String,
        order_number: String,
        refund_reference: String,
        amount_cents: i64,
    },
}

impl ProviderInstruction {
    pub fn id(&self) -> &str {
        match self {
            Self::Authorize { id, .. }
            | Self::Capture { id, .. }
            | Self::Void { id, .. }
            | Self::PayOut { id, .. } => id,
        }
    }

    pub fn order_number(&self) -> &str {
        match self {
            Self::Authorize { order_number, .. }
            | Self::Capture { order_number, .. }
            | Self::Void { order_number, .. }
            | Self::PayOut { order_number, .. } => order_number,
        }
    }

    pub fn refund_reference(&self) -> Option<&str> {
        match self {
            Self::PayOut {
                refund_reference, ..
            } => Some(refund_reference),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProviderReply {
    Accepted,
    Declined(String),
    Pending,
    Unavailable(String),
    NotFound,
    PermanentError { status: u16, reason: String },
    Conflict(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BillingEvent {
    PaymentAuthorized {
        order_number: String,
        authorized_amount_cents: i64,
        occurred_at: DateTime<Utc>,
    },
    PaymentDeclined {
        order_number: String,
        decline_reason: String,
        occurred_at: DateTime<Utc>,
    },
    PaymentLapsed {
        order_number: String,
        occurred_at: DateTime<Utc>,
    },
    PaymentCaptured {
        order_number: String,
        captured_amount_cents: i64,
        released_amount_cents: i64,
        occurred_at: DateTime<Utc>,
    },
    PaymentVoided {
        order_number: String,
        released_amount_cents: i64,
        occurred_at: DateTime<Utc>,
    },
    PaymentRefunded {
        order_number: String,
        refund_reference: String,
        amount_cents: i64,
        cumulative_refunded_cents: i64,
        occurred_at: DateTime<Utc>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AttemptRefusal {
    PaymentMethodBlank,
    PaymentPending,
    PaymentClosedToAttempts(&'static str),
    EarlierAttemptAwaitingReply,
    OrderCutOffReached(DateTime<Utc>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttemptSummary {
    pub order_number: String,
    pub attempt_status: String,
    pub authorized_cents: Option<i64>,
    pub decline_reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Decision {
    pub payment: Payment,
    pub events: Vec<BillingEvent>,
    pub escalations: Vec<Escalation>,
    pub instructions: Vec<ProviderInstruction>,
}

impl Decision {
    fn no_op(payment: Payment) -> Self {
        Self {
            payment,
            events: Vec::new(),
            escalations: Vec::new(),
            instructions: Vec::new(),
        }
    }
}

impl Payment {
    pub fn is_unsettled(&self) -> bool {
        match &self.stage {
            PaymentStage::AwaitingReply { .. }
            | PaymentStage::Capturing { .. }
            | PaymentStage::Voiding { .. } => true,
            PaymentStage::Captured { refunds, .. } => {
                refunds.iter().any(|r| r.state == RefundState::Pending)
            }
            PaymentStage::Open
            | PaymentStage::Authorized
            | PaymentStage::CaptureFailed { .. }
            | PaymentStage::VoidFailed { .. }
            | PaymentStage::Lapsed
            | PaymentStage::Closed
            | PaymentStage::Voided { .. } => false,
        }
    }

    pub fn find_attempt(&self, attempt_id: &str) -> Option<&PaymentAttempt> {
        self.attempts.iter().find(|a| a.identifier == attempt_id)
    }

    pub fn summary_for_attempt(&self, attempt_id: &str) -> AttemptSummary {
        match self.find_attempt(attempt_id) {
            Some(a) => match &a.outcome {
                AttemptOutcome::Authorized(_) => AttemptSummary {
                    order_number: self.order_number.clone(),
                    attempt_status: "authorized".to_owned(),
                    authorized_cents: Some(a.amount_cents),
                    decline_reason: None,
                },
                AttemptOutcome::Declined { reason, .. } => AttemptSummary {
                    order_number: self.order_number.clone(),
                    attempt_status: "declined".to_owned(),
                    authorized_cents: None,
                    decline_reason: Some(reason.clone()),
                },
                AttemptOutcome::AwaitingReply => AttemptSummary {
                    order_number: self.order_number.clone(),
                    attempt_status: "processing".to_owned(),
                    authorized_cents: None,
                    decline_reason: None,
                },
            },
            None => AttemptSummary {
                order_number: self.order_number.clone(),
                attempt_status: "processing".to_owned(),
                authorized_cents: None,
                decline_reason: None,
            },
        }
    }
}

/// BIL-R001 Open payment on Order Placed.
pub fn open_payment(
    order_number: String,
    customer_id: String,
    maximum_total_cents: i64,
    order_cut_off: DateTime<Utc>,
) -> Payment {
    Payment {
        order_number,
        version: 1,
        customer_id,
        maximum_total_cents,
        order_cut_off,
        stage: PaymentStage::Open,
        attempts: Vec::new(),
    }
}

/// UC-002 Initiate a new payment attempt (BR-BIL-001, BR-BIL-002, BR-GEN-002, ADR-0007).
pub fn initiate_attempt(
    payment_opt: Option<&Payment>,
    customer_id: &str,
    payment_method: &str,
    now: DateTime<Utc>,
    ttl_seconds: i64,
) -> Result<(Payment, ProviderInstruction), AttemptRefusal> {
    if payment_method.trim().is_empty() {
        return Err(AttemptRefusal::PaymentMethodBlank);
    }
    let payment = payment_opt.ok_or(AttemptRefusal::PaymentPending)?;
    if payment.customer_id != customer_id {
        return Err(AttemptRefusal::PaymentPending);
    }
    match &payment.stage {
        PaymentStage::AwaitingReply { .. } => Err(AttemptRefusal::EarlierAttemptAwaitingReply),
        PaymentStage::Open => {
            if now >= payment.order_cut_off {
                return Err(AttemptRefusal::OrderCutOffReached(payment.order_cut_off));
            }
            let pos = (payment.attempts.len() as i32) + 1;
            let id = format!("ATT-{}-{pos}", payment.order_number);
            let valid_until = (now + Duration::seconds(ttl_seconds)).min(payment.order_cut_off);
            let attempt = PaymentAttempt {
                position: pos,
                identifier: id.clone(),
                payment_method: payment_method.to_owned(),
                amount_cents: payment.maximum_total_cents,
                initiated_at: now,
                valid_until,
                outcome: AttemptOutcome::AwaitingReply,
            };
            let mut updated = payment.clone();
            updated.version += 1;
            updated.stage = PaymentStage::AwaitingReply {
                attempt_id: id.clone(),
                cancellation_pending: false,
            };
            updated.attempts.push(attempt);
            let instr = ProviderInstruction::Authorize {
                id,
                order_number: updated.order_number.clone(),
                payment_method: payment_method.to_owned(),
                amount_cents: updated.maximum_total_cents,
                valid_until,
            };
            Ok((updated, instr))
        }
        other => Err(AttemptRefusal::PaymentClosedToAttempts(other.as_str())),
    }
}

/// Settles an authorization attempt reply from initial PUT or reconciliation GET (ADR-0007).
pub fn settle_attempt_reply(
    payment: &Payment,
    reply: &ProviderReply,
    now: DateTime<Utc>,
    clock_skew_margin_seconds: i64,
) -> Decision {
    let PaymentStage::AwaitingReply {
        ref attempt_id,
        cancellation_pending,
    } = payment.stage
    else {
        return Decision::no_op(payment.clone());
    };
    let attempt_id = attempt_id.clone();

    match reply {
        ProviderReply::Accepted => {
            let mut updated = payment.clone();
            updated.version += 1;
            update_attempt(
                &mut updated.attempts,
                &attempt_id,
                AttemptOutcome::Authorized(now),
            );
            let auth_evt = BillingEvent::PaymentAuthorized {
                order_number: updated.order_number.clone(),
                authorized_amount_cents: updated.maximum_total_cents,
                occurred_at: now,
            };
            if cancellation_pending {
                let void_id = format!("VOID-{}", updated.order_number);
                updated.stage = PaymentStage::Voiding {
                    instruction_id: void_id.clone(),
                };
                Decision {
                    instructions: vec![ProviderInstruction::Void {
                        id: void_id,
                        order_number: updated.order_number.clone(),
                    }],
                    payment: updated,
                    events: vec![auth_evt],
                    escalations: Vec::new(),
                }
            } else {
                updated.stage = PaymentStage::Authorized;
                Decision {
                    payment: updated,
                    events: vec![auth_evt],
                    escalations: Vec::new(),
                    instructions: Vec::new(),
                }
            }
        }
        ProviderReply::Declined(reason) => close_attempt_as_declined(
            payment,
            &attempt_id,
            cancellation_pending,
            reason,
            now,
            Vec::new(),
        ),
        ProviderReply::PermanentError { status, reason } => {
            let esc = Escalation {
                kind: EscalationKind::ProviderInstructionFailed,
                order_number: payment.order_number.clone(),
                final_total_cents: None,
                authorized_cents: None,
                refund_reference: None,
                refund_cents: None,
                captured_cents: None,
                instruction_identifier: Some(attempt_id.clone()),
                detail: format!("authorize rejected HTTP {status}: {reason}"),
                recorded_at: now,
            };
            close_attempt_as_declined(
                payment,
                &attempt_id,
                cancellation_pending,
                reason,
                now,
                vec![esc],
            )
        }
        ProviderReply::NotFound => {
            let Some(attempt) = payment.find_attempt(&attempt_id) else {
                return Decision::no_op(payment.clone());
            };
            let safe_expiry = attempt.valid_until + Duration::seconds(clock_skew_margin_seconds);
            if now >= safe_expiry {
                close_attempt_as_declined(
                    payment,
                    &attempt_id,
                    cancellation_pending,
                    "provider unavailable",
                    now,
                    Vec::new(),
                )
            } else if !cancellation_pending && now < attempt.valid_until {
                Decision {
                    payment: payment.clone(),
                    events: Vec::new(),
                    escalations: Vec::new(),
                    instructions: vec![ProviderInstruction::Authorize {
                        id: attempt.identifier.clone(),
                        order_number: payment.order_number.clone(),
                        payment_method: attempt.payment_method.clone(),
                        amount_cents: attempt.amount_cents,
                        valid_until: attempt.valid_until,
                    }],
                }
            } else {
                Decision::no_op(payment.clone())
            }
        }
        ProviderReply::Pending | ProviderReply::Unavailable(_) | ProviderReply::Conflict(_) => {
            Decision::no_op(payment.clone())
        }
    }
}

fn close_attempt_as_declined(
    payment: &Payment,
    attempt_id: &str,
    cancellation_pending: bool,
    reason: &str,
    now: DateTime<Utc>,
    escalations: Vec<Escalation>,
) -> Decision {
    let mut updated = payment.clone();
    updated.version += 1;
    update_attempt(
        &mut updated.attempts,
        attempt_id,
        AttemptOutcome::Declined {
            reason: reason.to_owned(),
            declined_at: now,
        },
    );
    if cancellation_pending {
        updated.stage = PaymentStage::Closed;
        Decision {
            payment: updated,
            events: Vec::new(),
            escalations,
            instructions: Vec::new(),
        }
    } else {
        let decl_evt = BillingEvent::PaymentDeclined {
            order_number: updated.order_number.clone(),
            decline_reason: reason.to_owned(),
            occurred_at: now,
        };
        if now >= updated.order_cut_off {
            updated.stage = PaymentStage::Lapsed;
            let lapse_evt = BillingEvent::PaymentLapsed {
                order_number: updated.order_number.clone(),
                occurred_at: now,
            };
            Decision {
                payment: updated,
                events: vec![decl_evt, lapse_evt],
                escalations,
                instructions: Vec::new(),
            }
        } else {
            updated.stage = PaymentStage::Open;
            Decision {
                payment: updated,
                events: vec![decl_evt],
                escalations,
                instructions: Vec::new(),
            }
        }
    }
}

/// UC-004 Lapse an open payment at or after order cut-off (BR-BIL-003).
pub fn lapse(payment: &Payment, now: DateTime<Utc>) -> Decision {
    if payment.stage == PaymentStage::Open && now >= payment.order_cut_off {
        let mut updated = payment.clone();
        updated.version += 1;
        updated.stage = PaymentStage::Lapsed;
        let evt = BillingEvent::PaymentLapsed {
            order_number: updated.order_number.clone(),
            occurred_at: now,
        };
        Decision {
            payment: updated,
            events: vec![evt],
            escalations: Vec::new(),
            instructions: Vec::new(),
        }
    } else {
        Decision::no_op(payment.clone())
    }
}

/// BIL-R002 Handle Order Cancelled (BR-BIL-006, ADR-0007).
pub fn handle_order_cancelled(payment: &Payment, now: DateTime<Utc>) -> Decision {
    match &payment.stage {
        PaymentStage::Open => {
            let mut updated = payment.clone();
            updated.version += 1;
            updated.stage = PaymentStage::Closed;
            Decision::no_op(updated)
        }
        PaymentStage::AwaitingReply {
            attempt_id,
            cancellation_pending: false,
        } => {
            let mut updated = payment.clone();
            updated.version += 1;
            updated.stage = PaymentStage::AwaitingReply {
                attempt_id: attempt_id.clone(),
                cancellation_pending: true,
            };
            Decision::no_op(updated)
        }
        PaymentStage::Authorized => {
            let void_id = format!("VOID-{}", payment.order_number);
            let mut updated = payment.clone();
            updated.version += 1;
            updated.stage = PaymentStage::Voiding {
                instruction_id: void_id.clone(),
            };
            Decision {
                instructions: vec![ProviderInstruction::Void {
                    id: void_id,
                    order_number: updated.order_number.clone(),
                }],
                payment: updated,
                events: Vec::new(),
                escalations: Vec::new(),
            }
        }
        PaymentStage::Capturing { .. }
        | PaymentStage::CaptureFailed { .. }
        | PaymentStage::Captured { .. } => Decision {
            payment: payment.clone(),
            events: Vec::new(),
            escalations: vec![Escalation {
                kind: EscalationKind::CancelledAfterCapture,
                order_number: payment.order_number.clone(),
                final_total_cents: None,
                authorized_cents: Some(payment.maximum_total_cents),
                refund_reference: None,
                refund_cents: None,
                captured_cents: None,
                instruction_identifier: None,
                detail: format!(
                    "Order Cancelled received while payment stands in {}",
                    payment.stage.as_str()
                ),
                recorded_at: now,
            }],
            instructions: Vec::new(),
        },
        _ => Decision::no_op(payment.clone()),
    }
}

/// Settles a void instruction reply (`VOID-<order>`).
pub fn settle_void_reply(payment: &Payment, reply: &ProviderReply, now: DateTime<Utc>) -> Decision {
    let PaymentStage::Voiding { ref instruction_id } = payment.stage else {
        return Decision::no_op(payment.clone());
    };
    let instruction_id = instruction_id.clone();

    match reply {
        ProviderReply::Accepted => {
            let mut updated = payment.clone();
            updated.version += 1;
            updated.stage = PaymentStage::Voided {
                released_cents: updated.maximum_total_cents,
            };
            let evt = BillingEvent::PaymentVoided {
                order_number: updated.order_number.clone(),
                released_amount_cents: updated.maximum_total_cents,
                occurred_at: now,
            };
            Decision {
                payment: updated,
                events: vec![evt],
                escalations: Vec::new(),
                instructions: Vec::new(),
            }
        }
        ProviderReply::Declined(reason) => fail_void(
            payment,
            &instruction_id,
            format!("void declined: {reason}"),
            now,
        ),
        ProviderReply::PermanentError { status, reason } => fail_void(
            payment,
            &instruction_id,
            format!("void rejected HTTP {status}: {reason}"),
            now,
        ),
        ProviderReply::NotFound => Decision {
            payment: payment.clone(),
            events: Vec::new(),
            escalations: Vec::new(),
            instructions: vec![ProviderInstruction::Void {
                id: instruction_id,
                order_number: payment.order_number.clone(),
            }],
        },
        ProviderReply::Pending | ProviderReply::Unavailable(_) | ProviderReply::Conflict(_) => {
            Decision::no_op(payment.clone())
        }
    }
}

fn fail_void(
    payment: &Payment,
    instruction_id: &str,
    detail: String,
    now: DateTime<Utc>,
) -> Decision {
    let mut updated = payment.clone();
    updated.version += 1;
    updated.stage = PaymentStage::VoidFailed {
        instruction_id: instruction_id.to_owned(),
    };
    Decision {
        payment: updated,
        events: Vec::new(),
        escalations: vec![Escalation {
            kind: EscalationKind::ProviderInstructionFailed,
            order_number: payment.order_number.clone(),
            final_total_cents: None,
            authorized_cents: Some(payment.maximum_total_cents),
            refund_reference: None,
            refund_cents: None,
            captured_cents: None,
            instruction_identifier: Some(instruction_id.to_owned()),
            detail,
            recorded_at: now,
        }],
        instructions: Vec::new(),
    }
}

/// BIL-R003 Initiate capture (or `VOID-<order>` when `final_total_cents == 0`).
pub fn start_capture(payment: &Payment, final_total_cents: i64, now: DateTime<Utc>) -> Decision {
    if payment.stage != PaymentStage::Authorized {
        return Decision::no_op(payment.clone());
    }
    if final_total_cents > payment.maximum_total_cents {
        return Decision {
            payment: payment.clone(),
            events: Vec::new(),
            escalations: vec![Escalation {
                kind: EscalationKind::CaptureAboveAuthorization,
                order_number: payment.order_number.clone(),
                final_total_cents: Some(final_total_cents),
                authorized_cents: Some(payment.maximum_total_cents),
                refund_reference: None,
                refund_cents: None,
                captured_cents: None,
                instruction_identifier: None,
                detail: format!(
                    "final_total_cents {final_total_cents} exceeds authorized {}",
                    payment.maximum_total_cents
                ),
                recorded_at: now,
            }],
            instructions: Vec::new(),
        };
    }

    let mut updated = payment.clone();
    updated.version += 1;
    if final_total_cents == 0 {
        let id = format!("VOID-{}", updated.order_number);
        updated.stage = PaymentStage::Capturing {
            final_total_cents: 0,
            instruction_id: id.clone(),
            held_refunds: Vec::new(),
        };
        Decision {
            instructions: vec![ProviderInstruction::Void {
                id,
                order_number: updated.order_number.clone(),
            }],
            payment: updated,
            events: Vec::new(),
            escalations: Vec::new(),
        }
    } else {
        let id = format!("CAP-{}", updated.order_number);
        updated.stage = PaymentStage::Capturing {
            final_total_cents,
            instruction_id: id.clone(),
            held_refunds: Vec::new(),
        };
        Decision {
            instructions: vec![ProviderInstruction::Capture {
                id,
                order_number: updated.order_number.clone(),
                amount_cents: final_total_cents,
            }],
            payment: updated,
            events: Vec::new(),
            escalations: Vec::new(),
        }
    }
}

/// Settles a capture (or 0.00 void) instruction reply.
pub fn settle_capture_reply(
    payment: &Payment,
    reply: &ProviderReply,
    now: DateTime<Utc>,
) -> Decision {
    let PaymentStage::Capturing {
        final_total_cents,
        ref instruction_id,
        ref held_refunds,
    } = payment.stage
    else {
        return Decision::no_op(payment.clone());
    };
    let instruction_id = instruction_id.clone();
    let held_refunds = held_refunds.clone();

    match reply {
        ProviderReply::Accepted => {
            let released = payment.maximum_total_cents - final_total_cents;
            let mut pending_refunds = Vec::new();
            let mut payout_instrs = Vec::new();
            let mut escs = Vec::new();
            let mut sum = 0_i64;
            for hr in held_refunds {
                if sum + hr.amount_cents <= final_total_cents {
                    sum += hr.amount_cents;
                    pending_refunds.push(BillingRefund {
                        reference: hr.reference.clone(),
                        amount_cents: hr.amount_cents,
                        state: RefundState::Pending,
                    });
                    payout_instrs.push(ProviderInstruction::PayOut {
                        id: hr.reference.clone(),
                        order_number: payment.order_number.clone(),
                        refund_reference: hr.reference,
                        amount_cents: hr.amount_cents,
                    });
                } else {
                    escs.push(Escalation {
                        kind: EscalationKind::RefundAboveCapture,
                        order_number: payment.order_number.clone(),
                        final_total_cents: None,
                        authorized_cents: None,
                        refund_reference: Some(hr.reference.clone()),
                        refund_cents: Some(hr.amount_cents),
                        captured_cents: Some(final_total_cents),
                        instruction_identifier: Some(hr.reference),
                        detail: "held refund exceeds captured amount".to_owned(),
                        recorded_at: now,
                    });
                }
            }
            let mut updated = payment.clone();
            updated.version += 1;
            updated.stage = PaymentStage::Captured {
                captured_cents: final_total_cents,
                released_cents: released,
                refunds: pending_refunds,
            };
            let evt = BillingEvent::PaymentCaptured {
                order_number: updated.order_number.clone(),
                captured_amount_cents: final_total_cents,
                released_amount_cents: released,
                occurred_at: now,
            };
            Decision {
                payment: updated,
                events: vec![evt],
                escalations: escs,
                instructions: payout_instrs,
            }
        }
        ProviderReply::Declined(reason) => fail_capture(
            payment,
            final_total_cents,
            instruction_id,
            held_refunds,
            format!("capture declined: {reason}"),
            now,
        ),
        ProviderReply::PermanentError { status, reason } => fail_capture(
            payment,
            final_total_cents,
            instruction_id,
            held_refunds,
            format!("capture rejected HTTP {status}: {reason}"),
            now,
        ),
        ProviderReply::NotFound => {
            let instr = if final_total_cents == 0 {
                ProviderInstruction::Void {
                    id: instruction_id,
                    order_number: payment.order_number.clone(),
                }
            } else {
                ProviderInstruction::Capture {
                    id: instruction_id,
                    order_number: payment.order_number.clone(),
                    amount_cents: final_total_cents,
                }
            };
            Decision {
                payment: payment.clone(),
                events: Vec::new(),
                escalations: Vec::new(),
                instructions: vec![instr],
            }
        }
        ProviderReply::Pending | ProviderReply::Unavailable(_) | ProviderReply::Conflict(_) => {
            Decision::no_op(payment.clone())
        }
    }
}

fn fail_capture(
    payment: &Payment,
    final_total_cents: i64,
    instruction_id: String,
    held_refunds: Vec<HeldRefund>,
    detail: String,
    now: DateTime<Utc>,
) -> Decision {
    let mut updated = payment.clone();
    updated.version += 1;
    updated.stage = PaymentStage::CaptureFailed {
        final_total_cents,
        instruction_id: instruction_id.clone(),
        held_refunds,
    };
    Decision {
        payment: updated,
        events: Vec::new(),
        escalations: vec![Escalation {
            kind: EscalationKind::ProviderInstructionFailed,
            order_number: payment.order_number.clone(),
            final_total_cents: Some(final_total_cents),
            authorized_cents: Some(payment.maximum_total_cents),
            refund_reference: None,
            refund_cents: None,
            captured_cents: None,
            instruction_identifier: Some(instruction_id),
            detail,
            recorded_at: now,
        }],
        instructions: Vec::new(),
    }
}

/// BIL-R004 Handle Refund Granted (strict top-to-bottom priorities 1..7, BR-BIL-007).
pub fn handle_refund_granted(
    payment: &Payment,
    refund_reference: &str,
    amount_cents: i64,
    now: DateTime<Utc>,
) -> Decision {
    match &payment.stage {
        PaymentStage::Captured {
            captured_cents,
            released_cents,
            refunds,
        } => {
            if refunds.iter().any(|r| r.reference == refund_reference) {
                return Decision::no_op(payment.clone());
            }
            let committed_sum: i64 = refunds
                .iter()
                .filter(|r| matches!(r.state, RefundState::Paid | RefundState::Pending))
                .map(|r| r.amount_cents)
                .sum();
            if committed_sum + amount_cents <= *captured_cents {
                let mut next_refunds = refunds.clone();
                next_refunds.push(BillingRefund {
                    reference: refund_reference.to_owned(),
                    amount_cents,
                    state: RefundState::Pending,
                });
                let mut updated = payment.clone();
                updated.version += 1;
                updated.stage = PaymentStage::Captured {
                    captured_cents: *captured_cents,
                    released_cents: *released_cents,
                    refunds: next_refunds,
                };
                Decision {
                    instructions: vec![ProviderInstruction::PayOut {
                        id: refund_reference.to_owned(),
                        order_number: updated.order_number.clone(),
                        refund_reference: refund_reference.to_owned(),
                        amount_cents,
                    }],
                    payment: updated,
                    events: Vec::new(),
                    escalations: Vec::new(),
                }
            } else {
                Decision {
                    payment: payment.clone(),
                    events: Vec::new(),
                    escalations: vec![Escalation {
                        kind: EscalationKind::RefundAboveCapture,
                        order_number: payment.order_number.clone(),
                        final_total_cents: None,
                        authorized_cents: None,
                        refund_reference: Some(refund_reference.to_owned()),
                        refund_cents: Some(amount_cents),
                        captured_cents: Some(*captured_cents),
                        instruction_identifier: Some(refund_reference.to_owned()),
                        detail: "refund exceeds captured balance".to_owned(),
                        recorded_at: now,
                    }],
                    instructions: Vec::new(),
                }
            }
        }
        PaymentStage::Capturing {
            final_total_cents,
            instruction_id,
            held_refunds,
        } => {
            if held_refunds.iter().any(|h| h.reference == refund_reference) {
                return Decision::no_op(payment.clone());
            }
            let mut next_held = held_refunds.clone();
            next_held.push(HeldRefund {
                reference: refund_reference.to_owned(),
                amount_cents,
            });
            let mut updated = payment.clone();
            updated.version += 1;
            updated.stage = PaymentStage::Capturing {
                final_total_cents: *final_total_cents,
                instruction_id: instruction_id.clone(),
                held_refunds: next_held,
            };
            Decision::no_op(updated)
        }
        other => Decision {
            payment: payment.clone(),
            events: Vec::new(),
            escalations: vec![Escalation {
                kind: EscalationKind::RefundOnUncapturedPayment,
                order_number: payment.order_number.clone(),
                final_total_cents: None,
                authorized_cents: None,
                refund_reference: Some(refund_reference.to_owned()),
                refund_cents: Some(amount_cents),
                captured_cents: None,
                instruction_identifier: None,
                detail: format!(
                    "Refund Granted received while payment stands in {}",
                    other.as_str()
                ),
                recorded_at: now,
            }],
            instructions: Vec::new(),
        },
    }
}

/// Settles a refund payout reply.
pub fn settle_refund_reply(
    payment: &Payment,
    refund_reference: &str,
    reply: &ProviderReply,
    now: DateTime<Utc>,
) -> Decision {
    let PaymentStage::Captured {
        captured_cents,
        released_cents,
        ref refunds,
    } = payment.stage
    else {
        return Decision::no_op(payment.clone());
    };
    let Some(target) = refunds
        .iter()
        .find(|r| r.reference == refund_reference && r.state == RefundState::Pending)
    else {
        return Decision::no_op(payment.clone());
    };
    let amount_cents = target.amount_cents;

    match reply {
        ProviderReply::Accepted => {
            let mut next_refunds = refunds.clone();
            for r in &mut next_refunds {
                if r.reference == refund_reference {
                    r.state = RefundState::Paid;
                }
            }
            let cumulative: i64 = next_refunds
                .iter()
                .filter(|r| r.state == RefundState::Paid)
                .map(|r| r.amount_cents)
                .sum();
            let mut updated = payment.clone();
            updated.version += 1;
            updated.stage = PaymentStage::Captured {
                captured_cents,
                released_cents,
                refunds: next_refunds,
            };
            let evt = BillingEvent::PaymentRefunded {
                order_number: updated.order_number.clone(),
                refund_reference: refund_reference.to_owned(),
                amount_cents,
                cumulative_refunded_cents: cumulative,
                occurred_at: now,
            };
            Decision {
                payment: updated,
                events: vec![evt],
                escalations: Vec::new(),
                instructions: Vec::new(),
            }
        }
        ProviderReply::Declined(reason) => fail_refund(
            payment,
            captured_cents,
            released_cents,
            refunds,
            refund_reference,
            amount_cents,
            format!("refund payout declined: {reason}"),
            now,
        ),
        ProviderReply::PermanentError { status, reason } => fail_refund(
            payment,
            captured_cents,
            released_cents,
            refunds,
            refund_reference,
            amount_cents,
            format!("refund payout rejected HTTP {status}: {reason}"),
            now,
        ),
        ProviderReply::NotFound => Decision {
            payment: payment.clone(),
            events: Vec::new(),
            escalations: Vec::new(),
            instructions: vec![ProviderInstruction::PayOut {
                id: refund_reference.to_owned(),
                order_number: payment.order_number.clone(),
                refund_reference: refund_reference.to_owned(),
                amount_cents,
            }],
        },
        ProviderReply::Pending | ProviderReply::Unavailable(_) | ProviderReply::Conflict(_) => {
            Decision::no_op(payment.clone())
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn fail_refund(
    payment: &Payment,
    captured_cents: i64,
    released_cents: i64,
    refunds: &[BillingRefund],
    refund_reference: &str,
    amount_cents: i64,
    detail: String,
    now: DateTime<Utc>,
) -> Decision {
    let mut next_refunds = refunds.to_vec();
    for r in &mut next_refunds {
        if r.reference == refund_reference {
            r.state = RefundState::Failed;
        }
    }
    let mut updated = payment.clone();
    updated.version += 1;
    updated.stage = PaymentStage::Captured {
        captured_cents,
        released_cents,
        refunds: next_refunds,
    };
    Decision {
        payment: updated,
        events: Vec::new(),
        escalations: vec![Escalation {
            kind: EscalationKind::ProviderInstructionFailed,
            order_number: payment.order_number.clone(),
            final_total_cents: None,
            authorized_cents: None,
            refund_reference: Some(refund_reference.to_owned()),
            refund_cents: Some(amount_cents),
            captured_cents: Some(captured_cents),
            instruction_identifier: Some(refund_reference.to_owned()),
            detail,
            recorded_at: now,
        }],
        instructions: Vec::new(),
    }
}

fn update_attempt(attempts: &mut [PaymentAttempt], id: &str, outcome: AttemptOutcome) {
    for a in attempts {
        if a.identifier == id {
            a.outcome = outcome.clone();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ts(s: &str) -> DateTime<Utc> {
        clock::parse_rfc3339_utc(s).unwrap()
    }

    #[test]
    fn valid_until_cap_404_expiry_zero_void_and_pending_refund_ceiling() {
        let cut_off = ts("2026-03-03T20:00:00Z");
        let p = open_payment("O-1001".to_owned(), "CUST-1".to_owned(), 2491, cut_off);

        // valid_until capped at cut_off
        let (awaiting, instr) =
            initiate_attempt(Some(&p), "CUST-1", "pm-1", ts("2026-03-03T19:59:30Z"), 60).unwrap();
        assert_eq!(
            instr,
            ProviderInstruction::Authorize {
                id: "ATT-O-1001-1".to_owned(),
                order_number: "O-1001".to_owned(),
                payment_method: "pm-1".to_owned(),
                amount_cents: 2491,
                valid_until: cut_off,
            }
        );

        // 404 after valid_until + skew closes immediately as declined & lapses since >= cut-off
        let dec_exp = settle_attempt_reply(
            &awaiting,
            &ProviderReply::NotFound,
            ts("2026-03-03T20:00:10Z"),
            10,
        );
        assert_eq!(dec_exp.payment.stage, PaymentStage::Lapsed);

        // Pending refunds counted against captured ceiling
        let (a2, _) =
            initiate_attempt(Some(&p), "CUST-1", "pm-2", ts("2026-03-02T10:15:00Z"), 60).unwrap();
        let auth = settle_attempt_reply(
            &a2,
            &ProviderReply::Accepted,
            ts("2026-03-02T10:15:01Z"),
            10,
        )
        .payment;
        let cap_start = start_capture(&auth, 2379, ts("2026-03-04T07:40:01Z"));
        let cap = settle_capture_reply(
            &cap_start.payment,
            &ProviderReply::Accepted,
            ts("2026-03-04T07:40:02Z"),
        )
        .payment;
        let r1 = handle_refund_granted(&cap, "REF-1", 1500, ts("2026-03-05T09:00:00Z"));
        let r2 = handle_refund_granted(&r1.payment, "REF-2", 879, ts("2026-03-05T09:01:00Z"));
        assert!(r2.escalations.is_empty());
        let r3 = handle_refund_granted(&r2.payment, "REF-3", 1, ts("2026-03-05T09:02:00Z"));
        assert_eq!(r3.escalations[0].kind, EscalationKind::RefundAboveCapture);
    }
}
