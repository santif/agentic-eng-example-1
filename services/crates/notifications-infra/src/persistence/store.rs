//! Normalized PostgreSQL store implementing `NotificationsStore` and `NotificationsTx` over `notifications.*`.
//! @implements NTF-R001, NTF-R002, NTF-R003, NTF-R004, NTF-R005, NTF-R006, NTF-R007, NTF-R008, NTF-R009, ADR-0005, ADR-0007

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use notifications_application::ports::{NotificationsStore, NotificationsTx, PendingEmail};
use notifications_domain::recipient::{
    NotificationLetter, Recipient, RecipientStanding, WaitingNews,
};
use pgkit::{StoreError, classify_sqlx_error};
use sqlx::postgres::Postgres;
use sqlx::{FromRow, PgPool, Transaction};
use workflow::CommitError;

const SCHEMA: &str = "notifications";

#[derive(Clone)]
pub struct PgNotificationsStore {
    pool: PgPool,
}

impl PgNotificationsStore {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    pub fn pool(&self) -> &PgPool {
        &self.pool
    }
}

pub struct PgNotificationsTx<'a> {
    tx: Transaction<'a, Postgres>,
}

fn map_store_err(err: StoreError) -> CommitError {
    match err {
        StoreError::Sql(sql_err) => classify_sqlx_error(&sql_err),
        other => CommitError::Unavailable(other.to_string()),
    }
}

#[derive(FromRow)]
struct RecipientRow {
    order_number: String,
    version: i32,
    standing: String,
    email_address: Option<String>,
    order_cut_off: Option<DateTime<Utc>>,
}

#[derive(FromRow)]
struct WaitingNewsRow {
    news: String,
    event_id: String,
    reason: Option<String>,
    amount_cents: Option<i64>,
    carrier_id: Option<String>,
    tracking_number: Option<String>,
    delivered_at: Option<DateTime<Utc>>,
    occurred_at: DateTime<Utc>,
}

#[derive(FromRow)]
struct PendingEmailRow {
    position: i64,
    id: String,
    order_number: String,
    kind: String,
    recipient: String,
    subject: String,
    body: String,
    attempts: i32,
    next_attempt_at: DateTime<Utc>,
}

#[async_trait]
impl NotificationsStore for PgNotificationsStore {
    type Tx = PgNotificationsTx<'static>;

    async fn begin(&self) -> Result<Self::Tx, CommitError> {
        let tx = self
            .pool
            .begin()
            .await
            .map_err(|e| classify_sqlx_error(&e))?;
        Ok(PgNotificationsTx { tx })
    }

    async fn list_pending_emails(&self) -> Result<Vec<PendingEmail>, CommitError> {
        let rows = sqlx::query_as::<_, PendingEmailRow>(
            "SELECT position, id, order_number, kind, recipient, subject, body, attempts, next_attempt_at \
             FROM notifications.emails \
             WHERE delivered_at IS NULL AND given_up_at IS NULL \
             ORDER BY position ASC",
        )
        .fetch_all(&self.pool)
        .await
        .map_err(|e| classify_sqlx_error(&e))?;

        Ok(rows
            .into_iter()
            .map(|r| PendingEmail {
                position: r.position,
                id: r.id,
                order_number: r.order_number,
                kind: r.kind,
                recipient: r.recipient,
                subject: r.subject,
                body: r.body,
                attempts: r.attempts,
                next_attempt_at: r.next_attempt_at,
            })
            .collect())
    }

    async fn mark_email_delivered(
        &self,
        position: i64,
        attempts: i32,
        now: DateTime<Utc>,
    ) -> Result<(), CommitError> {
        sqlx::query(
            "UPDATE notifications.emails \
             SET attempts = $1, last_attempt_at = $2, delivered_at = $2 \
             WHERE position = $3",
        )
        .bind(attempts)
        .bind(now)
        .bind(position)
        .execute(&self.pool)
        .await
        .map_err(|e| classify_sqlx_error(&e))?;
        Ok(())
    }

    async fn mark_email_transient_failure(
        &self,
        position: i64,
        attempts: i32,
        next_attempt_at: DateTime<Utc>,
        now: DateTime<Utc>,
        reason: &str,
    ) -> Result<(), CommitError> {
        sqlx::query(
            "UPDATE notifications.emails \
             SET attempts = $1, next_attempt_at = $2, last_attempt_at = $3, \
                 last_failure = $4, last_failure_kind = 'transient' \
             WHERE position = $5",
        )
        .bind(attempts)
        .bind(next_attempt_at)
        .bind(now)
        .bind(reason)
        .bind(position)
        .execute(&self.pool)
        .await
        .map_err(|e| classify_sqlx_error(&e))?;
        Ok(())
    }

    async fn mark_email_given_up(
        &self,
        position: i64,
        attempts: i32,
        now: DateTime<Utc>,
        reason: &str,
        failure_kind: &'static str,
    ) -> Result<(), CommitError> {
        sqlx::query(
            "UPDATE notifications.emails \
             SET attempts = $1, last_attempt_at = $2, last_failure = $3, \
                 last_failure_kind = $4, given_up_at = $2 \
             WHERE position = $5",
        )
        .bind(attempts)
        .bind(now)
        .bind(reason)
        .bind(failure_kind)
        .bind(position)
        .execute(&self.pool)
        .await
        .map_err(|e| classify_sqlx_error(&e))?;
        Ok(())
    }
}

#[async_trait]
impl NotificationsTx for PgNotificationsTx<'static> {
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

    async fn load_recipient(
        &mut self,
        order_number: &str,
    ) -> Result<Option<Recipient>, CommitError> {
        let row = sqlx::query_as::<_, RecipientRow>(
            "SELECT order_number, version, standing, email_address, order_cut_off \
             FROM notifications.recipients WHERE order_number = $1",
        )
        .bind(order_number)
        .fetch_optional(&mut *self.tx)
        .await
        .map_err(|e| classify_sqlx_error(&e))?;

        let Some(row) = row else {
            return Ok(None);
        };

        let waiting_rows = sqlx::query_as::<_, WaitingNewsRow>(
            "SELECT news, event_id, reason, amount_cents, carrier_id, tracking_number, \
                    delivered_at, occurred_at \
             FROM notifications.waiting_news WHERE order_number = $1 ORDER BY position ASC",
        )
        .bind(order_number)
        .fetch_all(&mut *self.tx)
        .await
        .map_err(|e| classify_sqlx_error(&e))?;

        let recipient = hydrate_recipient(row, waiting_rows).map_err(map_store_err)?;
        Ok(Some(recipient))
    }

    async fn upsert_recipient(
        &mut self,
        recipient: &Recipient,
        expected_version: Option<i32>,
    ) -> Result<(), CommitError> {
        let (email_address, order_cut_off) = match &recipient.standing {
            RecipientStanding::Unknown { .. } => (None, None),
            RecipientStanding::Active {
                email_address,
                order_cut_off,
            }
            | RecipientStanding::OfCancelledOrder {
                email_address,
                order_cut_off,
            } => (Some(email_address.as_str()), Some(*order_cut_off)),
        };

        match expected_version {
            None => {
                sqlx::query(
                    "INSERT INTO notifications.recipients \
                        (order_number, version, standing, email_address, order_cut_off) \
                     VALUES ($1, $2, $3, $4, $5)",
                )
                .bind(&recipient.order_number)
                .bind(recipient.version)
                .bind(recipient.standing.as_str())
                .bind(email_address)
                .bind(order_cut_off)
                .execute(&mut *self.tx)
                .await
                .map_err(|e| classify_sqlx_error(&e))?;
            }
            Some(prev_version) => {
                let res = sqlx::query(
                    "UPDATE notifications.recipients \
                     SET version = $1, standing = $2, email_address = $3, order_cut_off = $4 \
                     WHERE order_number = $5 AND version = $6",
                )
                .bind(recipient.version)
                .bind(recipient.standing.as_str())
                .bind(email_address)
                .bind(order_cut_off)
                .bind(&recipient.order_number)
                .bind(prev_version)
                .execute(&mut *self.tx)
                .await
                .map_err(|e| classify_sqlx_error(&e))?;
                if res.rows_affected() == 0 {
                    return Err(CommitError::Conflict);
                }
            }
        }

        sqlx::query("DELETE FROM notifications.waiting_news WHERE order_number = $1")
            .bind(&recipient.order_number)
            .execute(&mut *self.tx)
            .await
            .map_err(|e| classify_sqlx_error(&e))?;

        if let RecipientStanding::Unknown { waiting } = &recipient.standing {
            for (idx, item) in waiting.iter().enumerate() {
                let (
                    news,
                    event_id,
                    reason,
                    declined_at,
                    amount_cents,
                    carrier_id,
                    tracking_number,
                    delivered_at,
                    occurred_at,
                ) = match item {
                    WaitingNews::PaymentDeclined {
                        event_id,
                        decline_reason,
                        occurred_at,
                    } => (
                        "payment-declined",
                        event_id.as_str(),
                        Some(decline_reason.as_str()),
                        Some(*occurred_at),
                        None,
                        None,
                        None,
                        None,
                        *occurred_at,
                    ),
                    WaitingNews::PaymentRefunded {
                        event_id,
                        amount_cents,
                        occurred_at,
                    } => (
                        "payment-refunded",
                        event_id.as_str(),
                        None,
                        None,
                        Some(*amount_cents),
                        None,
                        None,
                        None,
                        *occurred_at,
                    ),
                    WaitingNews::ShipmentDispatched {
                        event_id,
                        carrier_id,
                        tracking_number,
                        occurred_at,
                    } => (
                        "shipment-dispatched",
                        event_id.as_str(),
                        None,
                        None,
                        None,
                        Some(carrier_id.as_str()),
                        Some(tracking_number.as_str()),
                        None,
                        *occurred_at,
                    ),
                    WaitingNews::ShipmentDelivered {
                        event_id,
                        delivered_at,
                        occurred_at,
                    } => (
                        "shipment-delivered",
                        event_id.as_str(),
                        None,
                        None,
                        None,
                        None,
                        None,
                        Some(*delivered_at),
                        *occurred_at,
                    ),
                };
                sqlx::query(
                    "INSERT INTO notifications.waiting_news ( \
                        order_number, position, news, event_id, reason, declined_at, \
                        amount_cents, carrier_id, tracking_number, delivered_at, occurred_at \
                     ) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11)",
                )
                .bind(&recipient.order_number)
                .bind((idx + 1) as i32)
                .bind(news)
                .bind(event_id)
                .bind(reason)
                .bind(declined_at)
                .bind(amount_cents)
                .bind(carrier_id)
                .bind(tracking_number)
                .bind(delivered_at)
                .bind(occurred_at)
                .execute(&mut *self.tx)
                .await
                .map_err(|e| classify_sqlx_error(&e))?;
            }
        }
        Ok(())
    }

    async fn enqueue_letters(
        &mut self,
        letters: &[NotificationLetter],
        recorded_at: DateTime<Utc>,
    ) -> Result<(), CommitError> {
        for letter in letters {
            sqlx::query(
                "INSERT INTO notifications.emails ( \
                    id, order_number, kind, event_id, recipient, subject, body, \
                    recorded_at, attempts, next_attempt_at \
                 ) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,0,$8) \
                 ON CONFLICT (id) DO NOTHING",
            )
            .bind(&letter.id)
            .bind(&letter.order_number)
            .bind(letter.kind.as_str())
            .bind(&letter.event_id)
            .bind(&letter.recipient)
            .bind(&letter.subject)
            .bind(&letter.body)
            .bind(recorded_at)
            .execute(&mut *self.tx)
            .await
            .map_err(|e| classify_sqlx_error(&e))?;
        }
        Ok(())
    }

    async fn commit(self) -> Result<(), CommitError> {
        self.tx.commit().await.map_err(|e| classify_sqlx_error(&e))
    }
}

fn hydrate_recipient(
    r: RecipientRow,
    waiting_rows: Vec<WaitingNewsRow>,
) -> Result<Recipient, StoreError> {
    let standing = match r.standing.as_str() {
        "unknown" => {
            let mut waiting = Vec::with_capacity(waiting_rows.len());
            for w in waiting_rows {
                let item = match w.news.as_str() {
                    "payment-declined" => WaitingNews::PaymentDeclined {
                        event_id: w.event_id,
                        decline_reason: req_field(w.reason, "waiting_news.reason")?,
                        occurred_at: w.occurred_at,
                    },
                    "payment-refunded" => WaitingNews::PaymentRefunded {
                        event_id: w.event_id,
                        amount_cents: req_field(w.amount_cents, "waiting_news.amount_cents")?,
                        occurred_at: w.occurred_at,
                    },
                    "shipment-dispatched" => WaitingNews::ShipmentDispatched {
                        event_id: w.event_id,
                        carrier_id: req_field(w.carrier_id, "waiting_news.carrier_id")?,
                        tracking_number: req_field(
                            w.tracking_number,
                            "waiting_news.tracking_number",
                        )?,
                        occurred_at: w.occurred_at,
                    },
                    "shipment-delivered" => WaitingNews::ShipmentDelivered {
                        event_id: w.event_id,
                        delivered_at: req_field(w.delivered_at, "waiting_news.delivered_at")?,
                        occurred_at: w.occurred_at,
                    },
                    other => {
                        return Err(StoreError::CorruptRow {
                            field: "waiting_news.news",
                            detail: other.to_owned(),
                        });
                    }
                };
                waiting.push(item);
            }
            RecipientStanding::Unknown { waiting }
        }
        "active" => RecipientStanding::Active {
            email_address: req_field(r.email_address, "recipients.email_address")?,
            order_cut_off: req_field(r.order_cut_off, "recipients.order_cut_off")?,
        },
        "of-cancelled-order" => RecipientStanding::OfCancelledOrder {
            email_address: req_field(r.email_address, "recipients.email_address")?,
            order_cut_off: req_field(r.order_cut_off, "recipients.order_cut_off")?,
        },
        other => {
            return Err(StoreError::CorruptRow {
                field: "recipients.standing",
                detail: other.to_owned(),
            });
        }
    };

    Ok(Recipient {
        order_number: r.order_number,
        version: r.version,
        standing,
    })
}

fn req_field<T>(val: Option<T>, field: &'static str) -> Result<T, StoreError> {
    val.ok_or_else(|| StoreError::CorruptRow {
        field,
        detail: "unexpected NULL".to_owned(),
    })
}
