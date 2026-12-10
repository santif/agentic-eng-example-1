//! Normalized PostgreSQL store implementing `BillingStore` and `BillingTx` over `billing.*`.
//! @implements UC-002, UC-004, BIL-R001, BIL-R002, BIL-R003, BIL-R004, ADR-0005, ADR-0007

use async_trait::async_trait;
use billing_application::ports::{BillingStore, BillingTx, RequestRecord};
use billing_domain::payment::{
    AttemptOutcome, BillingEvent, BillingRefund, Escalation, HeldRefund, Payment, PaymentAttempt,
    PaymentStage, RefundState,
};
use chrono::{DateTime, Utc};
use pgkit::{StoreError, classify_sqlx_error};
use sqlx::postgres::Postgres;
use sqlx::{FromRow, PgPool, Transaction};
use uuid::Uuid;
use workflow::CommitError;

use crate::messaging::events_dto::encode_outgoing;

const SCHEMA: &str = "billing";

#[derive(Clone)]
pub struct PgBillingStore {
    pool: PgPool,
}

impl PgBillingStore {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    pub fn pool(&self) -> &PgPool {
        &self.pool
    }
}

pub struct PgBillingTx<'a> {
    tx: Transaction<'a, Postgres>,
}

fn map_store_err(err: StoreError) -> CommitError {
    match err {
        StoreError::Sql(sql_err) => classify_sqlx_error(&sql_err),
        other => CommitError::Unavailable(other.to_string()),
    }
}

#[async_trait]
impl BillingStore for PgBillingStore {
    type Tx = PgBillingTx<'static>;

    async fn begin(&self) -> Result<Self::Tx, CommitError> {
        let tx = self
            .pool
            .begin()
            .await
            .map_err(|e| classify_sqlx_error(&e))?;
        Ok(PgBillingTx { tx })
    }

    async fn read_payment(&self, order_number: &str) -> Result<Option<Payment>, CommitError> {
        let mut tx = self.begin().await?;
        let payment = tx.load_payment(order_number).await?;
        tx.commit().await?;
        Ok(payment)
    }

    async fn list_unsettled_order_numbers(&self) -> Result<Vec<String>, CommitError> {
        sqlx::query_scalar::<_, String>(
            "SELECT order_number FROM billing.payments WHERE unsettled = TRUE ORDER BY order_number ASC",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|e| classify_sqlx_error(&e))
    }

    async fn list_open_due_for_lapse(
        &self,
        now: DateTime<Utc>,
    ) -> Result<Vec<String>, CommitError> {
        sqlx::query_scalar::<_, String>(
            "SELECT order_number FROM billing.payments \
             WHERE stage = 'open' AND order_cut_off <= $1 \
             ORDER BY order_cut_off ASC, order_number ASC",
        )
        .bind(now)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| classify_sqlx_error(&e))
    }
}

#[derive(FromRow)]
struct PaymentRow {
    order_number: String,
    version: i32,
    stage: String,
    customer_id: String,
    maximum_total_cents: i64,
    order_cut_off: DateTime<Utc>,
    cancellation_pending: Option<bool>,
    final_total_cents: Option<i64>,
    captured_cents: Option<i64>,
}

#[derive(FromRow)]
struct AttemptRow {
    position: i32,
    identifier: String,
    payment_method: String,
    amount_cents: i64,
    initiated_at: DateTime<Utc>,
    valid_until: DateTime<Utc>,
    stage: String,
    authorized_at: Option<DateTime<Utc>>,
    decline_reason: Option<String>,
    declined_at: Option<DateTime<Utc>>,
}

#[derive(FromRow)]
struct RefundRow {
    reference: String,
    state: String,
    amount_cents: i64,
}

#[async_trait]
impl BillingTx for PgBillingTx<'static> {
    async fn lookup_request(
        &mut self,
        requester: &str,
        request_id: &str,
    ) -> Result<Option<RequestRecord>, CommitError> {
        let rec = pgkit::lookup_request(&mut self.tx, SCHEMA, requester, request_id)
            .await
            .map_err(map_store_err)?;
        Ok(rec.map(|r| RequestRecord {
            kind: r.kind,
            fingerprint: r.fingerprint,
            subject: r.subject,
            outcome: r.outcome,
            reference: r.reference,
        }))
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
        recorded_at: DateTime<Utc>,
    ) -> Result<(), CommitError> {
        pgkit::insert_request(
            &mut self.tx,
            SCHEMA,
            requester,
            request_id,
            kind,
            fingerprint,
            subject,
            outcome,
            reference,
            recorded_at,
        )
        .await
        .map_err(map_store_err)
    }

    async fn is_event_handled(&mut self, event_id: &str) -> Result<bool, CommitError> {
        pgkit::is_event_handled(&mut self.tx, SCHEMA, event_id)
            .await
            .map_err(map_store_err)
    }

    async fn mark_event_handled(
        &mut self,
        event_id: &str,
        handled_at: DateTime<Utc>,
    ) -> Result<(), CommitError> {
        pgkit::mark_event_handled(&mut self.tx, SCHEMA, event_id, handled_at)
            .await
            .map_err(map_store_err)
    }

    async fn load_payment(&mut self, order_number: &str) -> Result<Option<Payment>, CommitError> {
        let row = sqlx::query_as::<_, PaymentRow>(
            "SELECT order_number, version, stage, customer_id, maximum_total_cents, \
                    order_cut_off, cancellation_pending, final_total_cents, captured_cents \
             FROM billing.payments WHERE order_number = $1",
        )
        .bind(order_number)
        .fetch_optional(&mut *self.tx)
        .await
        .map_err(|e| classify_sqlx_error(&e))?;

        let Some(row) = row else {
            return Ok(None);
        };

        let attempt_rows = sqlx::query_as::<_, AttemptRow>(
            "SELECT position, identifier, payment_method, amount_cents, initiated_at, \
                    valid_until, stage, authorized_at, decline_reason, declined_at \
             FROM billing.payment_attempts WHERE order_number = $1 ORDER BY position ASC",
        )
        .bind(order_number)
        .fetch_all(&mut *self.tx)
        .await
        .map_err(|e| classify_sqlx_error(&e))?;

        let refund_rows = sqlx::query_as::<_, RefundRow>(
            "SELECT reference, state, amount_cents \
             FROM billing.refunds WHERE order_number = $1 ORDER BY position ASC",
        )
        .bind(order_number)
        .fetch_all(&mut *self.tx)
        .await
        .map_err(|e| classify_sqlx_error(&e))?;

        let payment = hydrate_payment(row, attempt_rows, refund_rows).map_err(map_store_err)?;
        Ok(Some(payment))
    }

    async fn insert_payment(&mut self, payment: &Payment) -> Result<(), CommitError> {
        let cols = extract_payment_columns(payment);
        sqlx::query(
            "INSERT INTO billing.payments ( \
                order_number, version, stage, customer_id, maximum_total_cents, order_cut_off, \
                cancellation_pending, final_total_cents, captured_cents, unsettled \
             ) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10)",
        )
        .bind(&payment.order_number)
        .bind(payment.version)
        .bind(payment.stage.as_str())
        .bind(&payment.customer_id)
        .bind(payment.maximum_total_cents)
        .bind(payment.order_cut_off)
        .bind(cols.cancellation_pending)
        .bind(cols.final_total_cents)
        .bind(cols.captured_cents)
        .bind(payment.is_unsettled())
        .execute(&mut *self.tx)
        .await
        .map_err(|e| classify_sqlx_error(&e))?;

        self.sync_attempts_and_refunds(payment).await
    }

    async fn update_payment(
        &mut self,
        payment: &Payment,
        expected_version: i32,
    ) -> Result<(), CommitError> {
        let cols = extract_payment_columns(payment);
        let res = sqlx::query(
            "UPDATE billing.payments SET \
                version = $1, stage = $2, cancellation_pending = $3, \
                final_total_cents = $4, captured_cents = $5, unsettled = $6 \
             WHERE order_number = $7 AND version = $8",
        )
        .bind(payment.version)
        .bind(payment.stage.as_str())
        .bind(cols.cancellation_pending)
        .bind(cols.final_total_cents)
        .bind(cols.captured_cents)
        .bind(payment.is_unsettled())
        .bind(&payment.order_number)
        .bind(expected_version)
        .execute(&mut *self.tx)
        .await
        .map_err(|e| classify_sqlx_error(&e))?;

        if res.rows_affected() == 0 {
            return Err(CommitError::Conflict);
        }

        self.sync_attempts_and_refunds(payment).await
    }

    async fn record_escalations(&mut self, escalations: &[Escalation]) -> Result<(), CommitError> {
        for esc in escalations {
            sqlx::query(
                "INSERT INTO billing.escalations ( \
                    kind, order_number, final_total_cents, authorized_cents, \
                    refund_reference, refund_cents, captured_cents, \
                    instruction_identifier, detail, recorded_at \
                 ) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10) \
                 ON CONFLICT DO NOTHING",
            )
            .bind(esc.kind.as_str())
            .bind(&esc.order_number)
            .bind(esc.final_total_cents)
            .bind(esc.authorized_cents)
            .bind(&esc.refund_reference)
            .bind(esc.refund_cents)
            .bind(esc.captured_cents)
            .bind(&esc.instruction_identifier)
            .bind(&esc.detail)
            .bind(esc.recorded_at)
            .execute(&mut *self.tx)
            .await
            .map_err(|e| classify_sqlx_error(&e))?;
        }
        Ok(())
    }

    async fn append_events(
        &mut self,
        events: &[BillingEvent],
        recorded_at: DateTime<Utc>,
    ) -> Result<(), CommitError> {
        for ev in events {
            let id = format!("evt-{}", Uuid::new_v4());
            let encoded = encode_outgoing(ev, id).map_err(CommitError::Unavailable)?;
            pgkit::append_outbox(
                &mut self.tx,
                SCHEMA,
                &encoded.id,
                encoded.topic,
                &encoded.key,
                &encoded.payload,
                recorded_at,
            )
            .await
            .map_err(map_store_err)?;
        }
        Ok(())
    }

    async fn commit(self) -> Result<(), CommitError> {
        self.tx.commit().await.map_err(|e| classify_sqlx_error(&e))
    }
}

impl PgBillingTx<'static> {
    async fn sync_attempts_and_refunds(&mut self, payment: &Payment) -> Result<(), CommitError> {
        for attempt in &payment.attempts {
            let (stage, authorized_at, decline_reason, declined_at) = match &attempt.outcome {
                AttemptOutcome::AwaitingReply => ("awaiting-reply", None, None, None),
                AttemptOutcome::Authorized(dt) => ("authorized", Some(*dt), None, None),
                AttemptOutcome::Declined {
                    reason,
                    declined_at,
                } => ("declined", None, Some(reason.as_str()), Some(*declined_at)),
            };
            sqlx::query(
                "INSERT INTO billing.payment_attempts ( \
                    order_number, position, identifier, payment_method, amount_cents, \
                    initiated_at, valid_until, stage, authorized_at, decline_reason, declined_at \
                 ) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11) \
                 ON CONFLICT (order_number, position) DO UPDATE SET \
                    stage = EXCLUDED.stage, \
                    authorized_at = EXCLUDED.authorized_at, \
                    decline_reason = EXCLUDED.decline_reason, \
                    declined_at = EXCLUDED.declined_at",
            )
            .bind(&payment.order_number)
            .bind(attempt.position)
            .bind(&attempt.identifier)
            .bind(&attempt.payment_method)
            .bind(attempt.amount_cents)
            .bind(attempt.initiated_at)
            .bind(attempt.valid_until)
            .bind(stage)
            .bind(authorized_at)
            .bind(decline_reason)
            .bind(declined_at)
            .execute(&mut *self.tx)
            .await
            .map_err(|e| classify_sqlx_error(&e))?;
        }

        sqlx::query("DELETE FROM billing.refunds WHERE order_number = $1")
            .bind(&payment.order_number)
            .execute(&mut *self.tx)
            .await
            .map_err(|e| classify_sqlx_error(&e))?;

        match &payment.stage {
            PaymentStage::Capturing { held_refunds, .. }
            | PaymentStage::CaptureFailed { held_refunds, .. } => {
                for (idx, h) in held_refunds.iter().enumerate() {
                    sqlx::query(
                        "INSERT INTO billing.refunds (order_number, reference, state, position, amount_cents) \
                         VALUES ($1, $2, 'held', $3, $4)",
                    )
                    .bind(&payment.order_number)
                    .bind(&h.reference)
                    .bind((idx + 1) as i32)
                    .bind(h.amount_cents)
                    .execute(&mut *self.tx)
                    .await
                    .map_err(|e| classify_sqlx_error(&e))?;
                }
            }
            PaymentStage::Captured { refunds, .. } => {
                for (idx, r) in refunds.iter().enumerate() {
                    sqlx::query(
                        "INSERT INTO billing.refunds (order_number, reference, state, position, amount_cents) \
                         VALUES ($1, $2, $3, $4, $5)",
                    )
                    .bind(&payment.order_number)
                    .bind(&r.reference)
                    .bind(r.state.as_str())
                    .bind((idx + 1) as i32)
                    .bind(r.amount_cents)
                    .execute(&mut *self.tx)
                    .await
                    .map_err(|e| classify_sqlx_error(&e))?;
                }
            }
            _ => {}
        }

        Ok(())
    }
}

struct PaymentColumns {
    cancellation_pending: Option<bool>,
    final_total_cents: Option<i64>,
    captured_cents: Option<i64>,
}

fn extract_payment_columns(payment: &Payment) -> PaymentColumns {
    match &payment.stage {
        PaymentStage::AwaitingReply {
            cancellation_pending,
            ..
        } => PaymentColumns {
            cancellation_pending: Some(*cancellation_pending),
            final_total_cents: None,
            captured_cents: None,
        },
        PaymentStage::Capturing {
            final_total_cents, ..
        }
        | PaymentStage::CaptureFailed {
            final_total_cents, ..
        } => PaymentColumns {
            cancellation_pending: None,
            final_total_cents: Some(*final_total_cents),
            captured_cents: None,
        },
        PaymentStage::Captured { captured_cents, .. } => PaymentColumns {
            cancellation_pending: None,
            final_total_cents: None,
            captured_cents: Some(*captured_cents),
        },
        _ => PaymentColumns {
            cancellation_pending: None,
            final_total_cents: None,
            captured_cents: None,
        },
    }
}

fn hydrate_payment(
    r: PaymentRow,
    attempt_rows: Vec<AttemptRow>,
    refund_rows: Vec<RefundRow>,
) -> Result<Payment, StoreError> {
    let mut attempts = Vec::with_capacity(attempt_rows.len());
    for a in attempt_rows {
        let outcome = match a.stage.as_str() {
            "awaiting-reply" => AttemptOutcome::AwaitingReply,
            "authorized" => AttemptOutcome::Authorized(req_field(
                a.authorized_at,
                "payment_attempts.authorized_at",
            )?),
            "declined" => AttemptOutcome::Declined {
                reason: req_field(a.decline_reason, "payment_attempts.decline_reason")?,
                declined_at: req_field(a.declined_at, "payment_attempts.declined_at")?,
            },
            other => {
                return Err(StoreError::CorruptRow {
                    field: "payment_attempts.stage",
                    detail: other.to_owned(),
                });
            }
        };
        attempts.push(PaymentAttempt {
            position: a.position,
            identifier: a.identifier,
            payment_method: a.payment_method,
            amount_cents: a.amount_cents,
            initiated_at: a.initiated_at,
            valid_until: a.valid_until,
            outcome,
        });
    }

    let stage = match r.stage.as_str() {
        "open" => PaymentStage::Open,
        "awaiting-reply" => {
            let cancellation_pending =
                req_field(r.cancellation_pending, "payments.cancellation_pending")?;
            let attempt_id = attempts
                .iter()
                .find(|a| matches!(a.outcome, AttemptOutcome::AwaitingReply))
                .map(|a| a.identifier.clone())
                .ok_or_else(|| StoreError::CorruptRow {
                    field: "payment_attempts.stage",
                    detail: format!("no awaiting-reply attempt for {}", r.order_number),
                })?;
            PaymentStage::AwaitingReply {
                attempt_id,
                cancellation_pending,
            }
        }
        "authorized" => PaymentStage::Authorized,
        "capturing" | "capture-failed" => {
            let final_total_cents = req_field(r.final_total_cents, "payments.final_total_cents")?;
            let instruction_id = if final_total_cents == 0 {
                format!("VOID-{}", r.order_number)
            } else {
                format!("CAP-{}", r.order_number)
            };
            let mut held_refunds = Vec::new();
            for rf in refund_rows {
                if rf.state != "held" {
                    return Err(StoreError::CorruptRow {
                        field: "refunds.state",
                        detail: format!("expected held refund while capturing, got {}", rf.state),
                    });
                }
                held_refunds.push(HeldRefund {
                    reference: rf.reference,
                    amount_cents: rf.amount_cents,
                });
            }
            if r.stage == "capturing" {
                PaymentStage::Capturing {
                    final_total_cents,
                    instruction_id,
                    held_refunds,
                }
            } else {
                PaymentStage::CaptureFailed {
                    final_total_cents,
                    instruction_id,
                    held_refunds,
                }
            }
        }
        "voiding" => PaymentStage::Voiding {
            instruction_id: format!("VOID-{}", r.order_number),
        },
        "void-failed" => PaymentStage::VoidFailed {
            instruction_id: format!("VOID-{}", r.order_number),
        },
        "captured" => {
            let captured_cents = req_field(r.captured_cents, "payments.captured_cents")?;
            let released_cents = (r.maximum_total_cents - captured_cents).max(0);
            let mut refunds = Vec::with_capacity(refund_rows.len());
            for rf in refund_rows {
                let state = match rf.state.as_str() {
                    "pending" => RefundState::Pending,
                    "paid" => RefundState::Paid,
                    "failed" => RefundState::Failed,
                    other => {
                        return Err(StoreError::CorruptRow {
                            field: "refunds.state",
                            detail: other.to_owned(),
                        });
                    }
                };
                refunds.push(BillingRefund {
                    reference: rf.reference,
                    amount_cents: rf.amount_cents,
                    state,
                });
            }
            PaymentStage::Captured {
                captured_cents,
                released_cents,
                refunds,
            }
        }
        "lapsed" => PaymentStage::Lapsed,
        "closed" => PaymentStage::Closed,
        "voided" => PaymentStage::Voided {
            released_cents: r.maximum_total_cents,
        },
        other => {
            return Err(StoreError::CorruptRow {
                field: "payments.stage",
                detail: other.to_owned(),
            });
        }
    };

    Ok(Payment {
        order_number: r.order_number,
        version: r.version,
        customer_id: r.customer_id,
        maximum_total_cents: r.maximum_total_cents,
        order_cut_off: r.order_cut_off,
        stage,
        attempts,
    })
}

fn req_field<T>(val: Option<T>, field: &'static str) -> Result<T, StoreError> {
    val.ok_or_else(|| StoreError::CorruptRow {
        field,
        detail: "unexpected NULL".to_owned(),
    })
}
