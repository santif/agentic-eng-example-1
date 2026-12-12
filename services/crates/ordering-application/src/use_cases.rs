//! Ordering command use cases (UC-001, UC-003, UC-009..UC-013), read queries (UC-014..UC-016),
//! and event reactions (ORD-R001..ORD-R009).
//! @implements UC-001, UC-003, UC-009, UC-010, UC-011, UC-012, UC-013, UC-014, UC-015, UC-016, ORD-R001, ORD-R002, ORD-R003, ORD-R004, ORD-R005, ORD-R006, ORD-R007, ORD-R008, ORD-R009, BR-GEN-001, BR-GEN-002, BR-GEN-003, BR-GEN-004, FR-GEN-008, FR-GEN-009, FR-GEN-012, FR-GEN-013, FR-GEN-015

use clock::Clock;
use ordering_domain::catalogue::{self, CatalogueRefusal};
use ordering_domain::order::{
    self, CancelRefusal, LineRefundRefusal, Order, OrderStage, PlacementRefusal,
};
use ordering_domain::queries::{
    CatalogueProductView, CatalogueProductsQuery, CatalogueProductsRefusal, CustomerOrdersQuery,
    CustomerOrdersRefusal, OfferedCatalogueQuery, OfferedCatalogueRefusal, OfferedProductView,
    OrderSummary, PageResult,
};
use ordering_domain::types::{CancellationReason, FailureReason, RefundRecord};
use workflow::command::{self, TxOutcome};
use workflow::{CommitError, Failure, reaction};

use crate::fingerprints;
use crate::ports::{IncomingEvent, OrderingStore, OrderingTx, PlaceOrderInput, TrackedOrder};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlaceFailureRefusal {
    RequestConflict,
    Invalid(PlacementRefusal),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CancelFailureRefusal {
    RequestConflict,
    Failed(CancelRefusal),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LineRefundFailureRefusal {
    RequestConflict,
    Failed(LineRefundRefusal),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CatalogueFailureRefusal {
    RequestConflict,
    Failed(CatalogueRefusal),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrackRefusal {
    OrderNotFound,
}

/// Application service for the Ordering bounded context.
pub struct OrderingService<S, C> {
    store: S,
    clock: C,
}

impl<S, C> OrderingService<S, C>
where
    S: OrderingStore,
    C: Clock,
{
    pub fn new(store: S, clock: C) -> Self {
        Self { store, clock }
    }

    /// UC-001 Place an order.
    pub async fn place_order(
        &self,
        input: PlaceOrderInput,
    ) -> Result<Order, Failure<PlaceFailureRefusal>> {
        let fp = fingerprints::place_order(
            input.delivery_date,
            &input.delivery_address,
            input.delivery_note.as_deref(),
            &input.lines,
        );
        command::once(3, || async {
            let now = self.clock.now();
            let mut tx = match self.store.begin().await {
                Ok(t) => t,
                Err(e) => return TxOutcome::Commit(e),
            };
            let existing = match tx
                .lookup_request(&input.customer_id, &input.request_id)
                .await
            {
                Ok(rec) => rec,
                Err(e) => return TxOutcome::Commit(e),
            };
            match command::check_journal(
                existing.map(|r| (r.fingerprint.clone(), r)),
                &fp,
                PlaceFailureRefusal::RequestConflict,
            ) {
                Err(r) => return TxOutcome::Refusal(r),
                Ok(Some(rec)) => {
                    if rec.kind != "place-order" {
                        return TxOutcome::Refusal(PlaceFailureRefusal::RequestConflict);
                    }
                    let ord = match tx.load_order(&rec.subject).await {
                        Ok(Some(o)) => o,
                        Ok(None) => {
                            return TxOutcome::Commit(CommitError::Unavailable(format!(
                                "replayed order {} missing",
                                rec.subject
                            )));
                        }
                        Err(e) => return TxOutcome::Commit(e),
                    };
                    if let Err(e) = tx.commit().await {
                        return TxOutcome::Commit(e);
                    }
                    return TxOutcome::Committed(ord);
                }
                Ok(None) => {}
            }

            let codes: Vec<String> = input.lines.iter().map(|l| l.product_code.clone()).collect();
            let products = match tx.load_products(&codes).await {
                Ok(p) => p,
                Err(e) => return TxOutcome::Commit(e),
            };

            // Validate before consuming a sequence number where possible, using a temporary placeholder
            // or allocate right before place. Since order_number_seq only matters when order succeeds,
            // run validation first with a probe order number and allocate real sequence only on Ok!
            let probe = order::place(
                "O-0".to_owned(),
                input.customer_id.clone(),
                input.customer_email.clone(),
                input.delivery_date,
                input.delivery_address.clone(),
                input.delivery_note.clone(),
                &input.lines,
                &products,
                now,
            );
            if let Err(refusal) = probe {
                return TxOutcome::Refusal(PlaceFailureRefusal::Invalid(refusal));
            }

            let order_number = match tx.next_order_number().await {
                Ok(n) => n,
                Err(e) => return TxOutcome::Commit(e),
            };
            let (new_order, event) = match order::place(
                order_number.clone(),
                input.customer_id.clone(),
                input.customer_email.clone(),
                input.delivery_date,
                input.delivery_address.clone(),
                input.delivery_note.clone(),
                &input.lines,
                &products,
                now,
            ) {
                Ok(pair) => pair,
                Err(refusal) => return TxOutcome::Refusal(PlaceFailureRefusal::Invalid(refusal)),
            };

            if let Err(e) = tx.insert_order(&new_order).await {
                return TxOutcome::Commit(e);
            }
            if let Err(e) = tx.append_events(&[event], now).await {
                return TxOutcome::Commit(e);
            }
            if let Err(e) = tx
                .record_request(
                    &input.customer_id,
                    &input.request_id,
                    "place-order",
                    &fp,
                    &order_number,
                    "placed",
                    None,
                    now,
                )
                .await
            {
                return TxOutcome::Commit(e);
            }
            match tx.commit().await {
                Ok(()) => TxOutcome::Committed(new_order),
                Err(e) => TxOutcome::Commit(e),
            }
        })
        .await
    }

    /// UC-010 Track an order.
    pub async fn track_order(
        &self,
        customer_id: &str,
        order_number: &str,
    ) -> Result<TrackedOrder, Failure<TrackRefusal>> {
        let now = self.clock.now();
        match self.store.read_order(order_number).await {
            Ok(Some(order)) if order.customer_id == customer_id => Ok(TrackedOrder { order, now }),
            Ok(_) => Err(Failure::Refusal(TrackRefusal::OrderNotFound)),
            Err(CommitError::Conflict) => Err(Failure::Unavailable(
                "optimistic concurrency conflict".to_owned(),
            )),
            Err(CommitError::Unavailable(msg)) => Err(Failure::Unavailable(msg)),
        }
    }

    /// UC-003 Cancel an order.
    pub async fn cancel_order(
        &self,
        customer_id: &str,
        request_id: &str,
        order_number: &str,
    ) -> Result<(String, CancellationReason), Failure<CancelFailureRefusal>> {
        let fp = fingerprints::cancel_order(order_number);
        command::once(3, || async {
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
                CancelFailureRefusal::RequestConflict,
            ) {
                Err(r) => return TxOutcome::Refusal(r),
                Ok(Some(rec)) => {
                    if rec.kind != "cancel-order" {
                        return TxOutcome::Refusal(CancelFailureRefusal::RequestConflict);
                    }
                    let Some(reason) = parse_cancellation_reason(&rec.outcome) else {
                        return TxOutcome::Commit(CommitError::Unavailable(format!(
                            "corrupt cancellation reason in request journal: {}",
                            rec.outcome
                        )));
                    };
                    if let Err(e) = tx.commit().await {
                        return TxOutcome::Commit(e);
                    }
                    return TxOutcome::Committed((rec.subject, reason));
                }
                Ok(None) => {}
            }

            let ord_opt = match tx.load_order(order_number).await {
                Ok(o) => o,
                Err(e) => return TxOutcome::Commit(e),
            };
            let prev_version = ord_opt.as_ref().map(|o| o.version).unwrap_or(0);
            let (updated, reason, evt_opt) = match order::cancel(ord_opt.as_ref(), customer_id, now)
            {
                Ok(res) => res,
                Err(refusal) => return TxOutcome::Refusal(CancelFailureRefusal::Failed(refusal)),
            };
            if updated.version != prev_version
                && let Err(e) = tx.update_order(&updated, prev_version).await
            {
                return TxOutcome::Commit(e);
            }
            if let Some(evt) = evt_opt
                && let Err(e) = tx.append_events(&[evt], now).await
            {
                return TxOutcome::Commit(e);
            }
            if let Err(e) = tx
                .record_request(
                    customer_id,
                    request_id,
                    "cancel-order",
                    &fp,
                    order_number,
                    reason.as_str(),
                    None,
                    now,
                )
                .await
            {
                return TxOutcome::Commit(e);
            }
            match tx.commit().await {
                Ok(()) => TxOutcome::Committed((order_number.to_owned(), reason)),
                Err(e) => TxOutcome::Commit(e),
            }
        })
        .await
    }

    /// UC-009 Request a line refund.
    pub async fn request_line_refund(
        &self,
        customer_id: &str,
        request_id: &str,
        order_number: &str,
        product_code: &str,
        reason_raw: &str,
    ) -> Result<RefundRecord, Failure<LineRefundFailureRefusal>> {
        let fp = fingerprints::request_line_refund(order_number, product_code, reason_raw);
        command::once(3, || async {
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
                LineRefundFailureRefusal::RequestConflict,
            ) {
                Err(r) => return TxOutcome::Refusal(r),
                Ok(Some(rec)) => {
                    if rec.kind != "request-line-refund" {
                        return TxOutcome::Refusal(LineRefundFailureRefusal::RequestConflict);
                    }
                    let ord = match tx.load_order(&rec.subject).await {
                        Ok(Some(o)) => o,
                        Ok(None) => {
                            return TxOutcome::Commit(CommitError::Unavailable(format!(
                                "replayed refund order {} missing",
                                rec.subject
                            )));
                        }
                        Err(e) => return TxOutcome::Commit(e),
                    };
                    let Some(ref_id) = rec.reference.as_deref() else {
                        return TxOutcome::Commit(CommitError::Unavailable(
                            "replayed refund journal missing reference".to_owned(),
                        ));
                    };
                    let Some(refund) = ord.refunds.into_iter().find(|r| r.reference == ref_id)
                    else {
                        return TxOutcome::Commit(CommitError::Unavailable(format!(
                            "replayed refund {ref_id} missing on order {}",
                            rec.subject
                        )));
                    };
                    if let Err(e) = tx.commit().await {
                        return TxOutcome::Commit(e);
                    }
                    return TxOutcome::Committed(refund);
                }
                Ok(None) => {}
            }

            let ord_opt = match tx.load_order(order_number).await {
                Ok(o) => o,
                Err(e) => return TxOutcome::Commit(e),
            };
            // Validate before consuming refund sequence
            if let Err(refusal) = order::request_line_refund(
                ord_opt.as_ref(),
                customer_id,
                product_code,
                reason_raw,
                "REF-0".to_owned(),
                now,
            ) {
                return TxOutcome::Refusal(LineRefundFailureRefusal::Failed(refusal));
            }
            let prev_version = ord_opt.as_ref().map(|o| o.version).unwrap_or(0);
            let ref_id = match tx.next_refund_reference().await {
                Ok(r) => r,
                Err(e) => return TxOutcome::Commit(e),
            };
            let (updated, refund, event) = match order::request_line_refund(
                ord_opt.as_ref(),
                customer_id,
                product_code,
                reason_raw,
                ref_id.clone(),
                now,
            ) {
                Ok(res) => res,
                Err(refusal) => {
                    return TxOutcome::Refusal(LineRefundFailureRefusal::Failed(refusal));
                }
            };
            if let Err(e) = tx.update_order(&updated, prev_version).await {
                return TxOutcome::Commit(e);
            }
            if let Err(e) = tx.append_events(&[event], now).await {
                return TxOutcome::Commit(e);
            }
            if let Err(e) = tx
                .record_request(
                    customer_id,
                    request_id,
                    "request-line-refund",
                    &fp,
                    order_number,
                    "granted",
                    Some(&ref_id),
                    now,
                )
                .await
            {
                return TxOutcome::Commit(e);
            }
            match tx.commit().await {
                Ok(()) => TxOutcome::Committed(refund),
                Err(e) => TxOutcome::Commit(e),
            }
        })
        .await
    }

    /// UC-011 Add a product.
    pub async fn add_product(
        &self,
        merchandiser_id: &str,
        request_id: &str,
        code: &str,
        name: &str,
        selling_method: &str,
        price_cents: i64,
    ) -> Result<String, Failure<CatalogueFailureRefusal>> {
        let fp = fingerprints::add_product(code, name, selling_method, price_cents);
        self.run_catalogue_command(
            merchandiser_id,
            request_id,
            "add-product",
            &fp,
            code,
            true,
            |existing| catalogue::add_product(existing, code, name, selling_method, price_cents),
        )
        .await
    }

    /// UC-012 Set a product price.
    pub async fn set_product_price(
        &self,
        merchandiser_id: &str,
        request_id: &str,
        code: &str,
        price_cents: i64,
    ) -> Result<String, Failure<CatalogueFailureRefusal>> {
        let fp = fingerprints::set_product_price(code, price_cents);
        self.run_catalogue_command(
            merchandiser_id,
            request_id,
            "set-product-price",
            &fp,
            code,
            false,
            |existing| catalogue::set_price(existing, price_cents),
        )
        .await
    }

    /// UC-013 Change product offer status.
    pub async fn change_offer_status(
        &self,
        merchandiser_id: &str,
        request_id: &str,
        code: &str,
        offer_status: &str,
    ) -> Result<String, Failure<CatalogueFailureRefusal>> {
        let fp = fingerprints::change_offer_status(code, offer_status);
        self.run_catalogue_command(
            merchandiser_id,
            request_id,
            "change-offer-status",
            &fp,
            code,
            false,
            |existing| catalogue::change_offer_status(existing, offer_status),
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    async fn run_catalogue_command<F>(
        &self,
        requester: &str,
        request_id: &str,
        kind: &str,
        fp: &str,
        code: &str,
        is_insert: bool,
        decide: F,
    ) -> Result<String, Failure<CatalogueFailureRefusal>>
    where
        F: Fn(
            Option<&ordering_domain::types::Product>,
        ) -> Result<ordering_domain::types::Product, CatalogueRefusal>,
    {
        command::once(3, || async {
            let now = self.clock.now();
            let mut tx = match self.store.begin().await {
                Ok(t) => t,
                Err(e) => return TxOutcome::Commit(e),
            };
            let existing_req = match tx.lookup_request(requester, request_id).await {
                Ok(rec) => rec,
                Err(e) => return TxOutcome::Commit(e),
            };
            match command::check_journal(
                existing_req.map(|r| (r.fingerprint.clone(), r)),
                fp,
                CatalogueFailureRefusal::RequestConflict,
            ) {
                Err(r) => return TxOutcome::Refusal(r),
                Ok(Some(rec)) => {
                    if rec.kind != kind {
                        return TxOutcome::Refusal(CatalogueFailureRefusal::RequestConflict);
                    }
                    if let Err(e) = tx.commit().await {
                        return TxOutcome::Commit(e);
                    }
                    return TxOutcome::Committed(rec.subject);
                }
                Ok(None) => {}
            }

            let existing_prod = match tx.load_product(code).await {
                Ok(p) => p,
                Err(e) => return TxOutcome::Commit(e),
            };
            let prev_version = existing_prod.as_ref().map(|p| p.version).unwrap_or(0);
            let prod = match decide(existing_prod.as_ref()) {
                Ok(p) => p,
                Err(r) => return TxOutcome::Refusal(CatalogueFailureRefusal::Failed(r)),
            };
            if is_insert {
                if let Err(e) = tx.insert_product(&prod).await {
                    return TxOutcome::Commit(e);
                }
            } else if let Err(e) = tx.update_product(&prod, prev_version).await {
                return TxOutcome::Commit(e);
            }
            if let Err(e) = tx
                .record_request(requester, request_id, kind, fp, &prod.code, "ok", None, now)
                .await
            {
                return TxOutcome::Commit(e);
            }
            match tx.commit().await {
                Ok(()) => TxOutcome::Committed(prod.code),
                Err(e) => TxOutcome::Commit(e),
            }
        })
        .await
    }

    /// Applies an incoming Billing or Shipping event idempotently (ORD-R001..ORD-R009).
    pub async fn handle_event(&self, incoming: IncomingEvent) -> Result<(), CommitError> {
        let event_id = incoming.event_id().to_owned();
        let order_number = incoming.order_number().to_owned();
        reaction::once(3, || async {
            let now = self.clock.now();
            let mut tx = self.store.begin().await?;
            if tx.is_event_handled(&event_id).await? {
                tx.commit().await?;
                return Ok(());
            }
            if let Some(ord) = tx.load_order(&order_number).await? {
                let prev_version = ord.version;
                let (updated, events) = match &incoming {
                    IncomingEvent::PaymentAuthorized {
                        authorized_cents,
                        occurred_at,
                        ..
                    } => order::confirm(&ord, *authorized_cents, *occurred_at),
                    IncomingEvent::PaymentDeclined {
                        reason,
                        occurred_at,
                        ..
                    } => (
                        order::record_payment_declined(&ord, reason.clone(), *occurred_at),
                        Vec::new(),
                    ),
                    IncomingEvent::PaymentLapsed { occurred_at, .. } => {
                        order::cancel_lapsed(&ord, *occurred_at)
                    }
                    IncomingEvent::PaymentCaptured {
                        captured_cents,
                        released_cents,
                        occurred_at,
                        ..
                    } => (
                        order::record_payment_captured(
                            &ord,
                            *captured_cents,
                            *released_cents,
                            *occurred_at,
                        ),
                        Vec::new(),
                    ),
                    IncomingEvent::PaymentVoided {
                        released_cents,
                        occurred_at,
                        ..
                    } => (
                        order::record_payment_voided(&ord, *released_cents, *occurred_at),
                        Vec::new(),
                    ),
                    IncomingEvent::PaymentRefunded {
                        refund_reference,
                        occurred_at,
                        ..
                    } => (
                        order::record_refund_paid(&ord, refund_reference, *occurred_at),
                        Vec::new(),
                    ),
                    IncomingEvent::ShipmentPicked {
                        lines, occurred_at, ..
                    } => {
                        let picked_map: std::collections::HashMap<_, _> =
                            lines.iter().cloned().collect();
                        order::finalize_total(&ord, &picked_map, *occurred_at)
                    }
                    IncomingEvent::ShipmentUnfulfillable { occurred_at, .. } => {
                        order::cancel_unfulfillable(&ord, *occurred_at)
                    }
                    IncomingEvent::ShipmentDispatched {
                        carrier_id,
                        tracking_number,
                        handed_over_at,
                        occurred_at,
                        ..
                    } => (
                        order::record_dispatch(
                            &ord,
                            carrier_id.clone(),
                            tracking_number.clone(),
                            *handed_over_at,
                            *occurred_at,
                        ),
                        Vec::new(),
                    ),
                    IncomingEvent::ShipmentDelivered {
                        delivered_at,
                        occurred_at,
                        ..
                    } => (
                        order::record_delivery(&ord, *delivered_at, *occurred_at),
                        Vec::new(),
                    ),
                    IncomingEvent::DeliveryFailed {
                        failure_reason,
                        occurred_at,
                        ..
                    } => {
                        let needs_refund = matches!(
                            ord.stage,
                            OrderStage::Dispatched {
                                final_total_cents,
                                ..
                            } if final_total_cents >= 1
                        ) && matches!(
                            failure_reason,
                            FailureReason::ParcelLost | FailureReason::ParcelDamaged
                        );
                        let refund_ref = if needs_refund {
                            tx.next_refund_reference().await?
                        } else {
                            String::new()
                        };
                        order::record_delivery_failure(
                            &ord,
                            *failure_reason,
                            || refund_ref,
                            *occurred_at,
                        )
                    }
                };
                tx.update_order(&updated, prev_version).await?;
                if !events.is_empty() {
                    tx.append_events(&events, now).await?;
                }
            }
            tx.mark_event_handled(&event_id, now).await?;
            tx.commit().await
        })
        .await
    }

    /// UC-014 Browse the offered catalogue (`customer`).
    pub async fn browse_offered_catalogue(
        &self,
        q: Option<&str>,
        selling_method: Option<&str>,
        sort: Option<&str>,
        limit: Option<&str>,
        cursor: Option<&str>,
    ) -> Result<PageResult<OfferedProductView>, Failure<OfferedCatalogueRefusal>> {
        let query = OfferedCatalogueQuery::validate(q, selling_method, sort, limit, cursor)
            .map_err(Failure::Refusal)?;
        self.store
            .query_offered_catalogue(&query)
            .await
            .map_err(map_query_commit_err)
    }

    /// UC-015 List catalogue products (`merchandiser`).
    pub async fn list_catalogue_products(
        &self,
        q: Option<&str>,
        offer_status: Option<&str>,
        selling_method: Option<&str>,
        sort: Option<&str>,
        limit: Option<&str>,
        cursor: Option<&str>,
    ) -> Result<PageResult<CatalogueProductView>, Failure<CatalogueProductsRefusal>> {
        let query =
            CatalogueProductsQuery::validate(q, offer_status, selling_method, sort, limit, cursor)
                .map_err(Failure::Refusal)?;
        self.store
            .query_catalogue_products(&query)
            .await
            .map_err(map_query_commit_err)
    }

    /// UC-016 List customer orders (`customer`).
    pub async fn list_customer_orders(
        &self,
        customer_id: &str,
        q: Option<&str>,
        stage: Option<&str>,
        sort: Option<&str>,
        limit: Option<&str>,
        cursor: Option<&str>,
    ) -> Result<PageResult<OrderSummary>, Failure<CustomerOrdersRefusal>> {
        let query = CustomerOrdersQuery::validate(customer_id, q, stage, sort, limit, cursor)
            .map_err(Failure::Refusal)?;
        let now = self.clock.now();
        self.store
            .query_customer_orders(&query, now)
            .await
            .map_err(map_query_commit_err)
    }
}

fn map_query_commit_err<R>(err: CommitError) -> Failure<R> {
    match err {
        CommitError::Conflict => Failure::Unavailable("optimistic concurrency conflict".to_owned()),
        CommitError::Unavailable(msg) => Failure::Unavailable(msg),
    }
}

fn parse_cancellation_reason(raw: &str) -> Option<CancellationReason> {
    match raw {
        "customer-request" => Some(CancellationReason::CustomerRequest),
        "payment-lapsed" => Some(CancellationReason::PaymentLapsed),
        "shipment-unfulfillable" => Some(CancellationReason::ShipmentUnfulfillable),
        _ => None,
    }
}
