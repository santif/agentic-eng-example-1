//! Ordering application ports: storage transaction trait, incoming event types, and inputs.
//! @implements UC-001, UC-003, UC-009, UC-010, UC-011, UC-012, UC-013, UC-014, UC-015, UC-016, ORD-R001, ORD-R002, ORD-R003, ORD-R004, ORD-R005, ORD-R006, ORD-R007, ORD-R008, ORD-R009

use std::collections::HashMap;

use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use ordering_domain::order::{Order, OrderLineInput, OrderingEvent};
use ordering_domain::queries::{
    CatalogueProductView, CatalogueProductsQuery, CustomerOrdersQuery, OfferedCatalogueQuery,
    OfferedProductView, OrderSummary, PageResult,
};
use ordering_domain::types::{DeliveryAddress, FailureReason, PickedQuantity, Product};
use workflow::CommitError;

/// Stored idempotence journal record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RequestRecord {
    pub kind: String,
    pub fingerprint: String,
    pub subject: String,
    pub outcome: String,
    pub reference: Option<String>,
}

/// Input to UC-001 Place an order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlaceOrderInput {
    pub customer_id: String,
    pub customer_email: String,
    pub request_id: String,
    pub delivery_date: NaiveDate,
    pub delivery_address: DeliveryAddress,
    pub delivery_note: Option<String>,
    pub lines: Vec<OrderLineInput>,
}

/// Result of UC-010 Track an order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrackedOrder {
    pub order: Order,
    pub now: DateTime<Utc>,
}

/// Incoming domain events consumed by Ordering (ORD-R001..ORD-R009).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IncomingEvent {
    PaymentAuthorized {
        event_id: String,
        order_number: String,
        authorized_cents: i64,
        occurred_at: DateTime<Utc>,
    },
    PaymentDeclined {
        event_id: String,
        order_number: String,
        reason: String,
        occurred_at: DateTime<Utc>,
    },
    PaymentLapsed {
        event_id: String,
        order_number: String,
        occurred_at: DateTime<Utc>,
    },
    PaymentCaptured {
        event_id: String,
        order_number: String,
        captured_cents: i64,
        released_cents: i64,
        occurred_at: DateTime<Utc>,
    },
    PaymentVoided {
        event_id: String,
        order_number: String,
        released_cents: i64,
        occurred_at: DateTime<Utc>,
    },
    PaymentRefunded {
        event_id: String,
        order_number: String,
        refund_reference: String,
        occurred_at: DateTime<Utc>,
    },
    ShipmentPicked {
        event_id: String,
        order_number: String,
        lines: Vec<(String, PickedQuantity)>,
        occurred_at: DateTime<Utc>,
    },
    ShipmentUnfulfillable {
        event_id: String,
        order_number: String,
        occurred_at: DateTime<Utc>,
    },
    ShipmentDispatched {
        event_id: String,
        order_number: String,
        carrier_id: String,
        tracking_number: String,
        handed_over_at: DateTime<Utc>,
        occurred_at: DateTime<Utc>,
    },
    ShipmentDelivered {
        event_id: String,
        order_number: String,
        delivered_at: DateTime<Utc>,
        occurred_at: DateTime<Utc>,
    },
    DeliveryFailed {
        event_id: String,
        order_number: String,
        failure_reason: FailureReason,
        occurred_at: DateTime<Utc>,
    },
}

impl IncomingEvent {
    pub fn event_id(&self) -> &str {
        match self {
            Self::PaymentAuthorized { event_id, .. }
            | Self::PaymentDeclined { event_id, .. }
            | Self::PaymentLapsed { event_id, .. }
            | Self::PaymentCaptured { event_id, .. }
            | Self::PaymentVoided { event_id, .. }
            | Self::PaymentRefunded { event_id, .. }
            | Self::ShipmentPicked { event_id, .. }
            | Self::ShipmentUnfulfillable { event_id, .. }
            | Self::ShipmentDispatched { event_id, .. }
            | Self::ShipmentDelivered { event_id, .. }
            | Self::DeliveryFailed { event_id, .. } => event_id,
        }
    }

    pub fn order_number(&self) -> &str {
        match self {
            Self::PaymentAuthorized { order_number, .. }
            | Self::PaymentDeclined { order_number, .. }
            | Self::PaymentLapsed { order_number, .. }
            | Self::PaymentCaptured { order_number, .. }
            | Self::PaymentVoided { order_number, .. }
            | Self::PaymentRefunded { order_number, .. }
            | Self::ShipmentPicked { order_number, .. }
            | Self::ShipmentUnfulfillable { order_number, .. }
            | Self::ShipmentDispatched { order_number, .. }
            | Self::ShipmentDelivered { order_number, .. }
            | Self::DeliveryFailed { order_number, .. } => order_number,
        }
    }
}

/// Persistence port for Ordering.
#[async_trait]
pub trait OrderingStore: Send + Sync {
    type Tx: OrderingTx;

    async fn begin(&self) -> Result<Self::Tx, CommitError>;
    async fn read_order(&self, order_number: &str) -> Result<Option<Order>, CommitError>;
    async fn query_offered_catalogue(
        &self,
        query: &OfferedCatalogueQuery,
    ) -> Result<PageResult<OfferedProductView>, CommitError>;
    async fn query_catalogue_products(
        &self,
        query: &CatalogueProductsQuery,
    ) -> Result<PageResult<CatalogueProductView>, CommitError>;
    async fn query_customer_orders(
        &self,
        query: &CustomerOrdersQuery,
        now: DateTime<Utc>,
    ) -> Result<PageResult<OrderSummary>, CommitError>;
}

/// Atomic database transaction for Ordering commands and reactions.
#[async_trait]
pub trait OrderingTx: Send {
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

    async fn next_order_number(&mut self) -> Result<String, CommitError>;
    async fn next_refund_reference(&mut self) -> Result<String, CommitError>;

    async fn load_products(
        &mut self,
        codes: &[String],
    ) -> Result<HashMap<String, Product>, CommitError>;
    async fn load_product(&mut self, code: &str) -> Result<Option<Product>, CommitError>;
    async fn insert_product(&mut self, product: &Product) -> Result<(), CommitError>;
    async fn update_product(
        &mut self,
        product: &Product,
        expected_version: i32,
    ) -> Result<(), CommitError>;

    async fn load_order(&mut self, order_number: &str) -> Result<Option<Order>, CommitError>;
    async fn insert_order(&mut self, order: &Order) -> Result<(), CommitError>;
    async fn update_order(
        &mut self,
        order: &Order,
        expected_version: i32,
    ) -> Result<(), CommitError>;

    async fn append_events(
        &mut self,
        events: &[OrderingEvent],
        recorded_at: DateTime<Utc>,
    ) -> Result<(), CommitError>;

    async fn commit(self) -> Result<(), CommitError>;
}
