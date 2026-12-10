//! Billing application ports: transactional store, payment provider adapter, and incoming events.
//! @implements UC-002, UC-004, BIL-R001, BIL-R002, BIL-R003, BIL-R004, ADR-0007

use async_trait::async_trait;
use billing_domain::payment::{
    BillingEvent, Escalation, Payment, ProviderInstruction, ProviderReply,
};
use chrono::{DateTime, Utc};
use workflow::CommitError;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RequestRecord {
    pub kind: String,
    pub fingerprint: String,
    pub subject: String,
    pub outcome: String,
    pub reference: Option<String>,
}

/// Incoming Ordering events consumed by Billing (BIL-R001..BIL-R004).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IncomingEvent {
    OrderPlaced {
        event_id: String,
        order_number: String,
        customer_id: String,
        maximum_total_cents: i64,
        order_cut_off: DateTime<Utc>,
    },
    OrderCancelled {
        event_id: String,
        order_number: String,
    },
    OrderTotalFinalized {
        event_id: String,
        order_number: String,
        final_total_cents: i64,
    },
    RefundGranted {
        event_id: String,
        order_number: String,
        refund_reference: String,
        amount_cents: i64,
    },
}

impl IncomingEvent {
    pub fn event_id(&self) -> &str {
        match self {
            Self::OrderPlaced { event_id, .. }
            | Self::OrderCancelled { event_id, .. }
            | Self::OrderTotalFinalized { event_id, .. }
            | Self::RefundGranted { event_id, .. } => event_id,
        }
    }
}

/// External payment provider adapter port (`contracts/external/payment-provider.openapi.yaml`).
#[async_trait]
pub trait PaymentProviderPort: Send + Sync {
    async fn instruct(&self, instruction: &ProviderInstruction) -> ProviderReply;
    async fn inquire(&self, instruction_id: &str) -> ProviderReply;
}

/// Persistence port for Billing.
#[async_trait]
pub trait BillingStore: Send + Sync {
    type Tx: BillingTx;

    async fn begin(&self) -> Result<Self::Tx, CommitError>;
    async fn read_payment(&self, order_number: &str) -> Result<Option<Payment>, CommitError>;
    async fn list_unsettled_order_numbers(&self) -> Result<Vec<String>, CommitError>;
    async fn list_open_due_for_lapse(&self, now: DateTime<Utc>)
    -> Result<Vec<String>, CommitError>;
}

/// Atomic database transaction for Billing commands, reactions, and reconciliations.
#[async_trait]
pub trait BillingTx: Send {
    async fn lookup_request(
        &mut self,
        requester: &str,
        request_id: &str,
    ) -> Result<Option<RequestRecord>, CommitError>;

    #[allow(clippy::too_many_arguments)]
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
    ) -> Result<(), CommitError>;

    async fn is_event_handled(&mut self, event_id: &str) -> Result<bool, CommitError>;
    async fn mark_event_handled(
        &mut self,
        event_id: &str,
        handled_at: DateTime<Utc>,
    ) -> Result<(), CommitError>;

    async fn load_payment(&mut self, order_number: &str) -> Result<Option<Payment>, CommitError>;
    async fn insert_payment(&mut self, payment: &Payment) -> Result<(), CommitError>;
    async fn update_payment(
        &mut self,
        payment: &Payment,
        expected_version: i32,
    ) -> Result<(), CommitError>;

    async fn record_escalations(&mut self, escalations: &[Escalation]) -> Result<(), CommitError>;
    async fn append_events(
        &mut self,
        events: &[BillingEvent],
        recorded_at: DateTime<Utc>,
    ) -> Result<(), CommitError>;

    async fn commit(self) -> Result<(), CommitError>;
}
