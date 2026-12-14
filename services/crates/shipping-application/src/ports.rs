//! Shipping application ports: transactional store and incoming event types.
//! @implements UC-005, UC-006, UC-007, UC-008, UC-017, SHP-R001, SHP-R002

use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use shipping_domain::queries::{CarrierShipmentSummary, CarrierShipmentsQuery, PageResult};
use shipping_domain::shipment::{
    DeliveryAddress, Shipment, ShipmentLine, ShippingEscalation, ShippingEvent,
};
use workflow::CommitError;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RequestRecord {
    pub kind: String,
    pub fingerprint: String,
    pub subject: String,
    pub outcome: String,
    pub reference: Option<String>,
}

/// Incoming Ordering events consumed by Shipping (SHP-R001, SHP-R002).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IncomingEvent {
    OrderConfirmed {
        event_id: String,
        order_number: String,
        delivery_date: NaiveDate,
        order_cut_off: DateTime<Utc>,
        delivery_address: DeliveryAddress,
        delivery_note: Option<String>,
        lines: Vec<ShipmentLine>,
    },
    OrderCancelled {
        event_id: String,
        order_number: String,
    },
}

impl IncomingEvent {
    pub fn event_id(&self) -> &str {
        match self {
            Self::OrderConfirmed { event_id, .. } | Self::OrderCancelled { event_id, .. } => {
                event_id
            }
        }
    }
}

/// Persistence port for Shipping.
#[async_trait]
pub trait ShippingStore: Send + Sync {
    type Tx: ShippingTx;

    async fn begin(&self) -> Result<Self::Tx, CommitError>;
    async fn list_awaiting_picking(&self, now: DateTime<Utc>)
    -> Result<Vec<Shipment>, CommitError>;
    async fn query_carrier_shipments(
        &self,
        query: &CarrierShipmentsQuery,
    ) -> Result<PageResult<CarrierShipmentSummary>, CommitError>;
}

/// Atomic database transaction for Shipping commands and reactions.
#[async_trait]
pub trait ShippingTx: Send {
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

    async fn load_shipment(&mut self, order_number: &str) -> Result<Option<Shipment>, CommitError>;
    async fn insert_shipment(&mut self, shipment: &Shipment) -> Result<(), CommitError>;
    async fn update_shipment(
        &mut self,
        shipment: &Shipment,
        expected_version: i32,
    ) -> Result<(), CommitError>;

    async fn is_tracking_number_taken_by_other(
        &mut self,
        tracking_number: &str,
        order_number: &str,
    ) -> Result<bool, CommitError>;

    async fn record_escalation_once(
        &mut self,
        escalation: &ShippingEscalation,
    ) -> Result<(), CommitError>;

    async fn append_events(
        &mut self,
        events: &[ShippingEvent],
        recorded_at: DateTime<Utc>,
    ) -> Result<(), CommitError>;

    async fn commit(self) -> Result<(), CommitError>;
}
