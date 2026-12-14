//! Shipping use cases (UC-005..UC-008, UC-017) and event reactions (SHP-R001, SHP-R002).
//! @implements UC-005, UC-006, UC-007, UC-008, UC-017, SHP-R001, SHP-R002, BR-GEN-001, BR-GEN-003, BR-GEN-004, FR-GEN-008, FR-GEN-015

use chrono::{DateTime, Utc};
use clock::Clock;
use shipping_domain::queries::{
    CarrierShipmentSummary, CarrierShipmentsQuery, CarrierShipmentsRefusal, PageResult,
};
use shipping_domain::shipment::{
    self, DeliveryOutcomeRefusal, DispatchError, DispatchRefusal, PickLineInput, PickRefusal,
    Shipment,
};
use workflow::command::{self, TxOutcome};
use workflow::{CommitError, Failure, reaction};

use crate::fingerprints;
use crate::ports::{IncomingEvent, ShippingStore, ShippingTx};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PickFailureRefusal {
    RequestConflict,
    Failed(PickRefusal),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DispatchConfirmation {
    pub order_number: String,
    pub carrier_id: String,
    pub tracking_number: String,
    pub handed_over_at: DateTime<Utc>,
}

/// Application service for the Shipping bounded context.
pub struct ShippingService<S, C> {
    store: S,
    clock: C,
}

impl<S, C> ShippingService<S, C>
where
    S: ShippingStore,
    C: Clock,
{
    pub fn new(store: S, clock: C) -> Self {
        Self { store, clock }
    }

    /// UC-005 View the picking list.
    pub async fn view_picking_list(&self) -> Result<Vec<Shipment>, Failure<()>> {
        let now = self.clock.now();
        match self.store.list_awaiting_picking(now).await {
            Ok(shipments) => Ok(shipment::picking_list(&shipments, now)),
            Err(CommitError::Conflict) => Err(Failure::Unavailable(
                "optimistic concurrency conflict".to_owned(),
            )),
            Err(CommitError::Unavailable(msg)) => Err(Failure::Unavailable(msg)),
        }
    }

    /// UC-017 List carrier shipments.
    #[allow(clippy::too_many_arguments)]
    pub async fn list_carrier_shipments(
        &self,
        carrier_id: &str,
        q: Option<&str>,
        stage: Option<&str>,
        delivery_date: Option<&str>,
        sort: Option<&str>,
        limit: Option<&str>,
        cursor: Option<&str>,
    ) -> Result<PageResult<CarrierShipmentSummary>, Failure<CarrierShipmentsRefusal>> {
        let query = CarrierShipmentsQuery::validate(
            carrier_id,
            q,
            stage,
            delivery_date,
            sort,
            limit,
            cursor,
        )
        .map_err(Failure::Refusal)?;
        match self.store.query_carrier_shipments(&query).await {
            Ok(page) => Ok(page),
            Err(CommitError::Conflict) => Err(Failure::Unavailable(
                "optimistic concurrency conflict".to_owned(),
            )),
            Err(CommitError::Unavailable(msg)) => Err(Failure::Unavailable(msg)),
        }
    }

    /// UC-006 Pick a shipment.
    pub async fn pick_shipment(
        &self,
        picker_id: &str,
        request_id: &str,
        order_number: &str,
        lines: &[PickLineInput],
    ) -> Result<String, Failure<PickFailureRefusal>> {
        // Check picking-result-unreadable (blank product_code) before idempotence per x-spec-refusals priority
        if let Err(problems) = shipment::check_picking_readability(lines) {
            return Err(Failure::Refusal(PickFailureRefusal::Failed(
                PickRefusal::PickingResultUnreadable(problems),
            )));
        }

        let fp = fingerprints::pick_shipment(order_number, lines);
        command::once(3, || async {
            let now = self.clock.now();
            let mut tx = match self.store.begin().await {
                Ok(t) => t,
                Err(e) => return TxOutcome::Commit(e),
            };
            let existing = match tx.lookup_request(picker_id, request_id).await {
                Ok(rec) => rec,
                Err(e) => return TxOutcome::Commit(e),
            };
            match command::check_journal(
                existing.map(|r| (r.fingerprint.clone(), r)),
                &fp,
                PickFailureRefusal::RequestConflict,
            ) {
                Err(r) => return TxOutcome::Refusal(r),
                Ok(Some(rec)) => {
                    if rec.kind != "pick-shipment" {
                        return TxOutcome::Refusal(PickFailureRefusal::RequestConflict);
                    }
                    if let Err(e) = tx.commit().await {
                        return TxOutcome::Commit(e);
                    }
                    return TxOutcome::Committed(rec.outcome);
                }
                Ok(None) => {}
            }

            let ship_opt = match tx.load_shipment(order_number).await {
                Ok(s) => s,
                Err(e) => return TxOutcome::Commit(e),
            };
            let prev_version = ship_opt.as_ref().map(|s| s.version).unwrap_or(0);
            let (updated, evt_opt) = match shipment::pick(ship_opt.as_ref(), lines, now) {
                Ok(pair) => pair,
                Err(r) => return TxOutcome::Refusal(PickFailureRefusal::Failed(r)),
            };
            let stage_name = updated.stage.as_str().to_owned();
            if updated.version != prev_version
                && let Err(e) = tx.update_shipment(&updated, prev_version).await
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
                    picker_id,
                    request_id,
                    "pick-shipment",
                    &fp,
                    order_number,
                    &stage_name,
                    None,
                    now,
                )
                .await
            {
                return TxOutcome::Commit(e);
            }
            match tx.commit().await {
                Ok(()) => TxOutcome::Committed(stage_name),
                Err(e) => TxOutcome::Commit(e),
            }
        })
        .await
    }

    /// UC-007 Dispatch a shipment (natural idempotence by order number; atomic UC-007 3d escalation).
    pub async fn dispatch_shipment(
        &self,
        carrier_id: &str,
        order_number: &str,
        tracking_number: &str,
        handed_over_at: DateTime<Utc>,
    ) -> Result<DispatchConfirmation, Failure<DispatchRefusal>> {
        command::once(3, || async {
            let now = self.clock.now();
            let mut tx = match self.store.begin().await {
                Ok(t) => t,
                Err(e) => return TxOutcome::Commit(e),
            };
            let ship_opt = match tx.load_shipment(order_number).await {
                Ok(s) => s,
                Err(e) => return TxOutcome::Commit(e),
            };
            let tracking_taken = match tx
                .is_tracking_number_taken_by_other(tracking_number, order_number)
                .await
            {
                Ok(taken) => taken,
                Err(e) => return TxOutcome::Commit(e),
            };
            let prev_version = ship_opt.as_ref().map(|s| s.version).unwrap_or(0);
            match shipment::dispatch(
                ship_opt.as_ref(),
                carrier_id,
                tracking_number,
                handed_over_at,
                tracking_taken,
                now,
            ) {
                Err(DispatchError {
                    refusal,
                    escalation: None,
                }) => TxOutcome::Refusal(refusal),
                Err(DispatchError {
                    refusal,
                    escalation: Some(esc),
                }) => {
                    // UC-007 3d: atomically record collected-after-cancellation once per (kind, order_number)
                    // in the SAME transaction, then return 409 shipment-cancelled.
                    if let Err(e) = tx.record_escalation_once(&esc).await {
                        return TxOutcome::Commit(e);
                    }
                    if let Err(e) = tx.commit().await {
                        return TxOutcome::Commit(e);
                    }
                    TxOutcome::Refusal(refusal)
                }
                Ok((updated, evt_opt)) => {
                    if updated.version != prev_version
                        && let Err(e) = tx.update_shipment(&updated, prev_version).await
                    {
                        return TxOutcome::Commit(e);
                    }
                    if let Some(evt) = evt_opt
                        && let Err(e) = tx.append_events(&[evt], now).await
                    {
                        return TxOutcome::Commit(e);
                    }
                    match tx.commit().await {
                        Ok(()) => TxOutcome::Committed(DispatchConfirmation {
                            order_number: order_number.to_owned(),
                            carrier_id: carrier_id.to_owned(),
                            tracking_number: tracking_number.to_owned(),
                            handed_over_at,
                        }),
                        Err(e) => TxOutcome::Commit(e),
                    }
                }
            }
        })
        .await
    }

    /// UC-008 Report a delivery outcome (natural idempotence by order number).
    pub async fn report_delivery_outcome(
        &self,
        carrier_id: &str,
        order_number: &str,
        outcome_raw: &str,
        delivered_at: Option<DateTime<Utc>>,
        failure_reason: Option<&str>,
    ) -> Result<String, Failure<DeliveryOutcomeRefusal>> {
        let outcome =
            match shipment::parse_delivery_outcome(outcome_raw, delivered_at, failure_reason) {
                Ok(o) => o,
                Err(r) => return Err(Failure::Refusal(r)),
            };

        command::once(3, || async {
            let now = self.clock.now();
            let mut tx = match self.store.begin().await {
                Ok(t) => t,
                Err(e) => return TxOutcome::Commit(e),
            };
            let ship_opt = match tx.load_shipment(order_number).await {
                Ok(s) => s,
                Err(e) => return TxOutcome::Commit(e),
            };
            let prev_version = ship_opt.as_ref().map(|s| s.version).unwrap_or(0);
            let (updated, evt_opt) = match shipment::report_delivery_outcome(
                ship_opt.as_ref(),
                carrier_id,
                outcome,
                now,
            ) {
                Ok(pair) => pair,
                Err(r) => return TxOutcome::Refusal(r),
            };
            let stage_name = updated.stage.as_str().to_owned();
            if updated.version != prev_version
                && let Err(e) = tx.update_shipment(&updated, prev_version).await
            {
                return TxOutcome::Commit(e);
            }
            if let Some(evt) = evt_opt
                && let Err(e) = tx.append_events(&[evt], now).await
            {
                return TxOutcome::Commit(e);
            }
            match tx.commit().await {
                Ok(()) => TxOutcome::Committed(stage_name),
                Err(e) => TxOutcome::Commit(e),
            }
        })
        .await
    }

    /// Handles incoming Ordering events (SHP-R001, SHP-R002) idempotently.
    pub async fn handle_event(&self, incoming: IncomingEvent) -> Result<(), CommitError> {
        let event_id = incoming.event_id().to_owned();
        reaction::once(3, || async {
            let now = self.clock.now();
            let mut tx = self.store.begin().await?;
            if tx.is_event_handled(&event_id).await? {
                tx.commit().await?;
                return Ok(());
            }

            match &incoming {
                IncomingEvent::OrderConfirmed {
                    order_number,
                    delivery_date,
                    order_cut_off,
                    delivery_address,
                    delivery_note,
                    lines,
                    ..
                } => {
                    let existing = tx.load_shipment(order_number).await?;
                    let (ship, created) = shipment::on_order_confirmed(
                        existing.as_ref(),
                        order_number.clone(),
                        *delivery_date,
                        *order_cut_off,
                        delivery_address.clone(),
                        delivery_note.clone(),
                        lines.clone(),
                    );
                    if created {
                        tx.insert_shipment(&ship).await?;
                    }
                }
                IncomingEvent::OrderCancelled { order_number, .. } => {
                    if let Some(ship) = tx.load_shipment(order_number).await? {
                        let prev_version = ship.version;
                        let (updated, esc_opt) = shipment::cancel_shipment(&ship, now);
                        if updated.version != prev_version {
                            tx.update_shipment(&updated, prev_version).await?;
                        }
                        if let Some(esc) = esc_opt {
                            tx.record_escalation_once(&esc).await?;
                        }
                    }
                }
            }

            tx.mark_event_handled(&event_id, now).await?;
            tx.commit().await
        })
        .await
    }
}
