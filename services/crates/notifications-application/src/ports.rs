//! Notifications application ports: transactional store, queued email rows, and incoming events.
//! @implements NTF-R001, NTF-R002, NTF-R003, NTF-R004, NTF-R005, NTF-R006, NTF-R007, NTF-R008, NTF-R009, ADR-0007

use async_trait::async_trait;
use chrono::{DateTime, Utc};
use notifications_domain::recipient::{FinalizedLineSummary, NotificationLetter, Recipient};
use workflow::CommitError;

/// Queued email row fetched from `notifications.emails` for delivery.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingEmail {
    pub position: i64,
    pub id: String,
    pub order_number: String,
    pub kind: String,
    pub recipient: String,
    pub subject: String,
    pub body: String,
    pub attempts: i32,
    pub next_attempt_at: DateTime<Utc>,
}

/// Incoming domain events consumed by Notifications (NTF-R001..NTF-R009).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IncomingEvent {
    OrderPlaced {
        event_id: String,
        order_number: String,
        customer_email: String,
        estimated_total_cents: i64,
        maximum_total_cents: i64,
        order_cut_off: DateTime<Utc>,
        occurred_at: DateTime<Utc>,
    },
    PaymentDeclined {
        event_id: String,
        order_number: String,
        decline_reason: String,
        occurred_at: DateTime<Utc>,
    },
    OrderConfirmed {
        event_id: String,
        order_number: String,
        occurred_at: DateTime<Utc>,
    },
    OrderCancelled {
        event_id: String,
        order_number: String,
        cancellation_reason: String,
        occurred_at: DateTime<Utc>,
    },
    OrderTotalFinalized {
        event_id: String,
        order_number: String,
        lines: Vec<FinalizedLineSummary>,
        final_total_cents: i64,
        occurred_at: DateTime<Utc>,
    },
    ShipmentDispatched {
        event_id: String,
        order_number: String,
        carrier_id: String,
        tracking_number: String,
        occurred_at: DateTime<Utc>,
    },
    ShipmentDelivered {
        event_id: String,
        order_number: String,
        delivered_at: DateTime<Utc>,
        occurred_at: DateTime<Utc>,
    },
    OrderUndelivered {
        event_id: String,
        order_number: String,
        failure_reason: String,
        refund_amount_cents: Option<i64>,
        occurred_at: DateTime<Utc>,
    },
    PaymentRefunded {
        event_id: String,
        order_number: String,
        amount_cents: i64,
        occurred_at: DateTime<Utc>,
    },
}

impl IncomingEvent {
    pub fn event_id(&self) -> &str {
        match self {
            Self::OrderPlaced { event_id, .. }
            | Self::PaymentDeclined { event_id, .. }
            | Self::OrderConfirmed { event_id, .. }
            | Self::OrderCancelled { event_id, .. }
            | Self::OrderTotalFinalized { event_id, .. }
            | Self::ShipmentDispatched { event_id, .. }
            | Self::ShipmentDelivered { event_id, .. }
            | Self::OrderUndelivered { event_id, .. }
            | Self::PaymentRefunded { event_id, .. } => event_id,
        }
    }
}

/// Persistence port for Notifications.
#[async_trait]
pub trait NotificationsStore: Send + Sync {
    type Tx: NotificationsTx;

    async fn begin(&self) -> Result<Self::Tx, CommitError>;
    async fn list_pending_emails(&self) -> Result<Vec<PendingEmail>, CommitError>;
    async fn mark_email_delivered(
        &self,
        position: i64,
        attempts: i32,
        now: DateTime<Utc>,
    ) -> Result<(), CommitError>;
    async fn mark_email_transient_failure(
        &self,
        position: i64,
        attempts: i32,
        next_attempt_at: DateTime<Utc>,
        now: DateTime<Utc>,
        reason: &str,
    ) -> Result<(), CommitError>;
    async fn mark_email_given_up(
        &self,
        position: i64,
        attempts: i32,
        now: DateTime<Utc>,
        reason: &str,
        failure_kind: &'static str,
    ) -> Result<(), CommitError>;
}

/// Atomic database transaction for Notifications reactions.
#[async_trait]
pub trait NotificationsTx: Send {
    async fn is_event_handled(&mut self, event_id: &str) -> Result<bool, CommitError>;
    async fn mark_event_handled(
        &mut self,
        event_id: &str,
        handled_at: DateTime<Utc>,
    ) -> Result<(), CommitError>;

    async fn load_recipient(
        &mut self,
        order_number: &str,
    ) -> Result<Option<Recipient>, CommitError>;
    async fn upsert_recipient(
        &mut self,
        recipient: &Recipient,
        expected_version: Option<i32>,
    ) -> Result<(), CommitError>;
    async fn enqueue_letters(
        &mut self,
        letters: &[NotificationLetter],
        recorded_at: DateTime<Utc>,
    ) -> Result<(), CommitError>;

    async fn commit(self) -> Result<(), CommitError>;
}
