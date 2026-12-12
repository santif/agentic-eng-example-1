//! Fast, zero-container in-memory multi-context integration, optimistic-concurrency, idempotence,
//! cross-customer isolation, duplicate-event deduplication, and race/fault test suite exercising
//! the real Rust services, routers, BFF gateways, and event DTOs.
//! @implements UC-014, UC-015, UC-016, UC-017, BR-GEN-001, BR-GEN-002, BR-GEN-003, BR-GEN-004, FR-GEN-005, FR-GEN-006, FR-GEN-007, FR-GEN-008, FR-GEN-009, FR-GEN-010, FR-GEN-015, ADR-0006, ADR-0007, ADR-0008, ADR-0009, ADR-0012, ADR-0013

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering as AtomicOrdering};
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use axum::Router;
use axum::body::{Body, to_bytes};
use axum::http::{Method, Request, StatusCode};
use billing_application::ports::{
    BillingStore, BillingTx, PaymentProviderPort, RequestRecord as BilRequestRecord,
};
use billing_application::use_cases::BillingService;
use billing_domain::payment::{
    BillingEvent, Escalation as BilEscalation, EscalationKind as BilEscalationKind, Payment,
    PaymentStage, ProviderInstruction, ProviderReply, RefundState,
};
use billing_infra::messaging::events_dto as bil_events;
use chrono::{DateTime, Utc};
use clock::{Clock, ManualClock};
use mailkit::{EmailMessage, MailError, MailSender};
use notifications_application::ports::{NotificationsStore, NotificationsTx, PendingEmail};
use notifications_application::use_cases::{MailerConfig, NotificationsService};
use notifications_domain::recipient::{NotificationLetter, Recipient};
use notifications_infra::messaging::events_dto as ntf_events;
use ordering_application::ports::{OrderingStore, OrderingTx, RequestRecord as OrdRequestRecord};
use ordering_application::use_cases::OrderingService;
use ordering_domain::order::{Order, OrderingEvent};
use ordering_domain::queries::{
    CatalogueProductView, CatalogueProductsQuery, CustomerOrdersQuery, OfferedCatalogueQuery,
    OfferedProductView, OrderSummary, PageResult as OrdPageResult, browse_offered_catalogue,
    list_catalogue_products, list_customer_orders,
};
use ordering_domain::types::Product;
use ordering_infra::messaging::events_dto as ord_events;
use serde_json::{Value, json};
use shipping_application::ports::{RequestRecord as ShpRequestRecord, ShippingStore, ShippingTx};
use shipping_application::use_cases::ShippingService;
use shipping_domain::queries::{
    CarrierShipmentSummary, CarrierShipmentsQuery, PageResult as ShpPageResult,
    list_carrier_shipments,
};
use shipping_domain::shipment::{
    EscalationKind as ShpEscalationKind, Shipment, ShipmentStage, ShippingEscalation, ShippingEvent,
};
use shipping_infra::messaging::events_dto as shp_events;
use tower::ServiceExt;
use workflow::CommitError;

// ============================================================================
// In-memory bus envelope & optimistic-revision context stores
// ============================================================================

#[derive(Debug, Clone)]
struct BusMessage {
    topic: &'static str,
    payload: String,
}

#[derive(Default, Clone)]
struct MemOrderingState {
    rev: u64,
    next_order_seq: u64,
    next_refund_seq: u64,
    next_evt_seq: u64,
    products: HashMap<String, Product>,
    orders: HashMap<String, Order>,
    requests: HashMap<(String, String), OrdRequestRecord>,
    handled_events: HashSet<String>,
    outbox: VecDeque<(String, OrderingEvent)>,
}

#[derive(Clone)]
struct MemOrderingStore {
    state: Arc<Mutex<MemOrderingState>>,
    injected_conflicts: Arc<AtomicUsize>,
}

impl Default for MemOrderingStore {
    fn default() -> Self {
        Self {
            state: Arc::new(Mutex::new(MemOrderingState {
                rev: 0,
                next_order_seq: 1001,
                next_refund_seq: 1,
                next_evt_seq: 1,
                ..Default::default()
            })),
            injected_conflicts: Arc::new(AtomicUsize::new(0)),
        }
    }
}

impl MemOrderingStore {
    fn inject_conflicts(&self, count: usize) {
        self.injected_conflicts.store(count, AtomicOrdering::SeqCst);
    }

    fn drain_outbox(&self) -> Vec<BusMessage> {
        let mut g = self.state.lock().unwrap();
        if g.outbox.is_empty() {
            return Vec::new();
        }
        let mut out = Vec::with_capacity(g.outbox.len());
        while let Some((id, evt)) = g.outbox.pop_front() {
            let enc = ord_events::encode_outgoing(&evt, id).expect("encode ordering event");
            out.push(BusMessage {
                topic: enc.topic,
                payload: enc.payload,
            });
        }
        g.rev += 1;
        out
    }
}

struct MemOrderingTx {
    store: MemOrderingStore,
    staged: MemOrderingState,
}

#[async_trait]
impl OrderingStore for MemOrderingStore {
    type Tx = MemOrderingTx;

    async fn begin(&self) -> Result<Self::Tx, CommitError> {
        let staged = self.state.lock().unwrap().clone();
        Ok(MemOrderingTx {
            store: self.clone(),
            staged,
        })
    }

    async fn read_order(&self, order_number: &str) -> Result<Option<Order>, CommitError> {
        Ok(self.state.lock().unwrap().orders.get(order_number).cloned())
    }

    async fn query_offered_catalogue(
        &self,
        query: &OfferedCatalogueQuery,
    ) -> Result<OrdPageResult<OfferedProductView>, CommitError> {
        let products: Vec<Product> = self
            .state
            .lock()
            .unwrap()
            .products
            .values()
            .cloned()
            .collect();
        Ok(browse_offered_catalogue(&products, query))
    }

    async fn query_catalogue_products(
        &self,
        query: &CatalogueProductsQuery,
    ) -> Result<OrdPageResult<CatalogueProductView>, CommitError> {
        let products: Vec<Product> = self
            .state
            .lock()
            .unwrap()
            .products
            .values()
            .cloned()
            .collect();
        Ok(list_catalogue_products(&products, query))
    }

    async fn query_customer_orders(
        &self,
        query: &CustomerOrdersQuery,
        now: DateTime<Utc>,
    ) -> Result<OrdPageResult<OrderSummary>, CommitError> {
        let orders: Vec<Order> = self
            .state
            .lock()
            .unwrap()
            .orders
            .values()
            .cloned()
            .collect();
        Ok(list_customer_orders(&orders, query, now))
    }
}

#[async_trait]
impl OrderingTx for MemOrderingTx {
    async fn lookup_request(
        &mut self,
        requester: &str,
        request_id: &str,
    ) -> Result<Option<OrdRequestRecord>, CommitError> {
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
        let key = (requester.to_owned(), request_id.to_owned());
        if self.staged.requests.contains_key(&key) {
            return Err(CommitError::Conflict);
        }
        self.staged.requests.insert(
            key,
            OrdRequestRecord {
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

    async fn next_order_number(&mut self) -> Result<String, CommitError> {
        let seq = self.staged.next_order_seq;
        self.staged.next_order_seq += 1;
        Ok(format!("O-{seq}"))
    }

    async fn next_refund_reference(&mut self) -> Result<String, CommitError> {
        let seq = self.staged.next_refund_seq;
        self.staged.next_refund_seq += 1;
        Ok(format!("REF-{seq}"))
    }

    async fn load_products(
        &mut self,
        codes: &[String],
    ) -> Result<HashMap<String, Product>, CommitError> {
        let mut map = HashMap::new();
        for c in codes {
            if let Some(p) = self.staged.products.get(c) {
                map.insert(c.clone(), p.clone());
            }
        }
        Ok(map)
    }

    async fn load_product(&mut self, code: &str) -> Result<Option<Product>, CommitError> {
        Ok(self.staged.products.get(code).cloned())
    }

    async fn insert_product(&mut self, product: &Product) -> Result<(), CommitError> {
        if self.staged.products.contains_key(&product.code) {
            return Err(CommitError::Conflict);
        }
        self.staged
            .products
            .insert(product.code.clone(), product.clone());
        Ok(())
    }

    async fn update_product(
        &mut self,
        product: &Product,
        expected_version: i32,
    ) -> Result<(), CommitError> {
        if self.staged.products.get(&product.code).map(|p| p.version) != Some(expected_version) {
            return Err(CommitError::Conflict);
        }
        self.staged
            .products
            .insert(product.code.clone(), product.clone());
        Ok(())
    }

    async fn load_order(&mut self, order_number: &str) -> Result<Option<Order>, CommitError> {
        Ok(self.staged.orders.get(order_number).cloned())
    }

    async fn insert_order(&mut self, order: &Order) -> Result<(), CommitError> {
        if self.staged.orders.contains_key(&order.order_number) {
            return Err(CommitError::Conflict);
        }
        self.staged
            .orders
            .insert(order.order_number.clone(), order.clone());
        Ok(())
    }

    async fn update_order(
        &mut self,
        order: &Order,
        expected_version: i32,
    ) -> Result<(), CommitError> {
        if self
            .staged
            .orders
            .get(&order.order_number)
            .map(|o| o.version)
            != Some(expected_version)
        {
            return Err(CommitError::Conflict);
        }
        self.staged
            .orders
            .insert(order.order_number.clone(), order.clone());
        Ok(())
    }

    async fn append_events(
        &mut self,
        events: &[OrderingEvent],
        _recorded_at: DateTime<Utc>,
    ) -> Result<(), CommitError> {
        for e in events {
            let id = format!("ord-evt-{}", self.staged.next_evt_seq);
            self.staged.next_evt_seq += 1;
            self.staged.outbox.push_back((id, e.clone()));
        }
        Ok(())
    }

    async fn commit(mut self) -> Result<(), CommitError> {
        if pop_conflict(&self.store.injected_conflicts) {
            return Err(CommitError::Conflict);
        }
        let mut g = self.store.state.lock().unwrap();
        if g.rev != self.staged.rev {
            return Err(CommitError::Conflict);
        }
        self.staged.rev += 1;
        *g = self.staged;
        Ok(())
    }
}

// --- Billing ---

#[derive(Default, Clone)]
struct MemBillingState {
    rev: u64,
    next_evt_seq: u64,
    payments: HashMap<String, Payment>,
    requests: HashMap<(String, String), BilRequestRecord>,
    handled_events: HashSet<String>,
    escalations: Vec<BilEscalation>,
    outbox: VecDeque<(String, BillingEvent)>,
}

#[derive(Clone)]
struct MemBillingStore {
    state: Arc<Mutex<MemBillingState>>,
    injected_conflicts: Arc<AtomicUsize>,
}

impl Default for MemBillingStore {
    fn default() -> Self {
        Self {
            state: Arc::new(Mutex::new(MemBillingState {
                rev: 0,
                next_evt_seq: 1,
                ..Default::default()
            })),
            injected_conflicts: Arc::new(AtomicUsize::new(0)),
        }
    }
}

impl MemBillingStore {
    fn drain_outbox(&self) -> Vec<BusMessage> {
        let mut g = self.state.lock().unwrap();
        if g.outbox.is_empty() {
            return Vec::new();
        }
        let mut out = Vec::with_capacity(g.outbox.len());
        while let Some((id, evt)) = g.outbox.pop_front() {
            let enc = bil_events::encode_outgoing(&evt, id).expect("encode billing event");
            out.push(BusMessage {
                topic: enc.topic,
                payload: enc.payload,
            });
        }
        g.rev += 1;
        out
    }

    fn payment(&self, order_number: &str) -> Option<Payment> {
        self.state
            .lock()
            .unwrap()
            .payments
            .get(order_number)
            .cloned()
    }

    fn escalations(&self) -> Vec<BilEscalation> {
        self.state.lock().unwrap().escalations.clone()
    }
}

struct MemBillingTx {
    store: MemBillingStore,
    staged: MemBillingState,
}

#[async_trait]
impl BillingStore for MemBillingStore {
    type Tx = MemBillingTx;

    async fn begin(&self) -> Result<Self::Tx, CommitError> {
        let staged = self.state.lock().unwrap().clone();
        Ok(MemBillingTx {
            store: self.clone(),
            staged,
        })
    }

    async fn read_payment(&self, order_number: &str) -> Result<Option<Payment>, CommitError> {
        Ok(self
            .state
            .lock()
            .unwrap()
            .payments
            .get(order_number)
            .cloned())
    }

    async fn list_unsettled_order_numbers(&self) -> Result<Vec<String>, CommitError> {
        let mut nums: Vec<String> = self
            .state
            .lock()
            .unwrap()
            .payments
            .values()
            .filter(|p| p.is_unsettled())
            .map(|p| p.order_number.clone())
            .collect();
        nums.sort();
        Ok(nums)
    }

    async fn list_open_due_for_lapse(
        &self,
        now: DateTime<Utc>,
    ) -> Result<Vec<String>, CommitError> {
        let g = self.state.lock().unwrap();
        let mut pairs: Vec<(DateTime<Utc>, String)> = g
            .payments
            .values()
            .filter(|p| matches!(p.stage, PaymentStage::Open) && p.order_cut_off <= now)
            .map(|p| (p.order_cut_off, p.order_number.clone()))
            .collect();
        pairs.sort();
        Ok(pairs.into_iter().map(|(_, n)| n).collect())
    }
}

#[async_trait]
impl BillingTx for MemBillingTx {
    async fn lookup_request(
        &mut self,
        requester: &str,
        request_id: &str,
    ) -> Result<Option<BilRequestRecord>, CommitError> {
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
        let key = (requester.to_owned(), request_id.to_owned());
        if self.staged.requests.contains_key(&key) {
            return Err(CommitError::Conflict);
        }
        self.staged.requests.insert(
            key,
            BilRequestRecord {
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

    async fn load_payment(&mut self, order_number: &str) -> Result<Option<Payment>, CommitError> {
        Ok(self.staged.payments.get(order_number).cloned())
    }

    async fn insert_payment(&mut self, payment: &Payment) -> Result<(), CommitError> {
        if self.staged.payments.contains_key(&payment.order_number) {
            return Err(CommitError::Conflict);
        }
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
        if self
            .staged
            .payments
            .get(&payment.order_number)
            .map(|p| p.version)
            != Some(expected_version)
        {
            return Err(CommitError::Conflict);
        }
        self.staged
            .payments
            .insert(payment.order_number.clone(), payment.clone());
        Ok(())
    }

    async fn record_escalations(
        &mut self,
        escalations: &[BilEscalation],
    ) -> Result<(), CommitError> {
        // Matches PostgreSQL partial unique indexes on billing.escalations:
        // (kind, order_number) WHERE refund_reference IS NULL
        // (kind, refund_reference) WHERE refund_reference IS NOT NULL
        for esc in escalations {
            let duplicate = self.staged.escalations.iter().any(|existing| {
                existing.kind == esc.kind
                    && match (&existing.refund_reference, &esc.refund_reference) {
                        (Some(a), Some(b)) => a == b,
                        (None, None) => existing.order_number == esc.order_number,
                        _ => false,
                    }
            });
            if !duplicate {
                self.staged.escalations.push(esc.clone());
            }
        }
        Ok(())
    }

    async fn append_events(
        &mut self,
        events: &[BillingEvent],
        _recorded_at: DateTime<Utc>,
    ) -> Result<(), CommitError> {
        for e in events {
            let id = format!("bil-evt-{}", self.staged.next_evt_seq);
            self.staged.next_evt_seq += 1;
            self.staged.outbox.push_back((id, e.clone()));
        }
        Ok(())
    }

    async fn commit(mut self) -> Result<(), CommitError> {
        if pop_conflict(&self.store.injected_conflicts) {
            return Err(CommitError::Conflict);
        }
        let mut g = self.store.state.lock().unwrap();
        if g.rev != self.staged.rev {
            return Err(CommitError::Conflict);
        }
        self.staged.rev += 1;
        *g = self.staged;
        Ok(())
    }
}

#[derive(Default)]
struct ProviderSimState {
    method_defaults: HashMap<String, ProviderReply>,
    instruction_scripts: HashMap<String, VecDeque<ProviderReply>>,
    recorded_params: HashMap<String, ProviderInstruction>,
    outcomes: HashMap<String, ProviderReply>,
    received_calls: usize,
}

#[derive(Clone)]
struct ScriptedPaymentProvider {
    clock: ManualClock,
    inner: Arc<Mutex<ProviderSimState>>,
}

impl ScriptedPaymentProvider {
    fn new(clock: ManualClock) -> Self {
        Self {
            clock,
            inner: Arc::new(Mutex::new(ProviderSimState::default())),
        }
    }

    fn script_method(&self, method: &str, reply: ProviderReply) {
        self.inner
            .lock()
            .unwrap()
            .method_defaults
            .insert(method.to_owned(), reply);
    }

    fn script_instruction(&self, id: &str, steps: Vec<ProviderReply>) {
        self.inner
            .lock()
            .unwrap()
            .instruction_scripts
            .insert(id.to_owned(), steps.into_iter().collect());
    }

    fn call_count(&self) -> usize {
        self.inner.lock().unwrap().received_calls
    }
}

#[async_trait]
impl PaymentProviderPort for ScriptedPaymentProvider {
    async fn instruct(&self, instruction: &ProviderInstruction) -> ProviderReply {
        let now = self.clock.now();
        let mut g = self.inner.lock().unwrap();
        g.received_calls += 1;
        let id = instruction.id().to_owned();

        // Parameter conflict check if instruction was previously recorded at provider (ADR-0007)
        if let Some(prev) = g.recorded_params.get(&id)
            && prev != instruction
        {
            return ProviderReply::Conflict("instruction parameter mismatch".to_owned());
        }

        if let Some(q) = g.instruction_scripts.get_mut(&id)
            && let Some(step) = q.pop_front()
        {
            if matches!(
                step,
                ProviderReply::Accepted | ProviderReply::Declined(_) | ProviderReply::Pending
            ) {
                g.recorded_params.insert(id.clone(), instruction.clone());
                g.outcomes.insert(id, step.clone());
            }
            return step;
        }

        // If already settled or pending at provider, replay deterministically
        if let Some(existing) = g.outcomes.get(&id).cloned() {
            return existing;
        }

        // Enforce authorize valid_until expiry (ADR-0007)
        if let ProviderInstruction::Authorize { valid_until, .. } = instruction
            && now >= *valid_until
        {
            let expired = ProviderReply::Declined("instruction expired".to_owned());
            g.recorded_params.insert(id.clone(), instruction.clone());
            g.outcomes.insert(id, expired.clone());
            return expired;
        }

        if let ProviderInstruction::Authorize { payment_method, .. } = instruction
            && let Some(def) = g.method_defaults.get(payment_method).cloned()
        {
            if matches!(
                def,
                ProviderReply::Accepted | ProviderReply::Declined(_) | ProviderReply::Pending
            ) {
                g.recorded_params.insert(id.clone(), instruction.clone());
                g.outcomes.insert(id, def.clone());
            }
            return def;
        }

        g.recorded_params.insert(id.clone(), instruction.clone());
        g.outcomes.insert(id, ProviderReply::Accepted);
        ProviderReply::Accepted
    }

    async fn inquire(&self, instruction_id: &str) -> ProviderReply {
        let mut g = self.inner.lock().unwrap();
        if let Some(q) = g.instruction_scripts.get_mut(instruction_id)
            && let Some(step) = q.pop_front()
        {
            if matches!(
                step,
                ProviderReply::Accepted | ProviderReply::Declined(_) | ProviderReply::Pending
            ) {
                g.outcomes.insert(instruction_id.to_owned(), step.clone());
            }
            return step;
        }
        g.outcomes
            .get(instruction_id)
            .cloned()
            .unwrap_or(ProviderReply::NotFound)
    }
}

// --- Shipping ---

#[derive(Default, Clone)]
struct MemShippingState {
    rev: u64,
    next_evt_seq: u64,
    shipments: HashMap<String, Shipment>,
    requests: HashMap<(String, String), ShpRequestRecord>,
    handled_events: HashSet<String>,
    escalations: Vec<ShippingEscalation>,
    outbox: VecDeque<(String, ShippingEvent)>,
}

#[derive(Clone)]
struct MemShippingStore {
    state: Arc<Mutex<MemShippingState>>,
    injected_conflicts: Arc<AtomicUsize>,
}

impl Default for MemShippingStore {
    fn default() -> Self {
        Self {
            state: Arc::new(Mutex::new(MemShippingState {
                rev: 0,
                next_evt_seq: 1,
                ..Default::default()
            })),
            injected_conflicts: Arc::new(AtomicUsize::new(0)),
        }
    }
}

impl MemShippingStore {
    fn drain_outbox(&self) -> Vec<BusMessage> {
        let mut g = self.state.lock().unwrap();
        if g.outbox.is_empty() {
            return Vec::new();
        }
        let mut out = Vec::with_capacity(g.outbox.len());
        while let Some((id, evt)) = g.outbox.pop_front() {
            let enc = shp_events::encode_outgoing(&evt, id).expect("encode shipping event");
            out.push(BusMessage {
                topic: enc.topic,
                payload: enc.payload,
            });
        }
        g.rev += 1;
        out
    }

    fn shipment(&self, order_number: &str) -> Option<Shipment> {
        self.state
            .lock()
            .unwrap()
            .shipments
            .get(order_number)
            .cloned()
    }

    fn escalations(&self) -> Vec<ShippingEscalation> {
        self.state.lock().unwrap().escalations.clone()
    }
}

struct MemShippingTx {
    store: MemShippingStore,
    staged: MemShippingState,
}

#[async_trait]
impl ShippingStore for MemShippingStore {
    type Tx = MemShippingTx;

    async fn begin(&self) -> Result<Self::Tx, CommitError> {
        let staged = self.state.lock().unwrap().clone();
        Ok(MemShippingTx {
            store: self.clone(),
            staged,
        })
    }

    async fn list_awaiting_picking(
        &self,
        now: DateTime<Utc>,
    ) -> Result<Vec<Shipment>, CommitError> {
        let g = self.state.lock().unwrap();
        let mut list: Vec<Shipment> = g
            .shipments
            .values()
            .filter(|s| matches!(s.stage, ShipmentStage::AwaitingPicking) && s.order_cut_off <= now)
            .cloned()
            .collect();
        list.sort_by(|a, b| {
            a.delivery_date
                .cmp(&b.delivery_date)
                .then_with(|| a.order_number.cmp(&b.order_number))
        });
        Ok(list)
    }

    async fn query_carrier_shipments(
        &self,
        query: &CarrierShipmentsQuery,
    ) -> Result<ShpPageResult<CarrierShipmentSummary>, CommitError> {
        let shipments: Vec<Shipment> = self
            .state
            .lock()
            .unwrap()
            .shipments
            .values()
            .cloned()
            .collect();
        Ok(list_carrier_shipments(&shipments, query))
    }
}

fn shipment_tracking_number(s: &Shipment) -> Option<&str> {
    match &s.stage {
        ShipmentStage::Dispatched {
            tracking_number, ..
        }
        | ShipmentStage::Delivered {
            tracking_number, ..
        }
        | ShipmentStage::DeliveryFailed {
            tracking_number, ..
        } => Some(tracking_number.as_str()),
        _ => None,
    }
}

#[async_trait]
impl ShippingTx for MemShippingTx {
    async fn lookup_request(
        &mut self,
        requester: &str,
        request_id: &str,
    ) -> Result<Option<ShpRequestRecord>, CommitError> {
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
        let key = (requester.to_owned(), request_id.to_owned());
        if self.staged.requests.contains_key(&key) {
            return Err(CommitError::Conflict);
        }
        self.staged.requests.insert(
            key,
            ShpRequestRecord {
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

    async fn load_shipment(&mut self, order_number: &str) -> Result<Option<Shipment>, CommitError> {
        Ok(self.staged.shipments.get(order_number).cloned())
    }

    async fn insert_shipment(&mut self, shipment: &Shipment) -> Result<(), CommitError> {
        if self.staged.shipments.contains_key(&shipment.order_number) {
            return Err(CommitError::Conflict);
        }
        if let Some(tn) = shipment_tracking_number(shipment)
            && self
                .is_tracking_number_taken_by_other(tn, &shipment.order_number)
                .await?
        {
            return Err(CommitError::Conflict);
        }
        self.staged
            .shipments
            .insert(shipment.order_number.clone(), shipment.clone());
        Ok(())
    }

    async fn update_shipment(
        &mut self,
        shipment: &Shipment,
        expected_version: i32,
    ) -> Result<(), CommitError> {
        if self
            .staged
            .shipments
            .get(&shipment.order_number)
            .map(|s| s.version)
            != Some(expected_version)
        {
            return Err(CommitError::Conflict);
        }
        if let Some(tn) = shipment_tracking_number(shipment)
            && self
                .is_tracking_number_taken_by_other(tn, &shipment.order_number)
                .await?
        {
            return Err(CommitError::Conflict);
        }
        self.staged
            .shipments
            .insert(shipment.order_number.clone(), shipment.clone());
        Ok(())
    }

    async fn is_tracking_number_taken_by_other(
        &mut self,
        tracking_number: &str,
        order_number: &str,
    ) -> Result<bool, CommitError> {
        let taken = self.staged.shipments.values().any(|s| {
            s.order_number != order_number && shipment_tracking_number(s) == Some(tracking_number)
        });
        Ok(taken)
    }

    async fn record_escalation_once(
        &mut self,
        escalation: &ShippingEscalation,
    ) -> Result<(), CommitError> {
        let exists = self
            .staged
            .escalations
            .iter()
            .any(|e| e.kind == escalation.kind && e.order_number == escalation.order_number);
        if !exists {
            self.staged.escalations.push(escalation.clone());
        }
        Ok(())
    }

    async fn append_events(
        &mut self,
        events: &[ShippingEvent],
        _recorded_at: DateTime<Utc>,
    ) -> Result<(), CommitError> {
        for e in events {
            let id = format!("shp-evt-{}", self.staged.next_evt_seq);
            self.staged.next_evt_seq += 1;
            self.staged.outbox.push_back((id, e.clone()));
        }
        Ok(())
    }

    async fn commit(mut self) -> Result<(), CommitError> {
        if pop_conflict(&self.store.injected_conflicts) {
            return Err(CommitError::Conflict);
        }
        let mut g = self.store.state.lock().unwrap();
        if g.rev != self.staged.rev {
            return Err(CommitError::Conflict);
        }
        self.staged.rev += 1;
        *g = self.staged;
        Ok(())
    }
}

// --- Notifications ---

#[derive(Default, Clone)]
struct MemNotificationsState {
    rev: u64,
    next_pos: i64,
    recipients: HashMap<String, Recipient>,
    handled_events: HashSet<String>,
    known_email_ids: HashSet<String>,
    pending_emails: Vec<PendingEmail>,
    delivered_emails: Vec<PendingEmail>,
    given_up_emails: Vec<PendingEmail>,
}

#[derive(Clone)]
struct MemNotificationsStore {
    state: Arc<Mutex<MemNotificationsState>>,
    injected_conflicts: Arc<AtomicUsize>,
}

impl Default for MemNotificationsStore {
    fn default() -> Self {
        Self {
            state: Arc::new(Mutex::new(MemNotificationsState {
                rev: 0,
                next_pos: 1,
                ..Default::default()
            })),
            injected_conflicts: Arc::new(AtomicUsize::new(0)),
        }
    }
}

impl MemNotificationsStore {
    fn inject_conflicts(&self, count: usize) {
        self.injected_conflicts.store(count, AtomicOrdering::SeqCst);
    }

    fn delivered_kinds(&self, order_number: &str) -> Vec<String> {
        self.state
            .lock()
            .unwrap()
            .delivered_emails
            .iter()
            .filter(|e| e.order_number == order_number)
            .map(|e| e.kind.clone())
            .collect()
    }
}

struct MemNotificationsTx {
    store: MemNotificationsStore,
    staged: MemNotificationsState,
}

#[async_trait]
impl NotificationsStore for MemNotificationsStore {
    type Tx = MemNotificationsTx;

    async fn begin(&self) -> Result<Self::Tx, CommitError> {
        let staged = self.state.lock().unwrap().clone();
        Ok(MemNotificationsTx {
            store: self.clone(),
            staged,
        })
    }

    async fn list_pending_emails(&self) -> Result<Vec<PendingEmail>, CommitError> {
        Ok(self.state.lock().unwrap().pending_emails.clone())
    }

    async fn mark_email_delivered(
        &self,
        position: i64,
        attempts: i32,
        _now: DateTime<Utc>,
    ) -> Result<(), CommitError> {
        let mut g = self.state.lock().unwrap();
        if let Some(idx) = g.pending_emails.iter().position(|e| e.position == position) {
            let mut em = g.pending_emails.remove(idx);
            em.attempts = attempts;
            g.delivered_emails.push(em);
            g.rev += 1;
        }
        Ok(())
    }

    async fn mark_email_transient_failure(
        &self,
        position: i64,
        attempts: i32,
        next_attempt_at: DateTime<Utc>,
        _now: DateTime<Utc>,
        _reason: &str,
    ) -> Result<(), CommitError> {
        let mut g = self.state.lock().unwrap();
        if let Some(em) = g.pending_emails.iter_mut().find(|e| e.position == position) {
            em.attempts = attempts;
            em.next_attempt_at = next_attempt_at;
            g.rev += 1;
        }
        Ok(())
    }

    async fn mark_email_given_up(
        &self,
        position: i64,
        attempts: i32,
        _now: DateTime<Utc>,
        _reason: &str,
        _failure_kind: &'static str,
    ) -> Result<(), CommitError> {
        let mut g = self.state.lock().unwrap();
        if let Some(idx) = g.pending_emails.iter().position(|e| e.position == position) {
            let mut em = g.pending_emails.remove(idx);
            em.attempts = attempts;
            g.given_up_emails.push(em);
            g.rev += 1;
        }
        Ok(())
    }
}

#[async_trait]
impl NotificationsTx for MemNotificationsTx {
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

    async fn load_recipient(
        &mut self,
        order_number: &str,
    ) -> Result<Option<Recipient>, CommitError> {
        Ok(self.staged.recipients.get(order_number).cloned())
    }

    async fn upsert_recipient(
        &mut self,
        recipient: &Recipient,
        expected_version: Option<i32>,
    ) -> Result<(), CommitError> {
        let current_ver = self
            .staged
            .recipients
            .get(&recipient.order_number)
            .map(|r| r.version);
        if current_ver != expected_version {
            return Err(CommitError::Conflict);
        }
        self.staged
            .recipients
            .insert(recipient.order_number.clone(), recipient.clone());
        Ok(())
    }

    async fn enqueue_letters(
        &mut self,
        letters: &[NotificationLetter],
        recorded_at: DateTime<Utc>,
    ) -> Result<(), CommitError> {
        for l in letters {
            if !self.staged.known_email_ids.insert(l.id.clone()) {
                continue; // ON CONFLICT (id) DO NOTHING
            }
            let pos = self.staged.next_pos;
            self.staged.next_pos += 1;
            self.staged.pending_emails.push(PendingEmail {
                position: pos,
                id: l.id.clone(),
                order_number: l.order_number.clone(),
                kind: l.kind.as_str().to_owned(),
                recipient: l.recipient.clone(),
                subject: l.subject.clone(),
                body: l.body.clone(),
                attempts: 0,
                next_attempt_at: recorded_at,
            });
        }
        Ok(())
    }

    async fn commit(mut self) -> Result<(), CommitError> {
        if pop_conflict(&self.store.injected_conflicts) {
            return Err(CommitError::Conflict);
        }
        let mut g = self.store.state.lock().unwrap();
        if g.rev != self.staged.rev {
            return Err(CommitError::Conflict);
        }
        self.staged.rev += 1;
        *g = self.staged;
        Ok(())
    }
}

fn pop_conflict(counter: &AtomicUsize) -> bool {
    loop {
        let cur = counter.load(AtomicOrdering::SeqCst);
        if cur == 0 {
            return false;
        }
        if counter
            .compare_exchange(cur, cur - 1, AtomicOrdering::SeqCst, AtomicOrdering::SeqCst)
            .is_ok()
        {
            return true;
        }
    }
}

#[derive(Clone, Default)]
struct CapturingMailer(Arc<Mutex<Vec<EmailMessage>>>);

impl MailSender for CapturingMailer {
    async fn send(&self, email: &EmailMessage) -> Result<(), MailError> {
        self.0.lock().unwrap().push(email.clone());
        Ok(())
    }
}

// ============================================================================
// Unified InMemoryShop test harness
// ============================================================================

struct InMemoryShop {
    clock: ManualClock,
    router: Router,
    ordering_store: MemOrderingStore,
    billing_store: MemBillingStore,
    shipping_store: MemShippingStore,
    notifications_store: MemNotificationsStore,
    provider: ScriptedPaymentProvider,
    ordering: Arc<OrderingService<MemOrderingStore, ManualClock>>,
    billing: Arc<BillingService<MemBillingStore, ScriptedPaymentProvider, ManualClock>>,
    shipping: Arc<ShippingService<MemShippingStore, ManualClock>>,
    notifications: Arc<NotificationsService<MemNotificationsStore, CapturingMailer, ManualClock>>,
    bus: Mutex<VecDeque<BusMessage>>,
}

impl InMemoryShop {
    fn start(initial_time: DateTime<Utc>) -> Self {
        let clock = ManualClock::new(initial_time);
        let ordering_store = MemOrderingStore::default();
        let billing_store = MemBillingStore::default();
        let shipping_store = MemShippingStore::default();
        let notifications_store = MemNotificationsStore::default();
        let provider = ScriptedPaymentProvider::new(clock.clone());
        let mailer = CapturingMailer::default();

        let ordering = Arc::new(OrderingService::new(ordering_store.clone(), clock.clone()));
        let billing = Arc::new(BillingService::new(
            billing_store.clone(),
            provider.clone(),
            clock.clone(),
            60,
            10,
        ));
        let shipping = Arc::new(ShippingService::new(shipping_store.clone(), clock.clone()));
        let notifications = Arc::new(NotificationsService::new(
            notifications_store.clone(),
            mailer,
            clock.clone(),
            MailerConfig::default(),
        ));

        let router = Router::new()
            .merge(ordering_presentation::router::router(Arc::clone(&ordering)))
            .merge(billing_presentation::router::router(Arc::clone(&billing)))
            .merge(shipping_presentation::router::router(Arc::clone(&shipping)));

        Self {
            clock,
            router,
            ordering_store,
            billing_store,
            shipping_store,
            notifications_store,
            provider,
            ordering,
            billing,
            shipping,
            notifications,
            bus: Mutex::new(VecDeque::new()),
        }
    }

    async fn http(
        &self,
        method: Method,
        path: &str,
        headers: &[(&str, &str)],
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        let mut req_headers: Vec<(&str, &str)> = Vec::with_capacity(headers.len() + 1);
        let raw_body = match body {
            Some(val) => {
                req_headers.push(("content-type", "application/json"));
                serde_json::to_vec(&val).unwrap()
            }
            None => Vec::new(),
        };
        req_headers.extend_from_slice(headers);
        self.http_raw(method, path, &req_headers, raw_body).await
    }

    async fn http_raw(
        &self,
        method: Method,
        path: &str,
        headers: &[(&str, &str)],
        body: Vec<u8>,
    ) -> (StatusCode, Value) {
        let mut builder = Request::builder().method(method).uri(path);
        for (k, v) in headers {
            builder = builder.header(*k, *v);
        }
        let req = builder.body(Body::from(body)).unwrap();
        let resp = self.router.clone().oneshot(req).await.unwrap();
        let status = resp.status();
        let bytes = to_bytes(resp.into_body(), 256 * 1024).await.unwrap();
        let json: Value = serde_json::from_slice(&bytes).unwrap_or_else(|e| {
            panic!(
                "expected JSON response body (status {status}), got {:?}: {e}",
                String::from_utf8_lossy(&bytes)
            )
        });
        (status, json)
    }

    async fn deliver_bus_message(&self, msg: &BusMessage) {
        if ord_events::SUBSCRIBED_TOPICS.contains(&msg.topic) {
            let evt = ord_events::decode_incoming(msg.topic, msg.payload.as_bytes()).unwrap();
            self.ordering.handle_event(evt).await.unwrap();
        }
        if bil_events::SUBSCRIBED_TOPICS.contains(&msg.topic) {
            let evt = bil_events::decode_incoming(msg.topic, msg.payload.as_bytes()).unwrap();
            self.billing.handle_event(evt).await.unwrap();
        }
        if shp_events::SUBSCRIBED_TOPICS.contains(&msg.topic) {
            let evt = shp_events::decode_incoming(msg.topic, msg.payload.as_bytes()).unwrap();
            self.shipping.handle_event(evt).await.unwrap();
        }
        if ntf_events::SUBSCRIBED_TOPICS.contains(&msg.topic) {
            let evt = ntf_events::decode_incoming(msg.topic, msg.payload.as_bytes()).unwrap();
            self.notifications.handle_event(evt).await.unwrap();
        }
    }

    async fn settle(&self) {
        for _ in 0..64 {
            let mut published = 0usize;
            {
                let mut bus = self.bus.lock().unwrap();
                for m in self.ordering_store.drain_outbox() {
                    bus.push_back(m);
                    published += 1;
                }
                for m in self.billing_store.drain_outbox() {
                    bus.push_back(m);
                    published += 1;
                }
                for m in self.shipping_store.drain_outbox() {
                    bus.push_back(m);
                    published += 1;
                }
            }

            let mut delivered = 0usize;
            loop {
                let next = self.bus.lock().unwrap().pop_front();
                let Some(msg) = next else {
                    break;
                };
                self.deliver_bus_message(&msg).await;
                delivered += 1;
            }

            let mailed = self.notifications.drain_mail().await.unwrap();
            if published + delivered + mailed == 0 {
                return;
            }
        }
        panic!("in-memory event settlement exceeded 64 rounds");
    }

    async fn run_scheduled(&self) {
        self.billing.run_scheduled_tasks().await.unwrap();
        self.settle().await;
    }
}

fn ts(s: &str) -> DateTime<Utc> {
    clock::parse_rfc3339_utc(s).unwrap()
}

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

async fn seed_catalogue_from_fixtures(shop: &InMemoryShop, merchandiser_id: &str) {
    let raw = fs::read_to_string(repo_root().join("tests/fixtures/catalogue.json")).unwrap();
    let cat: Value = serde_json::from_str(&raw).unwrap();
    for (idx, p) in cat["products"].as_array().unwrap().iter().enumerate() {
        let key = format!("CAT-{}", idx + 1);
        let (status, _) = shop
            .http(
                Method::POST,
                "/ordering/products",
                &[
                    ("x-merchandiser-id", merchandiser_id),
                    ("idempotency-key", &key),
                ],
                Some(p.clone()),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED);
    }
}

async fn setup_single_order(shop: &InMemoryShop) {
    let (s_prod, _) = shop
        .http(
            Method::POST,
            "/ordering/products",
            &[("x-merchandiser-id", "M-1"), ("idempotency-key", "P-1")],
            Some(json!({
                "code": "OIL-OLIV-1L",
                "name": "Olive oil",
                "selling_method": "unit",
                "price_cents": 890
            })),
        )
        .await;
    assert_eq!(s_prod, StatusCode::CREATED);
    let (s_ord, _) = shop
        .http(
            Method::POST,
            "/ordering/orders",
            &[
                ("x-customer-id", "CUST-1"),
                ("x-customer-email", "ada@example.com"),
                ("idempotency-key", "ORD-1"),
            ],
            Some(json!({
                "delivery_date": "2026-03-04",
                "delivery_address": {
                    "recipient_name": "Ada",
                    "street_and_number": "12 High St",
                    "city": "London",
                    "postcode": "SW1A 1AA"
                },
                "lines": [{"product_code": "OIL-OLIV-1L", "requested_quantity": {"pieces": 2}}]
            })),
        )
        .await;
    assert_eq!(s_ord, StatusCode::CREATED);
    shop.settle().await;
}

// ============================================================================
// 1. Full Worked Example & Delivery Note End-to-End Tests
// ============================================================================

#[tokio::test]
async fn full_worked_example_end_to_end_across_all_four_contexts() {
    let fixtures_dir = repo_root().join("tests/fixtures");
    let actors: Value =
        serde_json::from_str(&fs::read_to_string(fixtures_dir.join("actors.json")).unwrap())
            .unwrap();
    let wx: Value = serde_json::from_str(
        &fs::read_to_string(fixtures_dir.join("worked-example-order.json")).unwrap(),
    )
    .unwrap();

    let customer_id = actors["customer"]["sub"].as_str().unwrap();
    let customer_email = actors["customer"]["email"].as_str().unwrap();
    let merchandiser_id = actors["merchandiser"]["sub"].as_str().unwrap();
    let picker_id = actors["picker"]["sub"].as_str().unwrap();
    let carrier_id = actors["carrier"]["sub"].as_str().unwrap();

    let shop = InMemoryShop::start(ts(wx["placed_at"].as_str().unwrap()));
    seed_catalogue_from_fixtures(&shop, merchandiser_id).await;

    shop.provider.script_method(
        "pm-1",
        ProviderReply::Declined("insufficient funds".to_owned()),
    );

    // 1. Place order (UC-001)
    let (status, placed) = shop
        .http(
            Method::POST,
            "/ordering/orders",
            &[
                ("x-customer-id", customer_id),
                ("x-customer-email", customer_email),
                (
                    "idempotency-key",
                    wx["request_identifier"].as_str().unwrap(),
                ),
            ],
            Some(wx["order_request"].clone()),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(
        placed["order_number"],
        wx["expected_placement"]["order_number"]
    );
    assert_eq!(
        placed["estimated_total_cents"],
        wx["expected_placement"]["estimated_total_cents"]
    );
    assert_eq!(
        placed["maximum_total_cents"],
        wx["expected_placement"]["maximum_total_cents"]
    );
    shop.settle().await;

    // 2. First payment attempt declined -> order stays awaiting-payment, 2 notification emails sent
    shop.clock.set(ts("2026-03-02T10:16:00Z"));
    let (status, att1) = shop
        .http(
            Method::POST,
            "/billing/payments/O-1001/attempts",
            &[("x-customer-id", customer_id), ("idempotency-key", "PAY-1")],
            Some(json!({"payment_method": "pm-1"})),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(att1["attempt_status"], "declined");
    assert_eq!(att1["decline_reason"], "insufficient funds");
    shop.settle().await;

    // 3. Second payment attempt authorized -> order confirmed -> shipment awaiting picking
    shop.clock.set(ts("2026-03-02T10:17:00Z"));
    let (status, att2) = shop
        .http(
            Method::POST,
            "/billing/payments/O-1001/attempts",
            &[("x-customer-id", customer_id), ("idempotency-key", "PAY-2")],
            Some(json!({"payment_method": "pm-2"})),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(att2["attempt_status"], "authorized");
    assert_eq!(att2["authorized_cents"], 2491);
    shop.settle().await;

    // Picking before cut-off is refused with 409 order-cut-off-not-reached (BR-SHP-002)
    let (status, early_pick) = shop
        .http(
            Method::PUT,
            "/shipping/shipments/O-1001/picking-result",
            &[
                ("x-picker-id", picker_id),
                ("idempotency-key", "PICK-EARLY"),
            ],
            Some(wx["picking_result"].clone()),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(early_pick["refusal"], "order-cut-off-not-reached");

    // 4. Advance past cut-off -> view picking list (UC-005) & pick shipment (UC-006)
    shop.clock.set(ts("2026-03-04T07:40:00Z"));
    let (status, pick_list) = shop
        .http(
            Method::GET,
            "/shipping/picking-list",
            &[("x-picker-id", picker_id)],
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(pick_list["shipments"].as_array().unwrap().len(), 1);

    let (status, picked) = shop
        .http(
            Method::PUT,
            "/shipping/shipments/O-1001/picking-result",
            &[("x-picker-id", picker_id), ("idempotency-key", "PICK-1")],
            Some(wx["picking_result"].clone()),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(picked["shipment_stage"], "picked");
    shop.settle().await;

    // 5. Dispatch (UC-007) & Delivery outcome (UC-008)
    shop.clock.set(ts("2026-03-04T08:30:00Z"));
    let (status, disp) = shop
        .http(
            Method::PUT,
            "/shipping/shipments/O-1001/dispatch",
            &[("x-carrier-id", carrier_id)],
            Some(wx["dispatch"].clone()),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(disp["tracking_number"], "TRACK-22");
    shop.settle().await;

    shop.clock.set(ts("2026-03-04T11:20:00Z"));
    let (status, deliv) = shop
        .http(
            Method::PUT,
            "/shipping/shipments/O-1001/delivery-outcome",
            &[("x-carrier-id", carrier_id)],
            Some(wx["delivery"].clone()),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(deliv["shipment_stage"], "delivered");
    shop.settle().await;

    // 6. Line refund (UC-009) -> Billing payout -> RefundPaid
    shop.clock.set(ts("2026-03-05T09:00:00Z"));
    let (status, refund) = shop
        .http(
            Method::POST,
            "/ordering/orders/O-1001/line-refunds",
            &[
                ("x-customer-id", customer_id),
                ("idempotency-key", "REF-REQ-1"),
            ],
            Some(json!({
                "product_code": wx["line_refund"]["product_code"],
                "reason": wx["line_refund"]["reason"],
            })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(refund["reference"], wx["line_refund"]["expected_reference"]);
    assert_eq!(
        refund["amount_cents"],
        wx["line_refund"]["expected_amount_cents"]
    );
    shop.settle().await;

    // 7. Track order (UC-010) & verify all 7 notification letters composed & delivered in order
    let (status, view) = shop
        .http(
            Method::GET,
            "/ordering/orders/O-1001",
            &[("x-customer-id", customer_id)],
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(view["stage"], "delivered");
    assert_eq!(
        view["totals"]["final_total_cents"],
        wx["expected_finalization"]["final_total_cents"]
    );
    assert_eq!(view["payment"]["status"], "captured");
    assert_eq!(view["payment"]["captured_cents"], 2379);
    assert_eq!(view["payment"]["released_cents"], 112);
    assert_eq!(view["refunds"][0]["stage"], "paid");

    assert_eq!(
        shop.notifications_store.delivered_kinds("O-1001"),
        vec![
            "awaiting-payment",
            "attempt-declined",
            "confirmed",
            "total-finalized",
            "dispatched",
            "delivered",
            "refunded",
        ]
    );
}

#[tokio::test]
async fn optional_delivery_note_propagates_to_order_view_and_shipping_picking_list() {
    let shop = InMemoryShop::start(ts("2026-03-02T10:15:00Z"));
    seed_catalogue_from_fixtures(&shop, "M-1").await;

    let (status, placed) = shop
        .http(
            Method::POST,
            "/ordering/orders",
            &[
                ("x-customer-id", "CUST-1"),
                ("x-customer-email", "ada@example.com"),
                ("idempotency-key", "ORD-NOTE"),
            ],
            Some(json!({
                "delivery_date": "2026-03-04",
                "delivery_address": {
                    "recipient_name": "Ada",
                    "street_and_number": "12 High St",
                    "city": "London",
                    "postcode": "SW1A 1AA"
                },
                "delivery_note": "Leave by the back gate",
                "lines": [{"product_code": "OIL-OLIV-1L", "requested_quantity": {"pieces": 2}}]
            })),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED);
    assert_eq!(placed["delivery_note"], "Leave by the back gate");
    shop.settle().await;

    let (_, tracked) = shop
        .http(
            Method::GET,
            "/ordering/orders/O-1001",
            &[("x-customer-id", "CUST-1")],
            None,
        )
        .await;
    assert_eq!(tracked["delivery_note"], "Leave by the back gate");

    let (status, _) = shop
        .http(
            Method::POST,
            "/billing/payments/O-1001/attempts",
            &[("x-customer-id", "CUST-1"), ("idempotency-key", "PAY-NOTE")],
            Some(json!({"payment_method": "pm-1"})),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED);
    shop.settle().await;

    shop.clock.set(ts("2026-03-04T07:40:00Z"));
    let (status, pick_list) = shop
        .http(
            Method::GET,
            "/shipping/picking-list",
            &[("x-picker-id", "P-1")],
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        pick_list["shipments"][0]["delivery_note"],
        "Leave by the back gate"
    );
}

// ============================================================================
// 2. Optimistic Concurrency (`rev` & Conflict Injection) Tests
// ============================================================================

#[tokio::test]
async fn optimistic_concurrency_rejects_interleaved_tx_and_exercises_command_and_reaction_retries()
{
    let shop = InMemoryShop::start(ts("2026-03-02T10:15:00Z"));

    // 1. Two interleaved transactions on MemOrderingStore: tx1 commits, stale tx2 fails with Conflict
    let mut tx1 = shop.ordering_store.begin().await.unwrap();
    let mut tx2 = shop.ordering_store.begin().await.unwrap();
    let _ = tx1.next_order_number().await.unwrap();
    let _ = tx2.next_order_number().await.unwrap();
    assert_eq!(tx1.commit().await, Ok(()));
    assert_eq!(tx2.commit().await, Err(CommitError::Conflict));

    // 2. command::once retries up to 3 attempts: 2 injected conflicts -> succeeds on attempt 3
    shop.ordering_store.inject_conflicts(2);
    let (s_ok, _) = shop
        .http(
            Method::POST,
            "/ordering/products",
            &[
                ("x-merchandiser-id", "M-1"),
                ("idempotency-key", "RETRY-OK"),
            ],
            Some(json!({
                "code": "OIL-OLIV-1L",
                "name": "Olive oil",
                "selling_method": "unit",
                "price_cents": 890
            })),
        )
        .await;
    assert_eq!(s_ok, StatusCode::CREATED);

    // 3. 3 injected conflicts exhaust max_attempts=3 -> 503 ordering-unavailable
    shop.ordering_store.inject_conflicts(3);
    let (s_503, b_503) = shop
        .http(
            Method::POST,
            "/ordering/products",
            &[
                ("x-merchandiser-id", "M-1"),
                ("idempotency-key", "RETRY-503"),
            ],
            Some(json!({
                "code": "PEAR-CONF",
                "name": "Pears",
                "selling_method": "weighed",
                "price_cents": 201
            })),
        )
        .await;
    assert_eq!(s_503, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(b_503["refusal"], "ordering-unavailable");

    // 4. reaction::once retries on transient conflict during event handling
    shop.notifications_store.inject_conflicts(2);
    let (raw_placed, _) = {
        let p = repo_root().join("contracts/samples/events/ordering.order-placed.json");
        let s = fs::read_to_string(p).unwrap();
        let v: Value = serde_json::from_str(&s).unwrap();
        (s, v)
    };
    let evt = ntf_events::decode_incoming("ordering.order-placed", raw_placed.as_bytes()).unwrap();
    assert_eq!(shop.notifications.handle_event(evt).await, Ok(()));
}

// ============================================================================
// 3. Exhaustive Idempotence (BR-GEN-001 Rows 1-7 across all commands) & BR-GEN-002 Isolation
// ============================================================================

#[tokio::test]
async fn exhaustive_idempotence_cross_op_conflicts_br_gen_001_rows_and_br_gen_002_isolation() {
    let shop = InMemoryShop::start(ts("2026-03-02T10:15:00Z"));

    // Unified refusal priority: 401 > 400 blank key > 415 unsupported media-type > 400 unreadable
    let (s401, b401) = shop
        .http_raw(
            Method::POST,
            "/ordering/orders",
            &[("content-type", "text/plain")],
            b"{bad".to_vec(),
        )
        .await;
    assert_eq!(
        (s401, b401["refusal"].as_str()),
        (StatusCode::UNAUTHORIZED, Some("requester-not-identified"))
    );

    let (s400, b400) = shop
        .http_raw(
            Method::POST,
            "/ordering/orders",
            &[
                ("x-customer-id", "CUST-1"),
                ("x-customer-email", "ada@example.com"),
                ("idempotency-key", "  "),
                ("content-type", "text/plain"),
            ],
            b"{bad".to_vec(),
        )
        .await;
    assert_eq!(
        (s400, b400["refusal"].as_str()),
        (StatusCode::BAD_REQUEST, Some("request-identifier-blank"))
    );

    let (s415, b415) = shop
        .http_raw(
            Method::POST,
            "/ordering/orders",
            &[
                ("x-customer-id", "CUST-1"),
                ("x-customer-email", "ada@example.com"),
                ("idempotency-key", "K-415"),
                ("content-type", "text/plain"),
            ],
            b"{bad".to_vec(),
        )
        .await;
    assert_eq!(
        (s415, b415["refusal"].as_str()),
        (
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            Some("unsupported-media-type")
        )
    );

    // Catalogue commands UC-011, UC-012, UC-013: replay identical -> 201/200; mutated payload -> 409
    let prod_body = json!({"code": "OIL-OLIV-1L", "name": "Olive oil", "selling_method": "unit", "price_cents": 890});
    let (s_add1, r_add1) = shop
        .http(
            Method::POST,
            "/ordering/products",
            &[("x-merchandiser-id", "M-1"), ("idempotency-key", "K-ADD")],
            Some(prod_body.clone()),
        )
        .await;
    let (s_add2, r_add2) = shop
        .http(
            Method::POST,
            "/ordering/products",
            &[("x-merchandiser-id", "M-1"), ("idempotency-key", "K-ADD")],
            Some(prod_body),
        )
        .await;
    assert_eq!(
        (s_add1, s_add2, r_add1),
        (StatusCode::CREATED, StatusCode::CREATED, r_add2)
    );
    let (s_add_conf, b_add_conf) = shop
        .http(
            Method::POST,
            "/ordering/products",
            &[("x-merchandiser-id", "M-1"), ("idempotency-key", "K-ADD")],
            Some(json!({"code": "OIL-OLIV-1L", "name": "Different", "selling_method": "unit", "price_cents": 890})),
        )
        .await;
    assert_eq!(
        (s_add_conf, b_add_conf["refusal"].as_str()),
        (StatusCode::CONFLICT, Some("request-identifier-conflict"))
    );

    // Add second weighed product for picking/refund tests
    shop.http(
        Method::POST,
        "/ordering/products",
        &[("x-merchandiser-id", "M-1"), ("idempotency-key", "K-ADD-PEAR")],
        Some(json!({"code": "PEAR-CONF", "name": "Pears", "selling_method": "weighed", "price_cents": 201})),
    )
    .await;

    // UC-013 change offer status: replay -> 200; different status -> 409; then restore on-offer
    let (s_off1, _) = shop
        .http(
            Method::PUT,
            "/ordering/products/PEAR-CONF/offer-status",
            &[("x-merchandiser-id", "M-1"), ("idempotency-key", "K-OFFER")],
            Some(json!({"offer_status": "withdrawn"})),
        )
        .await;
    let (s_off2, _) = shop
        .http(
            Method::PUT,
            "/ordering/products/PEAR-CONF/offer-status",
            &[("x-merchandiser-id", "M-1"), ("idempotency-key", "K-OFFER")],
            Some(json!({"offer_status": "withdrawn"})),
        )
        .await;
    assert_eq!((s_off1, s_off2), (StatusCode::OK, StatusCode::OK));
    let (s_off_conf, _) = shop
        .http(
            Method::PUT,
            "/ordering/products/PEAR-CONF/offer-status",
            &[("x-merchandiser-id", "M-1"), ("idempotency-key", "K-OFFER")],
            Some(json!({"offer_status": "on-offer"})),
        )
        .await;
    assert_eq!(s_off_conf, StatusCode::CONFLICT);
    shop.http(
        Method::PUT,
        "/ordering/products/PEAR-CONF/offer-status",
        &[
            ("x-merchandiser-id", "M-1"),
            ("idempotency-key", "K-OFFER-ON"),
        ],
        Some(json!({"offer_status": "on-offer"})),
    )
    .await;

    // UC-001 Place order: omitted delivery_note vs explicit null replays 201; non-null note conflicts 409;
    // and post-reprice replay (UC-012) still returns original agreed_price_cents!
    let ord_omitted = json!({
        "delivery_date": "2026-03-04",
        "delivery_address": {"recipient_name": "Ada", "street_and_number": "12 High St", "city": "London", "postcode": "SW1A 1AA"},
        "lines": [
            {"product_code": "PEAR-CONF", "requested_quantity": {"grams": 500}},
            {"product_code": "OIL-OLIV-1L", "requested_quantity": {"pieces": 2}}
        ]
    });
    let mut ord_null = ord_omitted.clone();
    ord_null["delivery_note"] = Value::Null;
    let mut ord_with_note = ord_omitted.clone();
    ord_with_note["delivery_note"] = json!("Ring bell");

    let (s_ord1, r_ord1) = shop
        .http(
            Method::POST,
            "/ordering/orders",
            &[
                ("x-customer-id", "CUST-1"),
                ("x-customer-email", "ada@example.com"),
                ("idempotency-key", "K-ORD-1"),
            ],
            Some(ord_omitted.clone()),
        )
        .await;
    let (s_ord_null, r_ord_null) = shop
        .http(
            Method::POST,
            "/ordering/orders",
            &[
                ("x-customer-id", "CUST-1"),
                ("x-customer-email", "ada@example.com"),
                ("idempotency-key", "K-ORD-1"),
            ],
            Some(ord_null),
        )
        .await;
    assert_eq!(
        (s_ord1, s_ord_null, &r_ord1),
        (StatusCode::CREATED, StatusCode::CREATED, &r_ord_null)
    );

    let (s_ord_note_conf, _) = shop
        .http(
            Method::POST,
            "/ordering/orders",
            &[
                ("x-customer-id", "CUST-1"),
                ("x-customer-email", "ada@example.com"),
                ("idempotency-key", "K-ORD-1"),
            ],
            Some(ord_with_note),
        )
        .await;
    assert_eq!(s_ord_note_conf, StatusCode::CONFLICT);

    // UC-012 set price: replay -> 200; mutated price -> 409; then replay K-ORD-1 -> still original 890 agreed_price_cents!
    let (s_pr1, _) = shop
        .http(
            Method::PUT,
            "/ordering/products/OIL-OLIV-1L/price",
            &[("x-merchandiser-id", "M-1"), ("idempotency-key", "K-PRICE")],
            Some(json!({"price_cents": 990})),
        )
        .await;
    let (s_pr2, _) = shop
        .http(
            Method::PUT,
            "/ordering/products/OIL-OLIV-1L/price",
            &[("x-merchandiser-id", "M-1"), ("idempotency-key", "K-PRICE")],
            Some(json!({"price_cents": 990})),
        )
        .await;
    let (s_pr_conf, _) = shop
        .http(
            Method::PUT,
            "/ordering/products/OIL-OLIV-1L/price",
            &[("x-merchandiser-id", "M-1"), ("idempotency-key", "K-PRICE")],
            Some(json!({"price_cents": 1050})),
        )
        .await;
    assert_eq!(
        (s_pr1, s_pr2, s_pr_conf),
        (StatusCode::OK, StatusCode::OK, StatusCode::CONFLICT)
    );

    let (s_reprice_replay, r_reprice_replay) = shop
        .http(
            Method::POST,
            "/ordering/orders",
            &[
                ("x-customer-id", "CUST-1"),
                ("x-customer-email", "ada@example.com"),
                ("idempotency-key", "K-ORD-1"),
            ],
            Some(ord_omitted.clone()),
        )
        .await;
    assert_eq!(
        (s_reprice_replay, r_reprice_replay),
        (StatusCode::CREATED, r_ord1)
    );

    // Cross-operation Idempotency-Key reuse: reusing K-ORD-1 on PUT /cancellation -> 409 request-identifier-conflict
    let (s_cross_op, b_cross_op) = shop
        .http(
            Method::PUT,
            "/ordering/orders/O-1001/cancellation",
            &[("x-customer-id", "CUST-1"), ("idempotency-key", "K-ORD-1")],
            None,
        )
        .await;
    assert_eq!(
        (s_cross_op, b_cross_op["refusal"].as_str()),
        (StatusCode::CONFLICT, Some("request-identifier-conflict"))
    );

    // BR-GEN-001 Row 4: UC-002 404 payment-pending BEFORE OrderPlaced settles at Billing MUST NOT consume Idempotency-Key!
    let (s_pre_settle, b_pre_settle) = shop
        .http(
            Method::POST,
            "/billing/payments/O-1001/attempts",
            &[("x-customer-id", "CUST-1"), ("idempotency-key", "K-PAY-1")],
            Some(json!({"payment_method": "pm-1"})),
        )
        .await;
    assert_eq!(
        (s_pre_settle, b_pre_settle["refusal"].as_str()),
        (StatusCode::NOT_FOUND, Some("payment-pending"))
    );

    shop.settle().await;

    // BR-GEN-002 cross-customer isolation on UC-10 (track), UC-002 (pay), and UC-003 (cancel) before settlement
    let (s_iso_track, b_iso_track) = shop
        .http(
            Method::GET,
            "/ordering/orders/O-1001",
            &[("x-customer-id", "CUST-2")],
            None,
        )
        .await;
    assert_eq!(
        (s_iso_track, b_iso_track["refusal"].as_str()),
        (StatusCode::NOT_FOUND, Some("order-not-found"))
    );

    let (s_iso_pay, b_iso_pay) = shop
        .http(
            Method::POST,
            "/billing/payments/O-1001/attempts",
            &[
                ("x-customer-id", "CUST-2"),
                ("idempotency-key", "CUST2-PAY"),
            ],
            Some(json!({"payment_method": "pm-1"})),
        )
        .await;
    assert_eq!(
        (s_iso_pay, b_iso_pay["refusal"].as_str()),
        (StatusCode::NOT_FOUND, Some("payment-pending"))
    );

    let (s_iso_cancel, b_iso_cancel) = shop
        .http(
            Method::PUT,
            "/ordering/orders/O-1001/cancellation",
            &[
                ("x-customer-id", "CUST-2"),
                ("idempotency-key", "CUST2-CAN"),
            ],
            None,
        )
        .await;
    assert_eq!(
        (s_iso_cancel, b_iso_cancel["refusal"].as_str()),
        (StatusCode::NOT_FOUND, Some("order-not-found"))
    );

    // Place O-1002 to test UC-003 cancel idempotence (replay 200; cross-order reuse 409)
    let (s_o2, _) = shop
        .http(
            Method::POST,
            "/ordering/orders",
            &[
                ("x-customer-id", "CUST-1"),
                ("x-customer-email", "ada@example.com"),
                ("idempotency-key", "K-ORD-2"),
            ],
            Some(ord_omitted),
        )
        .await;
    assert_eq!(s_o2, StatusCode::CREATED);
    let (s_can1, r_can1) = shop
        .http(
            Method::PUT,
            "/ordering/orders/O-1002/cancellation",
            &[("x-customer-id", "CUST-1"), ("idempotency-key", "K-CAN-2")],
            None,
        )
        .await;
    let (s_can2, r_can2) = shop
        .http(
            Method::PUT,
            "/ordering/orders/O-1002/cancellation",
            &[("x-customer-id", "CUST-1"), ("idempotency-key", "K-CAN-2")],
            None,
        )
        .await;
    let (s_can_conf, _) = shop
        .http(
            Method::PUT,
            "/ordering/orders/O-1001/cancellation",
            &[("x-customer-id", "CUST-1"), ("idempotency-key", "K-CAN-2")],
            None,
        )
        .await;
    assert_eq!(
        (s_can1, s_can2, r_can1, s_can_conf),
        (StatusCode::OK, StatusCode::OK, r_can2, StatusCode::CONFLICT)
    );
    shop.settle().await;

    // BR-GEN-001 Row 3: K-PAY-1 (preserved after 404) starts 202 processing -> replay 202 -> reconcile -> replay 201, with ONLY 1 provider instruct call!
    shop.provider.script_instruction(
        "ATT-O-1001-1",
        vec![ProviderReply::Pending, ProviderReply::Accepted],
    );
    let calls_before = shop.provider.call_count();
    let (sp1, bp1) = shop
        .http(
            Method::POST,
            "/billing/payments/O-1001/attempts",
            &[("x-customer-id", "CUST-1"), ("idempotency-key", "K-PAY-1")],
            Some(json!({"payment_method": "pm-1"})),
        )
        .await;
    let (sp2, bp2) = shop
        .http(
            Method::POST,
            "/billing/payments/O-1001/attempts",
            &[("x-customer-id", "CUST-1"), ("idempotency-key", "K-PAY-1")],
            Some(json!({"payment_method": "pm-1"})),
        )
        .await;
    assert_eq!(
        (
            sp1,
            sp2,
            bp1["attempt_status"].as_str(),
            bp2["attempt_status"].as_str()
        ),
        (
            StatusCode::ACCEPTED,
            StatusCode::ACCEPTED,
            Some("processing"),
            Some("processing")
        )
    );
    let (sp_conf, _) = shop
        .http(
            Method::POST,
            "/billing/payments/O-1001/attempts",
            &[("x-customer-id", "CUST-1"), ("idempotency-key", "K-PAY-1")],
            Some(json!({"payment_method": "pm-other"})),
        )
        .await;
    assert_eq!(sp_conf, StatusCode::CONFLICT);

    shop.run_scheduled().await;
    let (sp3, bp3) = shop
        .http(
            Method::POST,
            "/billing/payments/O-1001/attempts",
            &[("x-customer-id", "CUST-1"), ("idempotency-key", "K-PAY-1")],
            Some(json!({"payment_method": "pm-1"})),
        )
        .await;
    assert_eq!(
        (sp3, bp3["attempt_status"].as_str()),
        (StatusCode::CREATED, Some("authorized"))
    );
    assert_eq!(shop.provider.call_count() - calls_before, 1);

    // UC-006 Pick shipment: line-order-insensitive replay -> 200; mutated weight -> 409
    shop.clock.set(ts("2026-03-04T07:40:00Z"));
    let (s_pk1, r_pk1) = shop
        .http(
            Method::PUT,
            "/shipping/shipments/O-1001/picking-result",
            &[("x-picker-id", "P-1"), ("idempotency-key", "K-PICK-1")],
            Some(json!({"lines": [
                {"product_code": "PEAR-CONF", "picked_quantity": {"grams": 500}},
                {"product_code": "OIL-OLIV-1L", "picked_quantity": {"pieces": 2}}
            ]})),
        )
        .await;
    let (s_pk2, r_pk2) = shop
        .http(
            Method::PUT,
            "/shipping/shipments/O-1001/picking-result",
            &[("x-picker-id", "P-1"), ("idempotency-key", "K-PICK-1")],
            Some(json!({"lines": [
                {"product_code": "OIL-OLIV-1L", "picked_quantity": {"pieces": 2}},
                {"product_code": "PEAR-CONF", "picked_quantity": {"grams": 500}}
            ]})),
        )
        .await;
    let (s_pk_conf, _) = shop
        .http(
            Method::PUT,
            "/shipping/shipments/O-1001/picking-result",
            &[("x-picker-id", "P-1"), ("idempotency-key", "K-PICK-1")],
            Some(json!({"lines": [
                {"product_code": "PEAR-CONF", "picked_quantity": {"grams": 480}},
                {"product_code": "OIL-OLIV-1L", "picked_quantity": {"pieces": 2}}
            ]})),
        )
        .await;
    assert_eq!(
        (s_pk1, s_pk2, r_pk1, s_pk_conf),
        (StatusCode::OK, StatusCode::OK, r_pk2, StatusCode::CONFLICT)
    );
    shop.settle().await;

    // BR-GEN-001 Rows 5-7: UC-007 natural idempotence dispatch replay (200), tracking conflict (409), handover conflict (409)
    shop.clock.set(ts("2026-03-04T08:35:00Z"));
    let (sd1, rd1) = shop
        .http(
            Method::PUT,
            "/shipping/shipments/O-1001/dispatch",
            &[("x-carrier-id", "C-1")],
            Some(json!({"tracking_number": "TRK-1", "handed_over_at": "2026-03-04T08:30:00Z"})),
        )
        .await;
    let (sd2, rd2) = shop
        .http(
            Method::PUT,
            "/shipping/shipments/O-1001/dispatch",
            &[("x-carrier-id", "C-1")],
            Some(json!({"tracking_number": "TRK-1", "handed_over_at": "2026-03-04T08:30:00Z"})),
        )
        .await;
    let (sd_trk_conf, bd_trk_conf) = shop
        .http(
            Method::PUT,
            "/shipping/shipments/O-1001/dispatch",
            &[("x-carrier-id", "C-1")],
            Some(json!({"tracking_number": "TRK-OTHER", "handed_over_at": "2026-03-04T08:30:00Z"})),
        )
        .await;
    let (sd_ts_conf, bd_ts_conf) = shop
        .http(
            Method::PUT,
            "/shipping/shipments/O-1001/dispatch",
            &[("x-carrier-id", "C-1")],
            Some(json!({"tracking_number": "TRK-1", "handed_over_at": "2026-03-04T08:31:00Z"})),
        )
        .await;
    assert_eq!((sd1, sd2, rd1), (StatusCode::OK, StatusCode::OK, rd2));
    assert_eq!(
        (sd_trk_conf, bd_trk_conf["refusal"].as_str()),
        (StatusCode::CONFLICT, Some("dispatch-conflict"))
    );
    assert_eq!(
        (sd_ts_conf, bd_ts_conf["refusal"].as_str()),
        (StatusCode::CONFLICT, Some("dispatch-conflict"))
    );
    shop.settle().await;

    // Deliver O-1001, then verify BR-GEN-002 isolation + idempotence on UC-009 line refunds
    shop.clock.set(ts("2026-03-04T11:20:00Z"));
    shop.http(
        Method::PUT,
        "/shipping/shipments/O-1001/delivery-outcome",
        &[("x-carrier-id", "C-1")],
        Some(json!({"outcome": "delivered", "delivered_at": "2026-03-04T11:20:00Z"})),
    )
    .await;
    shop.settle().await;

    shop.clock.set(ts("2026-03-05T09:00:00Z"));
    let (s_iso_ref, b_iso_ref) = shop
        .http(
            Method::POST,
            "/ordering/orders/O-1001/line-refunds",
            &[
                ("x-customer-id", "CUST-2"),
                ("idempotency-key", "CUST2-REF"),
            ],
            Some(json!({"product_code": "PEAR-CONF", "reason": "poor-quality"})),
        )
        .await;
    assert_eq!(
        (s_iso_ref, b_iso_ref["refusal"].as_str()),
        (StatusCode::NOT_FOUND, Some("order-not-found"))
    );

    let (sr1, rr1) = shop
        .http(
            Method::POST,
            "/ordering/orders/O-1001/line-refunds",
            &[("x-customer-id", "CUST-1"), ("idempotency-key", "K-REF-1")],
            Some(json!({"product_code": "PEAR-CONF", "reason": "poor-quality"})),
        )
        .await;
    shop.settle().await;
    let (sr2, rr2) = shop
        .http(
            Method::POST,
            "/ordering/orders/O-1001/line-refunds",
            &[("x-customer-id", "CUST-1"), ("idempotency-key", "K-REF-1")],
            Some(json!({"product_code": "PEAR-CONF", "reason": "poor-quality"})),
        )
        .await;
    let (sr_conf, _) = shop
        .http(
            Method::POST,
            "/ordering/orders/O-1001/line-refunds",
            &[("x-customer-id", "CUST-1"), ("idempotency-key", "K-REF-1")],
            Some(json!({"product_code": "PEAR-CONF", "reason": "damaged"})),
        )
        .await;
    assert_eq!(
        (
            sr1,
            sr2,
            rr1["reference"].as_str(),
            rr2["reference"].as_str(),
            sr_conf
        ),
        (
            StatusCode::CREATED,
            StatusCode::CREATED,
            Some("REF-1"),
            Some("REF-1"),
            StatusCode::CONFLICT
        )
    );
}

// ============================================================================
// 4. Non-Idempotent Duplicate Event Deduplication Across All Four Contexts (FR-GEN-008)
// ============================================================================

#[tokio::test]
async fn duplicate_non_idempotent_events_are_deduplicated_across_all_four_contexts() {
    let shop = InMemoryShop::start(ts("2026-03-02T10:15:00Z"));
    shop.provider.script_method(
        "pm-decline",
        ProviderReply::Declined("card declined".to_owned()),
    );
    setup_single_order(&shop).await;

    // Intercept every bus message emitted across a full decline -> authorize -> pick -> deliver -> refund lifecycle
    let mut recorded_messages: Vec<BusMessage> = Vec::new();
    let drain_and_record = |shop: &InMemoryShop, log: &mut Vec<BusMessage>| {
        for m in shop.ordering_store.drain_outbox() {
            log.push(m.clone());
            shop.bus.lock().unwrap().push_back(m);
        }
        for m in shop.billing_store.drain_outbox() {
            log.push(m.clone());
            shop.bus.lock().unwrap().push_back(m);
        }
        for m in shop.shipping_store.drain_outbox() {
            log.push(m.clone());
            shop.bus.lock().unwrap().push_back(m);
        }
    };

    shop.clock.set(ts("2026-03-02T10:16:00Z"));
    shop.http(
        Method::POST,
        "/billing/payments/O-1001/attempts",
        &[("x-customer-id", "CUST-1"), ("idempotency-key", "P-DEC")],
        Some(json!({"payment_method": "pm-decline"})),
    )
    .await;
    drain_and_record(&shop, &mut recorded_messages);
    shop.settle().await;

    shop.clock.set(ts("2026-03-02T10:17:00Z"));
    shop.http(
        Method::POST,
        "/billing/payments/O-1001/attempts",
        &[("x-customer-id", "CUST-1"), ("idempotency-key", "P-OK")],
        Some(json!({"payment_method": "pm-ok"})),
    )
    .await;
    drain_and_record(&shop, &mut recorded_messages);
    shop.settle().await;

    shop.clock.set(ts("2026-03-04T07:40:00Z"));
    shop.http(
        Method::PUT,
        "/shipping/shipments/O-1001/picking-result",
        &[("x-picker-id", "P-1"), ("idempotency-key", "PK-1")],
        Some(json!({"lines": [{"product_code": "OIL-OLIV-1L", "picked_quantity": {"pieces": 2}}]})),
    )
    .await;
    drain_and_record(&shop, &mut recorded_messages);
    // Also capture Ordering's reaction-emitted OrderTotalFinalized and Billing's PaymentCaptured!
    loop {
        let Some(msg) = shop.bus.lock().unwrap().pop_front() else {
            break;
        };
        shop.deliver_bus_message(&msg).await;
        drain_and_record(&shop, &mut recorded_messages);
    }
    shop.settle().await;

    shop.clock.set(ts("2026-03-04T08:30:00Z"));
    shop.http(
        Method::PUT,
        "/shipping/shipments/O-1001/dispatch",
        &[("x-carrier-id", "C-1")],
        Some(json!({"tracking_number": "TRK-DUP", "handed_over_at": "2026-03-04T08:30:00Z"})),
    )
    .await;
    drain_and_record(&shop, &mut recorded_messages);
    shop.settle().await;

    shop.clock.set(ts("2026-03-04T11:20:00Z"));
    shop.http(
        Method::PUT,
        "/shipping/shipments/O-1001/delivery-outcome",
        &[("x-carrier-id", "C-1")],
        Some(json!({"outcome": "delivered", "delivered_at": "2026-03-04T11:20:00Z"})),
    )
    .await;
    drain_and_record(&shop, &mut recorded_messages);
    shop.settle().await;

    shop.clock.set(ts("2026-03-05T09:00:00Z"));
    shop.http(
        Method::POST,
        "/ordering/orders/O-1001/line-refunds",
        &[("x-customer-id", "CUST-1"), ("idempotency-key", "RF-1")],
        Some(json!({"product_code": "OIL-OLIV-1L", "reason": "damaged"})),
    )
    .await;
    drain_and_record(&shop, &mut recorded_messages);
    loop {
        let Some(msg) = shop.bus.lock().unwrap().pop_front() else {
            break;
        };
        shop.deliver_bus_message(&msg).await;
        drain_and_record(&shop, &mut recorded_messages);
    }
    shop.settle().await;

    assert!(
        recorded_messages
            .iter()
            .any(|m| m.topic == "billing.payment-declined")
    );
    assert!(
        recorded_messages
            .iter()
            .any(|m| m.topic == "ordering.order-total-finalized")
    );
    assert!(
        recorded_messages
            .iter()
            .any(|m| m.topic == "ordering.refund-granted")
    );
    assert!(
        recorded_messages
            .iter()
            .any(|m| m.topic == "billing.payment-refunded")
    );

    // Snapshot full state across all 4 contexts BEFORE duplicate redelivery
    let ord_before = shop
        .ordering_store
        .read_order("O-1001")
        .await
        .unwrap()
        .unwrap();
    let bil_before = shop.billing_store.payment("O-1001").unwrap();
    let shp_before = shop.shipping_store.shipment("O-1001").unwrap();
    let ntf_before = shop.notifications_store.delivered_kinds("O-1001");
    let provider_calls_before = shop.provider.call_count();

    // Redeliver EVERY recorded event to all subscribed contexts!
    for msg in &recorded_messages {
        shop.deliver_bus_message(msg).await;
    }
    shop.settle().await;

    // Zero state mutation, zero duplicate history entries, zero extra provider calls, zero extra letters!
    assert_eq!(
        shop.ordering_store
            .read_order("O-1001")
            .await
            .unwrap()
            .unwrap(),
        ord_before
    );
    assert_eq!(shop.billing_store.payment("O-1001").unwrap(), bil_before);
    assert_eq!(shop.shipping_store.shipment("O-1001").unwrap(), shp_before);
    assert_eq!(
        shop.notifications_store.delivered_kinds("O-1001"),
        ntf_before
    );
    assert_eq!(shop.provider.call_count(), provider_calls_before);
}

// ============================================================================
// 5. Cross-Context Races, ADR-0007 404/409/Held-Refund/Escalations, Cancel-vs-Lapse & Unfulfillable
// ============================================================================

#[tokio::test]
async fn race_cancel_vs_delayed_payment_authorized_voids_automatically() {
    let shop = InMemoryShop::start(ts("2026-03-02T10:15:00Z"));
    setup_single_order(&shop).await;

    shop.provider.script_instruction(
        "ATT-O-1001-1",
        vec![ProviderReply::Pending, ProviderReply::Accepted],
    );

    let (status, pay) = shop
        .http(
            Method::POST,
            "/billing/payments/O-1001/attempts",
            &[("x-customer-id", "CUST-1"), ("idempotency-key", "PAY-1")],
            Some(json!({"payment_method": "pm-slow"})),
        )
        .await;
    assert_eq!(status, StatusCode::ACCEPTED);
    assert_eq!(pay["attempt_status"], "processing");

    let (status, _) = shop
        .http(
            Method::PUT,
            "/ordering/orders/O-1001/cancellation",
            &[("x-customer-id", "CUST-1"), ("idempotency-key", "CAN-1")],
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    shop.settle().await;

    shop.run_scheduled().await;

    let (status, view) = shop
        .http(
            Method::GET,
            "/ordering/orders/O-1001",
            &[("x-customer-id", "CUST-1")],
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(view["stage"], "cancelled");
    assert_eq!(view["payment"]["status"], "voided");
    assert_eq!(view["payment"]["released_cents"], 2270);
}

#[tokio::test]
async fn bug1_adr_0007_404_reissues_authorize_void_capture_and_payout_in_same_pass_and_expires_404()
{
    // 1. Authorize 404 before expiry -> re-issues PUT in same pass
    let shop = InMemoryShop::start(ts("2026-03-02T10:15:00Z"));
    setup_single_order(&shop).await;
    shop.provider.script_instruction(
        "ATT-O-1001-1",
        vec![ProviderReply::Unavailable("timeout".to_owned())],
    );
    let (status, _) = shop
        .http(
            Method::POST,
            "/billing/payments/O-1001/attempts",
            &[("x-customer-id", "CUST-1"), ("idempotency-key", "PAY-1")],
            Some(json!({"payment_method": "pm-1"})),
        )
        .await;
    assert_eq!(status, StatusCode::ACCEPTED);
    shop.clock.advance_seconds(10);
    shop.run_scheduled().await;
    assert_eq!(
        shop.billing_store.payment("O-1001").unwrap().stage,
        PaymentStage::Authorized
    );

    // 2. Capture & Payout 404 -> each re-issues PUT in a single scheduler pass!
    shop.provider.script_instruction(
        "CAP-O-1001",
        vec![ProviderReply::Unavailable("timeout".to_owned())],
    );
    shop.provider.script_instruction(
        "REF-1",
        vec![ProviderReply::Unavailable("timeout".to_owned())],
    );
    shop.clock.set(ts("2026-03-04T07:40:00Z"));
    shop.http(
        Method::PUT,
        "/shipping/shipments/O-1001/picking-result",
        &[("x-picker-id", "P-1"), ("idempotency-key", "PICK-1")],
        Some(json!({"lines": [{"product_code": "OIL-OLIV-1L", "picked_quantity": {"pieces": 2}}]})),
    )
    .await;
    shop.settle().await;
    assert!(matches!(
        shop.billing_store.payment("O-1001").unwrap().stage,
        PaymentStage::Capturing { .. }
    ));

    shop.run_scheduled().await;
    assert!(matches!(
        shop.billing_store.payment("O-1001").unwrap().stage,
        PaymentStage::Captured { .. }
    ));

    shop.clock.set(ts("2026-03-04T08:30:00Z"));
    shop.http(
        Method::PUT,
        "/shipping/shipments/O-1001/dispatch",
        &[("x-carrier-id", "C-1")],
        Some(json!({"tracking_number": "TRK-404", "handed_over_at": "2026-03-04T08:30:00Z"})),
    )
    .await;
    shop.settle().await;
    shop.clock.set(ts("2026-03-04T11:20:00Z"));
    shop.http(
        Method::PUT,
        "/shipping/shipments/O-1001/delivery-outcome",
        &[("x-carrier-id", "C-1")],
        Some(json!({"outcome": "delivered", "delivered_at": "2026-03-04T11:20:00Z"})),
    )
    .await;
    shop.settle().await;
    shop.clock.set(ts("2026-03-05T09:00:00Z"));
    shop.http(
        Method::POST,
        "/ordering/orders/O-1001/line-refunds",
        &[("x-customer-id", "CUST-1"), ("idempotency-key", "REF-404")],
        Some(json!({"product_code": "OIL-OLIV-1L", "reason": "damaged"})),
    )
    .await;
    shop.settle().await;

    shop.run_scheduled().await;
    let p_paid = shop.billing_store.payment("O-1001").unwrap();
    let PaymentStage::Captured { refunds, .. } = p_paid.stage else {
        panic!("expected Captured");
    };
    assert_eq!(refunds[0].state, RefundState::Paid);

    // 3. Void 404 -> re-issues PUT VOID-O-1001 in a single scheduler pass!
    let shop_void = InMemoryShop::start(ts("2026-03-02T10:15:00Z"));
    setup_single_order(&shop_void).await;
    shop_void
        .http(
            Method::POST,
            "/billing/payments/O-1001/attempts",
            &[("x-customer-id", "CUST-1"), ("idempotency-key", "PAY-1")],
            Some(json!({"payment_method": "pm-1"})),
        )
        .await;
    shop_void.settle().await;
    shop_void.provider.script_instruction(
        "VOID-O-1001",
        vec![ProviderReply::Unavailable("timeout".to_owned())],
    );
    shop_void
        .http(
            Method::PUT,
            "/ordering/orders/O-1001/cancellation",
            &[("x-customer-id", "CUST-1"), ("idempotency-key", "CAN-1")],
            None,
        )
        .await;
    shop_void.settle().await;
    assert!(matches!(
        shop_void.billing_store.payment("O-1001").unwrap().stage,
        PaymentStage::Voiding { .. }
    ));
    shop_void.run_scheduled().await;
    assert_eq!(
        shop_void.billing_store.payment("O-1001").unwrap().stage,
        PaymentStage::Voided {
            released_cents: 2270
        }
    );

    // 4. Authorize 404 after valid_until + clock_skew (70s) closes attempt immediately so pm-2 succeeds
    let shop_exp = InMemoryShop::start(ts("2026-03-02T10:15:00Z"));
    setup_single_order(&shop_exp).await;
    shop_exp.provider.script_instruction(
        "ATT-O-1001-1",
        vec![
            ProviderReply::Unavailable("timeout".to_owned()),
            ProviderReply::NotFound,
        ],
    );
    shop_exp
        .http(
            Method::POST,
            "/billing/payments/O-1001/attempts",
            &[("x-customer-id", "CUST-1"), ("idempotency-key", "PAY-1")],
            Some(json!({"payment_method": "pm-flaky"})),
        )
        .await;
    shop_exp.clock.advance_seconds(70);
    shop_exp.run_scheduled().await;
    let (s_pm2, b_pm2) = shop_exp
        .http(
            Method::POST,
            "/billing/payments/O-1001/attempts",
            &[("x-customer-id", "CUST-1"), ("idempotency-key", "PAY-2")],
            Some(json!({"payment_method": "pm-2"})),
        )
        .await;
    assert_eq!(
        (s_pm2, b_pm2["attempt_status"].as_str()),
        (StatusCode::CREATED, Some("authorized"))
    );
}

#[tokio::test]
async fn race_held_refund_during_capture_latency_and_billing_shipping_escalations() {
    // Part A: Held refund during capture latency settles automatically once capture completes
    let shop_held = InMemoryShop::start(ts("2026-03-02T10:15:00Z"));
    setup_single_order(&shop_held).await;
    shop_held
        .http(
            Method::POST,
            "/billing/payments/O-1001/attempts",
            &[("x-customer-id", "CUST-1"), ("idempotency-key", "PAY-1")],
            Some(json!({"payment_method": "pm-1"})),
        )
        .await;
    shop_held.settle().await;

    shop_held.provider.script_instruction(
        "CAP-O-1001",
        vec![ProviderReply::Pending, ProviderReply::Accepted],
    );
    shop_held.clock.set(ts("2026-03-04T07:40:00Z"));
    shop_held.http(Method::PUT, "/shipping/shipments/O-1001/picking-result", &[("x-picker-id", "P-1"), ("idempotency-key", "PICK-1")], Some(json!({"lines": [{"product_code": "OIL-OLIV-1L", "picked_quantity": {"pieces": 2}}]}))).await;
    shop_held.settle().await;

    // Dispatch & report parcel-lost WHILE CAP-O-1001 is still Pending!
    shop_held.clock.set(ts("2026-03-04T08:30:00Z"));
    shop_held
        .http(
            Method::PUT,
            "/shipping/shipments/O-1001/dispatch",
            &[("x-carrier-id", "C-1")],
            Some(json!({"tracking_number": "TRK-HELD", "handed_over_at": "2026-03-04T08:30:00Z"})),
        )
        .await;
    shop_held.settle().await;
    shop_held.clock.set(ts("2026-03-04T11:20:00Z"));
    shop_held
        .http(
            Method::PUT,
            "/shipping/shipments/O-1001/delivery-outcome",
            &[("x-carrier-id", "C-1")],
            Some(json!({"outcome": "failed", "failure_reason": "parcel-lost"})),
        )
        .await;
    shop_held.settle().await;

    // REF-1 is held inside Capturing; scheduler settles CAP-O-1001 and automatically pays out REF-1!
    assert!(matches!(
        shop_held.billing_store.payment("O-1001").unwrap().stage,
        PaymentStage::Capturing { ref held_refunds, .. } if held_refunds.len() == 1
    ));
    shop_held.run_scheduled().await;
    let (_, held_view) = shop_held
        .http(
            Method::GET,
            "/ordering/orders/O-1001",
            &[("x-customer-id", "CUST-1")],
            None,
        )
        .await;
    assert_eq!(held_view["stage"], "undelivered");
    assert_eq!(held_view["payment"]["refunded_cents"], 2270);
    assert_eq!(held_view["refunds"][0]["stage"], "paid");

    // Part B: 409 ProviderInstructionConflict, CaptureFailed (ProviderInstructionFailed), and RefundOnUncapturedPayment escalations
    let shop = InMemoryShop::start(ts("2026-03-02T10:15:00Z"));
    setup_single_order(&shop).await;
    shop.provider.script_instruction(
        "ATT-O-1001-1",
        vec![
            ProviderReply::Conflict("parameter mismatch".to_owned()),
            ProviderReply::Accepted,
        ],
    );
    let (status, _) = shop
        .http(
            Method::POST,
            "/billing/payments/O-1001/attempts",
            &[("x-customer-id", "CUST-1"), ("idempotency-key", "PAY-1")],
            Some(json!({"payment_method": "pm-1"})),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED);
    shop.settle().await;

    shop.provider.script_instruction(
        "CAP-O-1001",
        vec![ProviderReply::Declined("settlement rejected".to_owned())],
    );
    shop.clock.set(ts("2026-03-04T07:40:00Z"));
    shop.http(
        Method::PUT,
        "/shipping/shipments/O-1001/picking-result",
        &[("x-picker-id", "P-1"), ("idempotency-key", "PICK-1")],
        Some(json!({"lines": [{"product_code": "OIL-OLIV-1L", "picked_quantity": {"pieces": 2}}]})),
    )
    .await;
    shop.settle().await;

    // Trigger RefundGranted while Billing is in CaptureFailed -> records RefundOnUncapturedPayment escalation!
    shop.clock.set(ts("2026-03-04T08:30:00Z"));
    shop.http(
        Method::PUT,
        "/shipping/shipments/O-1001/dispatch",
        &[("x-carrier-id", "C-1")],
        Some(json!({"tracking_number": "TRK-ESC", "handed_over_at": "2026-03-04T08:30:00Z"})),
    )
    .await;
    shop.settle().await;
    shop.clock.set(ts("2026-03-04T11:20:00Z"));
    shop.http(
        Method::PUT,
        "/shipping/shipments/O-1001/delivery-outcome",
        &[("x-carrier-id", "C-1")],
        Some(json!({"outcome": "failed", "failure_reason": "parcel-damaged"})),
    )
    .await;
    shop.settle().await;

    let bil_esc_kinds: Vec<BilEscalationKind> = shop
        .billing_store
        .escalations()
        .into_iter()
        .map(|e| e.kind)
        .collect();
    assert_eq!(
        bil_esc_kinds,
        vec![
            BilEscalationKind::ProviderInstructionConflict,
            BilEscalationKind::ProviderInstructionFailed,
            BilEscalationKind::RefundOnUncapturedPayment,
        ]
    );

    let (_, view) = shop
        .http(
            Method::GET,
            "/ordering/orders/O-1001",
            &[("x-customer-id", "CUST-1")],
            None,
        )
        .await;
    assert_eq!(view["payment"]["status"], "authorized");

    // Part C: UC-007 3d CollectedAfterCancellation escalation deduplicated once
    let shop2 = InMemoryShop::start(ts("2026-03-02T10:15:00Z"));
    setup_single_order(&shop2).await;
    shop2
        .http(
            Method::POST,
            "/billing/payments/O-1001/attempts",
            &[("x-customer-id", "CUST-1"), ("idempotency-key", "PAY-1")],
            Some(json!({"payment_method": "pm-1"})),
        )
        .await;
    shop2.settle().await;
    shop2.clock.set(ts("2026-03-04T07:40:00Z"));
    shop2.http(Method::PUT, "/shipping/shipments/O-1001/picking-result", &[("x-picker-id", "P-1"), ("idempotency-key", "PICK-1")], Some(json!({"lines": [{"product_code": "OIL-OLIV-1L", "picked_quantity": {"pieces": 2}}]}))).await;

    let delayed_cancel = ord_events::encode_outgoing(
        &OrderingEvent::OrderCancelled {
            order_number: "O-1001".to_owned(),
            reason: ordering_domain::types::CancellationReason::CustomerRequest,
            occurred_at: ts("2026-03-03T19:59:00Z"),
        },
        "delayed-cancel-1".to_owned(),
    )
    .unwrap();
    let shp_cancel =
        shp_events::decode_incoming(delayed_cancel.topic, delayed_cancel.payload.as_bytes())
            .unwrap();
    shop2.shipping.handle_event(shp_cancel).await.unwrap();

    shop2.clock.set(ts("2026-03-04T08:30:00Z"));
    for _ in 0..2 {
        let (s_disp, b_disp) = shop2
            .http(Method::PUT, "/shipping/shipments/O-1001/dispatch", &[("x-carrier-id", "C-1")], Some(json!({"tracking_number": "TRACK-LATE", "handed_over_at": "2026-03-04T08:30:00Z"})))
            .await;
        assert_eq!(
            (s_disp, b_disp["refusal"].as_str()),
            (StatusCode::CONFLICT, Some("shipment-cancelled"))
        );
    }
    let escs = shop2.shipping_store.escalations();
    assert_eq!(escs.len(), 1);
    assert_eq!(escs[0].kind, ShpEscalationKind::CollectedAfterCancellation);
}

#[tokio::test]
async fn race_cancel_vs_lapse_both_directions_post_cutoff_inflight_auth_and_unfulfillable_void() {
    // 1. Pre-cutoff customer cancel racing with Billing cut-off lapse before OrderCancelled settles
    let shop1 = InMemoryShop::start(ts("2026-03-02T10:15:00Z"));
    setup_single_order(&shop1).await;
    shop1.clock.set(ts("2026-03-03T19:59:59Z"));
    let (s_can, _) = shop1
        .http(
            Method::PUT,
            "/ordering/orders/O-1001/cancellation",
            &[("x-customer-id", "CUST-1"), ("idempotency-key", "CAN-RACE")],
            None,
        )
        .await;
    assert_eq!(s_can, StatusCode::OK);
    // Before draining OrderCancelled outbox, Billing sweeps at 20:00:00Z and emits PaymentLapsed!
    shop1.clock.set(ts("2026-03-03T20:00:00Z"));
    shop1.billing.run_scheduled_tasks().await.unwrap();
    shop1.settle().await;
    let (_, v1) = shop1
        .http(
            Method::GET,
            "/ordering/orders/O-1001",
            &[("x-customer-id", "CUST-1")],
            None,
        )
        .await;
    assert_eq!(v1["stage"], "cancelled");
    assert_eq!(v1["cancellation_reason"], "customer-request");

    // 2. Billing cut-off lapse -> auto-cancel -> post-cutoff customer PUT /cancellation returns idempotent 200
    let shop2 = InMemoryShop::start(ts("2026-03-02T10:15:00Z"));
    setup_single_order(&shop2).await;
    shop2.clock.set(ts("2026-03-03T20:00:00Z"));
    shop2.run_scheduled().await;
    let (s_post_can, b_post_can) = shop2
        .http(
            Method::PUT,
            "/ordering/orders/O-1001/cancellation",
            &[
                ("x-customer-id", "CUST-1"),
                ("idempotency-key", "CAN-AFTER-LAPSE"),
            ],
            None,
        )
        .await;
    assert_eq!(s_post_can, StatusCode::OK);
    assert_eq!(b_post_can["cancellation_reason"], "payment-lapsed");

    // 3. Attempt started at 19:59:59Z (202 Pending) settling Accepted at 20:00:00Z cut-off confirms the order (UC-004 1a)!
    let shop3 = InMemoryShop::start(ts("2026-03-02T10:15:00Z"));
    setup_single_order(&shop3).await;
    shop3.provider.script_instruction(
        "ATT-O-1001-1",
        vec![ProviderReply::Pending, ProviderReply::Accepted],
    );
    shop3.clock.set(ts("2026-03-03T19:59:59Z"));
    let (s_att, _) = shop3
        .http(
            Method::POST,
            "/billing/payments/O-1001/attempts",
            &[("x-customer-id", "CUST-1"), ("idempotency-key", "PAY-EDGE")],
            Some(json!({"payment_method": "pm-edge"})),
        )
        .await;
    assert_eq!(s_att, StatusCode::ACCEPTED);
    shop3.clock.set(ts("2026-03-03T20:00:00Z"));
    shop3.run_scheduled().await;
    let (_, v3) = shop3
        .http(
            Method::GET,
            "/ordering/orders/O-1001",
            &[("x-customer-id", "CUST-1")],
            None,
        )
        .await;
    assert_eq!(v3["stage"], "confirmed");
    assert_eq!(v3["payment"]["status"], "authorized");

    // 4. All-zero picking -> unfulfillable -> auto-cancel -> Billing full void
    shop3.clock.set(ts("2026-03-04T07:40:00Z"));
    let (s_zero, b_zero) = shop3
        .http(Method::PUT, "/shipping/shipments/O-1001/picking-result", &[("x-picker-id", "P-1"), ("idempotency-key", "PICK-ZERO")], Some(json!({"lines": [{"product_code": "OIL-OLIV-1L", "picked_quantity": {"pieces": 0}}]})))
        .await;
    assert_eq!(
        (s_zero, b_zero["shipment_stage"].as_str()),
        (StatusCode::OK, Some("unfulfillable"))
    );
    shop3.settle().await;
    let (_, v3_after) = shop3
        .http(
            Method::GET,
            "/ordering/orders/O-1001",
            &[("x-customer-id", "CUST-1")],
            None,
        )
        .await;
    assert_eq!(v3_after["stage"], "cancelled");
    assert_eq!(v3_after["cancellation_reason"], "shipment-unfulfillable");
    assert_eq!(v3_after["payment"]["status"], "voided");
    assert_eq!(v3_after["payment"]["released_cents"], 2270);
}

#[tokio::test]
async fn notifications_buffers_out_of_order_events_until_order_placed_arrives() {
    let shop = InMemoryShop::start(ts("2026-03-02T10:15:00Z"));

    let declined_enc = bil_events::encode_outgoing(
        &BillingEvent::PaymentDeclined {
            order_number: "O-9001".to_owned(),
            decline_reason: "card expired".to_owned(),
            occurred_at: ts("2026-03-02T10:16:00Z"),
        },
        "early-declined-1".to_owned(),
    )
    .unwrap();
    let evt_declined =
        ntf_events::decode_incoming(declined_enc.topic, declined_enc.payload.as_bytes()).unwrap();
    shop.notifications.handle_event(evt_declined).await.unwrap();
    shop.notifications.drain_mail().await.unwrap();
    assert!(
        shop.notifications_store
            .delivered_kinds("O-9001")
            .is_empty()
    );

    let mut placed_json: Value = serde_json::from_str(
        &fs::read_to_string(
            repo_root().join("contracts/samples/events/ordering.order-placed.json"),
        )
        .unwrap(),
    )
    .unwrap();
    placed_json["event_id"] = json!("late-placed-1");
    placed_json["order_number"] = json!("O-9001");
    let evt_placed = ntf_events::decode_incoming(
        "ordering.order-placed",
        serde_json::to_vec(&placed_json).unwrap().as_slice(),
    )
    .unwrap();
    shop.notifications.handle_event(evt_placed).await.unwrap();
    shop.notifications.drain_mail().await.unwrap();

    assert_eq!(
        shop.notifications_store.delivered_kinds("O-9001"),
        vec!["awaiting-payment", "attempt-declined"]
    );
}

#[tokio::test]
async fn paginated_read_queries_enforce_visibility_filters_sorts_cursor_continuation_and_refusals()
{
    let shop = InMemoryShop::start(ts("2026-03-02T10:00:00Z"));
    let merch_headers = [("x-merchandiser-id", "M-1")];

    // Seed 4 products (3 on-offer, 1 withdrawn; 2 sharing price 201 for tie-break test).
    for (idx, (code, name, sm, price)) in [
        ("PEAR-CONF", "Conference pears", "weighed", 201),
        ("APPL-GALA", "Gala apples", "weighed", 201),
        ("OIL-OLIV-1L", "Olive oil, 1 litre", "unit", 890),
        ("BERRY-RASP", "Raspberries", "unit", 450),
    ]
    .into_iter()
    .enumerate()
    {
        let (st, _) = shop
            .http(
                Method::POST,
                "/ordering/products",
                &[
                    ("x-merchandiser-id", "M-1"),
                    ("idempotency-key", &format!("seed-p-{idx}")),
                ],
                Some(json!({
                    "code": code,
                    "name": name,
                    "selling_method": sm,
                    "price_cents": price,
                })),
            )
            .await;
        assert_eq!(st, StatusCode::CREATED);
    }

    // Withdraw BERRY-RASP so UC-014 hides it while UC-015 still lists it.
    let (st_w, _) = shop
        .http(
            Method::PUT,
            "/ordering/products/BERRY-RASP/offer-status",
            &[("x-merchandiser-id", "M-1"), ("idempotency-key", "w-berry")],
            Some(json!({"offer_status": "withdrawn"})),
        )
        .await;
    assert_eq!(st_w, StatusCode::OK);

    // UC-014: Customer catalogue hides withdrawn BERRY-RASP even when q=rasp, paginates with cursor,
    // and enforces 422 on invalid limit/sort/selling_method/cursor.
    let (st_hidden, b_hidden) = shop
        .http(
            Method::GET,
            "/ordering/catalogue?q=rasp",
            &[("x-customer-id", "CUST-1")],
            None,
        )
        .await;
    assert_eq!(st_hidden, StatusCode::OK);
    assert_eq!(b_hidden["products"], json!([]));
    assert!(b_hidden["next_cursor"].is_null());

    let (st_p1, b_p1) = shop
        .http(
            Method::GET,
            "/ordering/catalogue?sort=price_asc&limit=2",
            &[("x-customer-id", "CUST-1")],
            None,
        )
        .await;
    assert_eq!(st_p1, StatusCode::OK);
    assert_eq!(b_p1["products"][0]["code"], "APPL-GALA");
    assert_eq!(b_p1["products"][1]["code"], "PEAR-CONF");
    let c1 = b_p1["next_cursor"].as_str().expect("expected cursor");

    // Replaying cursor under different sort -> 422 cursor-invalid
    let (st_bad_cur, b_bad_cur) = shop
        .http(
            Method::GET,
            &format!("/ordering/catalogue?sort=name_asc&limit=2&cursor={c1}"),
            &[("x-customer-id", "CUST-1")],
            None,
        )
        .await;
    assert_eq!(st_bad_cur, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(b_bad_cur["refusal"], "cursor-invalid");

    // Page 2 with matching sort/limit returns remaining item and next_cursor: null
    let (st_p2, b_p2) = shop
        .http(
            Method::GET,
            &format!("/ordering/catalogue?sort=price_asc&limit=2&cursor={c1}"),
            &[("x-customer-id", "CUST-1")],
            None,
        )
        .await;
    assert_eq!(st_p2, StatusCode::OK);
    assert_eq!(b_p2["products"].as_array().unwrap().len(), 1);
    assert_eq!(b_p2["products"][0]["code"], "OIL-OLIV-1L");
    assert!(b_p2["next_cursor"].is_null());

    // UC-015: Merchandiser catalogue lists both on-offer and withdrawn and filters by offer_status
    let (st_m, b_m) = shop
        .http(
            Method::GET,
            "/ordering/products?offer_status=withdrawn",
            &merch_headers,
            None,
        )
        .await;
    assert_eq!(st_m, StatusCode::OK);
    assert_eq!(b_m["products"].as_array().unwrap().len(), 1);
    assert_eq!(b_m["products"][0]["code"], "BERRY-RASP");
    assert_eq!(b_m["products"][0]["offer_status"], "withdrawn");

    // Place 2 orders for CUST-1 and 1 order for CUST-2, then authorize all 3 so shipments exist.
    let addr_sw = json!({
        "recipient_name": "Ada Lovelace",
        "street_and_number": "12 High St",
        "city": "London",
        "postcode": "SW1A 1AA"
    });
    let addr_ec = json!({
        "recipient_name": "Grace Hopper",
        "street_and_number": "5 Fleet St",
        "city": "London",
        "postcode": "EC1A 1BB"
    });

    for (idem, cust, email, dd, addr) in [
        ("ord-1", "CUST-1", "ada@example.com", "2026-03-04", &addr_sw),
        ("ord-2", "CUST-1", "ada@example.com", "2026-03-05", &addr_ec),
        ("ord-3", "CUST-2", "bob@example.com", "2026-03-04", &addr_sw),
    ] {
        let (st_o, b_o) = shop
            .http(
                Method::POST,
                "/ordering/orders",
                &[
                    ("x-customer-id", cust),
                    ("x-customer-email", email),
                    ("idempotency-key", idem),
                ],
                Some(json!({
                    "delivery_date": dd,
                    "delivery_address": addr,
                    "lines": [{"product_code": "OIL-OLIV-1L", "requested_quantity": {"pieces": 2}}]
                })),
            )
            .await;
        assert_eq!(st_o, StatusCode::CREATED);
        let onum = b_o["order_number"].as_str().unwrap().to_owned();
        shop.settle().await;
        let (st_pay, _) = shop
            .http(
                Method::POST,
                &format!("/billing/payments/{onum}/attempts"),
                &[
                    ("x-customer-id", cust),
                    ("idempotency-key", &format!("pay-{idem}")),
                ],
                Some(json!({"payment_method": "pm-valid"})),
            )
            .await;
        assert_eq!(st_pay, StatusCode::CREATED);
        shop.settle().await;
    }

    // UC-016: CUST-1 sees strictly O-1002 & O-1001 (never CUST-2's O-1003), sorted placed_at_desc
    // (tie-broken by order_number DESC -> O-1002 then O-1001), both cancellable before cut-off.
    let (st_olist, b_olist) = shop
        .http(
            Method::GET,
            "/ordering/orders?limit=1",
            &[("x-customer-id", "CUST-1")],
            None,
        )
        .await;
    assert_eq!(st_olist, StatusCode::OK);
    assert_eq!(b_olist["orders"].as_array().unwrap().len(), 1);
    assert_eq!(b_olist["orders"][0]["order_number"], "O-1002");
    assert_eq!(b_olist["orders"][0]["cancellable"], true);
    let ord_cursor = b_olist["next_cursor"].as_str().unwrap();

    // CUST-2 cannot replay CUST-1's cursor -> 422 cursor-invalid
    let (st_cross_cur, _) = shop
        .http(
            Method::GET,
            &format!("/ordering/orders?limit=1&cursor={ord_cursor}"),
            &[("x-customer-id", "CUST-2")],
            None,
        )
        .await;
    assert_eq!(st_cross_cur, StatusCode::UNPROCESSABLE_ENTITY);

    let (st_olist2, b_olist2) = shop
        .http(
            Method::GET,
            &format!("/ordering/orders?limit=1&cursor={ord_cursor}"),
            &[("x-customer-id", "CUST-1")],
            None,
        )
        .await;
    assert_eq!(st_olist2, StatusCode::OK);
    assert_eq!(b_olist2["orders"][0]["order_number"], "O-1001");
    assert!(b_olist2["next_cursor"].is_null());

    // Advance past both cut-offs, pick O-1001 and O-1002, dispatch O-1001 with CARR-1 (leaving O-1003 awaiting-picking).
    shop.clock.set(ts("2026-03-04T21:00:00Z"));
    for onum in ["O-1001", "O-1002"] {
        let (st_pk, _) = shop
            .http(
                Method::PUT,
                &format!("/shipping/shipments/{onum}/picking-result"),
                &[
                    ("x-picker-id", "PICK-1"),
                    ("idempotency-key", &format!("pk-{onum}")),
                ],
                Some(json!({
                    "lines": [{"product_code": "OIL-OLIV-1L", "picked_quantity": {"pieces": 2}}]
                })),
            )
            .await;
        assert_eq!(st_pk, StatusCode::OK);
    }
    shop.settle().await;

    let (st_disp, _) = shop
        .http(
            Method::PUT,
            "/shipping/shipments/O-1001/dispatch",
            &[("x-carrier-id", "CARR-1")],
            Some(json!({
                "tracking_number": "TRK-CARR1-1001",
                "handed_over_at": "2026-03-04T21:00:00Z"
            })),
        )
        .await;
    assert_eq!(st_disp, StatusCode::OK);
    shop.settle().await;

    // UC-017: CARR-1 sees O-1001 (dispatched by CARR-1) and O-1002 (picked), never O-1003 (awaiting-picking).
    let (st_c1, b_c1) = shop
        .http(
            Method::GET,
            "/shipping/shipments",
            &[("x-carrier-id", "CARR-1")],
            None,
        )
        .await;
    assert_eq!(st_c1, StatusCode::OK);
    let c1_nums: Vec<&str> = b_c1["shipments"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["order_number"].as_str().unwrap())
        .collect();
    assert_eq!(c1_nums, vec!["O-1001", "O-1002"]);

    // CARR-2 sees ONLY O-1002 (picked), NOT O-1001 (dispatched by CARR-1) (BR-SHP-016)!
    let (st_c2, b_c2) = shop
        .http(
            Method::GET,
            "/shipping/shipments",
            &[("x-carrier-id", "CARR-2")],
            None,
        )
        .await;
    assert_eq!(st_c2, StatusCode::OK);
    let c2_nums: Vec<&str> = b_c2["shipments"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["order_number"].as_str().unwrap())
        .collect();
    assert_eq!(c2_nums, vec!["O-1002"]);

    // Percent-encoded NUL (`%00`) in query string returns 400 request-unreadable on all 4 routes
    // (after 401 requester-not-identified), and usize::MAX cursor returns 422 cursor-invalid.
    for (route, role_hdr) in [
        ("/ordering/catalogue", ("x-customer-id", "CUST-1")),
        ("/ordering/products", ("x-merchandiser-id", "M-1")),
        ("/ordering/orders", ("x-customer-id", "CUST-1")),
        ("/shipping/shipments", ("x-carrier-id", "CARR-1")),
    ] {
        let (st_unauth, b_unauth) = shop
            .http(Method::GET, &format!("{route}?q=bad%00"), &[], None)
            .await;
        assert_eq!(st_unauth, StatusCode::UNAUTHORIZED, "route: {route}");
        assert_eq!(b_unauth["refusal"], "requester-not-identified");

        let (st_nul, b_nul) = shop
            .http(Method::GET, &format!("{route}?q=bad%00"), &[role_hdr], None)
            .await;
        assert_eq!(st_nul, StatusCode::BAD_REQUEST, "route: {route}");
        assert_eq!(b_nul["refusal"], "request-unreadable");

        let (st_ovf, b_ovf) = shop
            .http(
                Method::GET,
                &format!("{route}?cursor=YzE7MTg0NDY3NDQwNzM3MDk1NTE2MTU6Ow"),
                &[role_hdr],
                None,
            )
            .await;
        assert_eq!(st_ovf, StatusCode::UNPROCESSABLE_ENTITY, "route: {route}");
        assert_eq!(b_ovf["refusal"], "cursor-invalid");
    }

    // Literal SQL LIKE wildcards (`%`, `_`, `\`) in `q` do not match unrelated records.
    for (route, role_hdr, key) in [
        (
            "/ordering/catalogue?q=%25",
            ("x-customer-id", "CUST-1"),
            "products",
        ),
        (
            "/ordering/orders?q=_",
            ("x-customer-id", "CUST-1"),
            "orders",
        ),
        (
            "/shipping/shipments?q=%5C",
            ("x-carrier-id", "CARR-1"),
            "shipments",
        ),
    ] {
        let (st_wild, b_wild) = shop.http(Method::GET, route, &[role_hdr], None).await;
        assert_eq!(st_wild, StatusCode::OK, "route: {route}");
        assert_eq!(
            b_wild[key].as_array().unwrap().len(),
            0,
            "wildcard search must match literally on {route}"
        );
    }
}

#[tokio::test]
async fn declarative_bff_gateways_proxy_all_four_portals_with_cookie_sessions_and_csrf_guards() {
    use axum::http::header;
    use jsonwebtoken::{Algorithm, DecodingKey, EncodingKey, Header, encode};
    use std::time::{Duration, SystemTime, UNIX_EPOCH};

    let shop = InMemoryShop::start(ts("2026-03-02T10:15:00Z"));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let upstream_addr = listener.local_addr().unwrap();
    let app_clone = shop.router.clone();
    tokio::spawn(async move {
        let _ = axum::serve(listener, app_clone).await;
    });
    let upstream_url = format!("http://{upstream_addr}");

    let edge_yaml = fs::read_to_string(repo_root().join("contracts/edge.yaml")).unwrap();
    let bff_yaml = fs::read_to_string(repo_root().join("contracts/bff.yaml")).unwrap();
    let edge_policy = edgekit::EdgePolicy::from_yaml(&edge_yaml).unwrap();
    let bff_policy = edgekit::bff::BffPolicy::from_yaml(&bff_yaml).unwrap();
    let secret = "in-memory-bff-secret";

    let build_bff = |name: &str| {
        let resolved = bff_policy.resolve_portal(name, &edge_policy).unwrap();
        let mut upstreams = BTreeMap::new();
        for ctx in resolved.upstreams.keys() {
            upstreams.insert(ctx.clone(), upstream_url.clone());
        }
        edgekit::bff::bff_router(
            edgekit::bff::BffState::new(
                resolved,
                upstreams,
                Duration::from_secs(3),
                &edge_policy,
                edgekit::JwtVerifierConfig {
                    algorithm: Algorithm::HS256,
                    key_source: edgekit::JwtKeySource::Static(DecodingKey::from_secret(
                        secret.as_bytes(),
                    )),
                    issuer: None,
                    audience: None,
                    role_claim: "role".to_owned(),
                },
                Arc::new(edgekit::bff::InMemorySessionBackend::new()),
                None,
                edgekit::bff::BffRuntimeOptions {
                    cookie_secure: false,
                    dev_auth_token_exchange: true,
                    ..edgekit::bff::BffRuntimeOptions::default()
                },
            )
            .unwrap(),
            httpkit::always_ready(),
        )
    };

    let storefront_bff = build_bff("storefront-bff");
    let merchandising_bff = build_bff("merchandising-bff");
    let picking_bff = build_bff("picking-bff");
    let carrier_bff = build_bff("carrier-bff");

    let exp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs()
        + 3600;
    let mint = |sub: &str, role: &str, email: Option<&str>| {
        let mut claims = json!({"sub": sub, "role": role, "exp": exp});
        if let Some(em) = email {
            claims["email"] = json!(em);
        }
        encode(
            &Header::new(Algorithm::HS256),
            &claims,
            &EncodingKey::from_secret(secret.as_bytes()),
        )
        .unwrap()
    };

    async fn bff_login(bff: &Router, token: &str) -> (String, String) {
        let resp = bff
            .clone()
            .oneshot(
                Request::builder()
                    .method(Method::POST)
                    .uri("/auth/session")
                    .header(header::HOST, "127.0.0.1:4180")
                    .header(header::ORIGIN, "http://127.0.0.1:4180")
                    .header("sec-fetch-site", "same-origin")
                    .header(header::CONTENT_TYPE, "application/json")
                    .body(Body::from(json!({"token": token}).to_string()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(resp.status(), StatusCode::OK);
        let raw_cookie = resp
            .headers()
            .get(header::SET_COOKIE)
            .unwrap()
            .to_str()
            .unwrap()
            .split(';')
            .next()
            .unwrap()
            .to_owned();
        let body: Value =
            serde_json::from_slice(&to_bytes(resp.into_body(), 4096).await.unwrap()).unwrap();
        let csrf = body["csrf_token"].as_str().unwrap().to_owned();
        (raw_cookie, csrf)
    }

    // 1. Merchandising BFF: add product & list catalogue
    let (m_cookie, m_csrf) =
        bff_login(&merchandising_bff, &mint("M-1", "merchandiser", None)).await;
    let r_add = merchandising_bff
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/ordering/products")
                .header(header::HOST, "127.0.0.1:4180")
                .header(header::ORIGIN, "http://127.0.0.1:4180")
                .header(header::COOKIE, &m_cookie)
                .header("x-csrf-token", &m_csrf)
                .header("idempotency-key", "bff-m-1")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "code": "OIL-OLIV-1L",
                        "name": "Olive oil, 1 litre",
                        "selling_method": "unit",
                        "price_cents": 890
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(r_add.status(), StatusCode::CREATED);

    // 2. Storefront BFF: browse catalogue, place order (`ordering`), authorize payment (`billing`)
    let (c_cookie, c_csrf) = bff_login(
        &storefront_bff,
        &mint("CUST-1", "customer", Some("ada@example.com")),
    )
    .await;
    let r_cat = storefront_bff
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri("/api/ordering/catalogue")
                .header(header::COOKIE, &c_cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(r_cat.status(), StatusCode::OK);

    let r_ord = storefront_bff
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/ordering/orders")
                .header(header::HOST, "127.0.0.1:4180")
                .header(header::ORIGIN, "http://127.0.0.1:4180")
                .header(header::COOKIE, &c_cookie)
                .header("x-csrf-token", &c_csrf)
                .header("idempotency-key", "bff-ord-1")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({
                        "delivery_date": "2026-03-04",
                        "delivery_address": {
                            "recipient_name": "Ada Lovelace",
                            "street_and_number": "12 High St",
                            "city": "London",
                            "postcode": "SW1A 1AA"
                        },
                        "lines": [{"product_code": "OIL-OLIV-1L", "requested_quantity": {"pieces": 2}}]
                    })
                    .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(r_ord.status(), StatusCode::CREATED);
    shop.settle().await;

    let r_pay = storefront_bff
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::POST)
                .uri("/api/billing/payments/O-1001/attempts")
                .header(header::HOST, "127.0.0.1:4180")
                .header(header::ORIGIN, "http://127.0.0.1:4180")
                .header(header::COOKIE, &c_cookie)
                .header("x-csrf-token", &c_csrf)
                .header("idempotency-key", "bff-pay-1")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(json!({"payment_method": "pm-ok"}).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(r_pay.status(), StatusCode::CREATED);
    shop.settle().await;

    // 3. Picking BFF: pick shipment after cut-off
    shop.clock.set(ts("2026-03-03T20:05:00Z"));
    let (p_cookie, p_csrf) = bff_login(&picking_bff, &mint("PICK-1", "picker", None)).await;
    let r_pick = picking_bff
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::PUT)
                .uri("/api/shipping/shipments/O-1001/picking-result")
                .header(header::HOST, "127.0.0.1:4180")
                .header(header::ORIGIN, "http://127.0.0.1:4180")
                .header(header::COOKIE, &p_cookie)
                .header("x-csrf-token", &p_csrf)
                .header("idempotency-key", "bff-pick-1")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({"lines": [{"product_code": "OIL-OLIV-1L", "picked_quantity": {"pieces": 2}}]})
                        .to_string(),
                ))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(r_pick.status(), StatusCode::OK);
    shop.settle().await;

    // 4. Carrier BFF: list shipments, dispatch, deliver, and logout
    let (cr_cookie, cr_csrf) = bff_login(&carrier_bff, &mint("CARR-1", "carrier", None)).await;
    let r_ships = carrier_bff
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::GET)
                .uri("/api/shipping/shipments")
                .header(header::COOKIE, &cr_cookie)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(r_ships.status(), StatusCode::OK);
    let ships_json: Value =
        serde_json::from_slice(&to_bytes(r_ships.into_body(), 4096).await.unwrap()).unwrap();
    assert_eq!(ships_json["shipments"][0]["order_number"], "O-1001");
    assert_eq!(ships_json["shipments"][0]["shipment_stage"], "picked");

    let r_logout = carrier_bff
        .clone()
        .oneshot(
            Request::builder()
                .method(Method::DELETE)
                .uri("/auth/session")
                .header(header::HOST, "127.0.0.1:4180")
                .header(header::ORIGIN, "http://127.0.0.1:4180")
                .header(header::COOKIE, &cr_cookie)
                .header("x-csrf-token", &cr_csrf)
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(r_logout.status(), StatusCode::NO_CONTENT);
}
