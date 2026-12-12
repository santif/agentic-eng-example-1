//! Normalized PostgreSQL store implementing `ShippingStore` and `ShippingTx` over `shipping.*`.
//! @implements UC-005, UC-006, UC-007, UC-008, UC-017, SHP-R001, SHP-R002, BR-GEN-003, BR-GEN-004, BR-SHP-016, BR-SHP-017, ADR-0005

use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use pgkit::{StoreError, classify_sqlx_error};
use shipping_application::ports::{RequestRecord, ShippingStore, ShippingTx};
use shipping_domain::queries::{
    CarrierShipmentCursorBoundary, CarrierShipmentSort, CarrierShipmentStageFilter,
    CarrierShipmentSummary, CarrierShipmentsQuery, PageResult,
};
use shipping_domain::shipment::{
    DeliveryAddress, FailureReason, Quantity, SellingMethod, Shipment, ShipmentLine, ShipmentStage,
    ShippingEscalation, ShippingEvent,
};
use sqlx::postgres::Postgres;
use sqlx::{FromRow, PgPool, QueryBuilder, Transaction};
use uuid::Uuid;
use workflow::CommitError;

use crate::messaging::events_dto::encode_outgoing;

const SCHEMA: &str = "shipping";

#[derive(Clone)]
pub struct PgShippingStore {
    pool: PgPool,
}

impl PgShippingStore {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    pub fn pool(&self) -> &PgPool {
        &self.pool
    }
}

pub struct PgShippingTx<'a> {
    tx: Transaction<'a, Postgres>,
}

fn map_store_err(err: StoreError) -> CommitError {
    match err {
        StoreError::Sql(sql_err) => classify_sqlx_error(&sql_err),
        other => CommitError::Unavailable(other.to_string()),
    }
}

#[derive(FromRow)]
struct ShipmentRow {
    order_number: String,
    version: i32,
    stage: String,
    delivery_date: NaiveDate,
    order_cut_off: DateTime<Utc>,
    recipient_name: String,
    street_and_number: String,
    city: String,
    postcode: String,
    delivery_note: Option<String>,
    picked_at: Option<DateTime<Utc>>,
    carrier_id: Option<String>,
    tracking_number: Option<String>,
    handed_over_at: Option<DateTime<Utc>>,
    dispatch_recorded_at: Option<DateTime<Utc>>,
    delivered_at: Option<DateTime<Utc>>,
    failure_reason: Option<String>,
    cancelled_at: Option<DateTime<Utc>>,
}

#[derive(FromRow)]
struct ShipmentLineRow {
    product_code: String,
    product_name: String,
    requested_grams: Option<i32>,
    requested_pieces: Option<i32>,
    picked_grams: Option<i32>,
    picked_pieces: Option<i32>,
}

#[async_trait]
impl ShippingStore for PgShippingStore {
    type Tx = PgShippingTx<'static>;

    async fn begin(&self) -> Result<Self::Tx, CommitError> {
        let tx = self
            .pool
            .begin()
            .await
            .map_err(|e| classify_sqlx_error(&e))?;
        Ok(PgShippingTx { tx })
    }

    async fn list_awaiting_picking(
        &self,
        now: DateTime<Utc>,
    ) -> Result<Vec<Shipment>, CommitError> {
        let rows = sqlx::query_as::<_, ShipmentRow>(
            "SELECT order_number, version, stage, delivery_date, order_cut_off, \
                    recipient_name, street_and_number, city, postcode, delivery_note, \
                    picked_at, carrier_id, tracking_number, handed_over_at, dispatch_recorded_at, \
                    delivered_at, failure_reason, cancelled_at \
             FROM shipping.shipments \
             WHERE stage = 'awaiting-picking' AND order_cut_off <= $1 \
             ORDER BY delivery_date ASC, order_number ASC",
        )
        .bind(now)
        .fetch_all(&self.pool)
        .await
        .map_err(|e| classify_sqlx_error(&e))?;

        let mut shipments = Vec::with_capacity(rows.len());
        for row in rows {
            let line_rows = sqlx::query_as::<_, ShipmentLineRow>(
                "SELECT product_code, product_name, requested_grams, requested_pieces, \
                        picked_grams, picked_pieces \
                 FROM shipping.shipment_lines WHERE order_number = $1 ORDER BY position ASC",
            )
            .bind(&row.order_number)
            .fetch_all(&self.pool)
            .await
            .map_err(|e| classify_sqlx_error(&e))?;
            shipments.push(hydrate_shipment(row, line_rows).map_err(map_store_err)?);
        }
        Ok(shipments)
    }

    async fn query_carrier_shipments(
        &self,
        query: &CarrierShipmentsQuery,
    ) -> Result<PageResult<CarrierShipmentSummary>, CommitError> {
        if query.search.as_deref().is_some_and(|s| s.contains('\0')) {
            return Ok(PageResult {
                items: Vec::new(),
                next_cursor: None,
            });
        }
        let mut qb = QueryBuilder::<Postgres>::new(
            "SELECT s.order_number, s.stage, s.delivery_date, s.order_cut_off, \
                    s.recipient_name, s.street_and_number, s.city, s.postcode, s.delivery_note, \
                    (SELECT COUNT(*) FROM shipping.shipment_lines l WHERE l.order_number = s.order_number) AS line_count, \
                    s.carrier_id, s.tracking_number, s.handed_over_at, s.delivered_at, s.failure_reason \
             FROM shipping.shipments s ",
        );
        if query.carrier_id.contains('\0') {
            qb.push("WHERE s.stage = 'picked'");
        } else {
            qb.push(
                "WHERE (s.stage = 'picked' OR (s.stage IN ('dispatched', 'delivered', 'delivery-failed') AND s.carrier_id = ",
            );
            qb.push_bind(&query.carrier_id).push("))");
        }

        if let Some(st) = query.stage {
            qb.push(" AND s.stage = ").push_bind(st.as_str());
        }
        if let Some(dd) = query.delivery_date {
            qb.push(" AND s.delivery_date = ").push_bind(dd);
        }
        if let Some(needle) = query.search.as_deref() {
            let pat = escape_like_substring(needle);
            qb.push(" AND (LOWER(s.order_number) LIKE ")
                .push_bind(pat.clone())
                .push(" ESCAPE '\\' OR LOWER(s.postcode) LIKE ")
                .push_bind(pat.clone())
                .push(" ESCAPE '\\' OR (s.tracking_number IS NOT NULL AND LOWER(s.tracking_number) LIKE ")
                .push_bind(pat)
                .push(" ESCAPE '\\'))");
        }
        if let Some(boundary) = &query.after {
            match boundary {
                CarrierShipmentCursorBoundary::DeliveryDateAsc {
                    delivery_date,
                    order_cut_off,
                    order_number,
                } => {
                    qb.push(" AND (s.delivery_date > ")
                        .push_bind(*delivery_date)
                        .push(" OR (s.delivery_date = ")
                        .push_bind(*delivery_date)
                        .push(" AND s.order_cut_off > ")
                        .push_bind(*order_cut_off)
                        .push(") OR (s.delivery_date = ")
                        .push_bind(*delivery_date)
                        .push(" AND s.order_cut_off = ")
                        .push_bind(*order_cut_off)
                        .push(" AND s.order_number COLLATE \"C\" > ")
                        .push_bind(order_number)
                        .push("))");
                }
                CarrierShipmentCursorBoundary::OrderNumberAsc { order_number } => {
                    qb.push(" AND s.order_number COLLATE \"C\" > ")
                        .push_bind(order_number);
                }
            }
        }

        match query.sort {
            CarrierShipmentSort::DeliveryDateAsc => {
                qb.push(
                    " ORDER BY s.delivery_date ASC, s.order_cut_off ASC, s.order_number COLLATE \"C\" ASC",
                );
            }
            CarrierShipmentSort::OrderNumberAsc => {
                qb.push(" ORDER BY s.order_number COLLATE \"C\" ASC");
            }
        }

        let page_len = query.limit.get();
        qb.push(" LIMIT ").push_bind((page_len as i64) + 1);

        let rows = qb
            .build_query_as::<CarrierShipmentSummaryRow>()
            .fetch_all(&self.pool)
            .await
            .map_err(|e| classify_sqlx_error(&e))?;

        let mut summaries = Vec::with_capacity(rows.len());
        for row in rows {
            summaries.push(hydrate_carrier_shipment_summary(row).map_err(map_store_err)?);
        }

        let has_more = summaries.len() > page_len;
        if has_more {
            summaries.truncate(page_len);
        }
        let next_cursor = if has_more {
            summaries.last().map(|last| {
                query.encode_cursor(&last.order_number, last.delivery_date, last.order_cut_off)
            })
        } else {
            None
        };

        Ok(PageResult {
            items: summaries,
            next_cursor,
        })
    }
}

#[derive(FromRow)]
struct CarrierShipmentSummaryRow {
    order_number: String,
    stage: String,
    delivery_date: NaiveDate,
    order_cut_off: DateTime<Utc>,
    recipient_name: String,
    street_and_number: String,
    city: String,
    postcode: String,
    delivery_note: Option<String>,
    line_count: i64,
    carrier_id: Option<String>,
    tracking_number: Option<String>,
    handed_over_at: Option<DateTime<Utc>>,
    delivered_at: Option<DateTime<Utc>>,
    failure_reason: Option<String>,
}

fn hydrate_carrier_shipment_summary(
    r: CarrierShipmentSummaryRow,
) -> Result<CarrierShipmentSummary, StoreError> {
    let Some(shipment_stage) = CarrierShipmentStageFilter::parse(&r.stage) else {
        return Err(StoreError::CorruptRow {
            field: "shipments.stage",
            detail: r.stage,
        });
    };
    let (carrier_id, tracking_number, handed_over_at, delivered_at, failure_reason) =
        match shipment_stage {
            CarrierShipmentStageFilter::Picked => (None, None, None, None, None),
            CarrierShipmentStageFilter::Dispatched => (
                Some(req_field(r.carrier_id, "shipments.carrier_id")?),
                Some(req_field(r.tracking_number, "shipments.tracking_number")?),
                Some(req_field(r.handed_over_at, "shipments.handed_over_at")?),
                None,
                None,
            ),
            CarrierShipmentStageFilter::Delivered => (
                Some(req_field(r.carrier_id, "shipments.carrier_id")?),
                Some(req_field(r.tracking_number, "shipments.tracking_number")?),
                Some(req_field(r.handed_over_at, "shipments.handed_over_at")?),
                Some(req_field(r.delivered_at, "shipments.delivered_at")?),
                None,
            ),
            CarrierShipmentStageFilter::DeliveryFailed => {
                let reason_str = req_field(r.failure_reason, "shipments.failure_reason")?;
                let Some(fr) = FailureReason::parse(&reason_str) else {
                    return Err(StoreError::CorruptRow {
                        field: "shipments.failure_reason",
                        detail: reason_str,
                    });
                };
                (
                    Some(req_field(r.carrier_id, "shipments.carrier_id")?),
                    Some(req_field(r.tracking_number, "shipments.tracking_number")?),
                    Some(req_field(r.handed_over_at, "shipments.handed_over_at")?),
                    None,
                    Some(fr),
                )
            }
        };

    Ok(CarrierShipmentSummary {
        order_number: r.order_number,
        shipment_stage,
        delivery_date: r.delivery_date,
        order_cut_off: r.order_cut_off,
        delivery_address: DeliveryAddress {
            recipient_name: r.recipient_name,
            street_and_number: r.street_and_number,
            city: r.city,
            postcode: r.postcode,
        },
        delivery_note: r.delivery_note,
        line_count: usize::try_from(r.line_count.max(0)).unwrap_or(0),
        carrier_id,
        tracking_number,
        handed_over_at,
        delivered_at,
        failure_reason,
    })
}

fn escape_like_substring(needle_lower: &str) -> String {
    let mut out = String::with_capacity(needle_lower.len() + 2);
    out.push('%');
    for ch in needle_lower.chars() {
        if matches!(ch, '\\' | '%' | '_') {
            out.push('\\');
        }
        out.push(ch);
    }
    out.push('%');
    out
}

#[async_trait]
impl ShippingTx for PgShippingTx<'static> {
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

    async fn load_shipment(&mut self, order_number: &str) -> Result<Option<Shipment>, CommitError> {
        let row = sqlx::query_as::<_, ShipmentRow>(
            "SELECT order_number, version, stage, delivery_date, order_cut_off, \
                    recipient_name, street_and_number, city, postcode, delivery_note, \
                    picked_at, carrier_id, tracking_number, handed_over_at, dispatch_recorded_at, \
                    delivered_at, failure_reason, cancelled_at \
             FROM shipping.shipments WHERE order_number = $1",
        )
        .bind(order_number)
        .fetch_optional(&mut *self.tx)
        .await
        .map_err(|e| classify_sqlx_error(&e))?;

        let Some(row) = row else {
            return Ok(None);
        };

        let line_rows = sqlx::query_as::<_, ShipmentLineRow>(
            "SELECT product_code, product_name, requested_grams, requested_pieces, \
                    picked_grams, picked_pieces \
             FROM shipping.shipment_lines WHERE order_number = $1 ORDER BY position ASC",
        )
        .bind(order_number)
        .fetch_all(&mut *self.tx)
        .await
        .map_err(|e| classify_sqlx_error(&e))?;

        let ship = hydrate_shipment(row, line_rows).map_err(map_store_err)?;
        Ok(Some(ship))
    }

    async fn insert_shipment(&mut self, ship: &Shipment) -> Result<(), CommitError> {
        let cols = extract_shipment_columns(ship);
        sqlx::query(
            "INSERT INTO shipping.shipments ( \
                order_number, version, stage, delivery_date, order_cut_off, \
                recipient_name, street_and_number, city, postcode, delivery_note, \
                picked_at, carrier_id, tracking_number, handed_over_at, dispatch_recorded_at, \
                delivered_at, failure_reason, cancelled_at \
             ) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16,$17,$18)",
        )
        .bind(&ship.order_number)
        .bind(ship.version)
        .bind(ship.stage.as_str())
        .bind(ship.delivery_date)
        .bind(ship.order_cut_off)
        .bind(&ship.delivery_address.recipient_name)
        .bind(&ship.delivery_address.street_and_number)
        .bind(&ship.delivery_address.city)
        .bind(&ship.delivery_address.postcode)
        .bind(&ship.delivery_note)
        .bind(cols.picked_at)
        .bind(cols.carrier_id)
        .bind(cols.tracking_number)
        .bind(cols.handed_over_at)
        .bind(cols.dispatch_recorded_at)
        .bind(cols.delivered_at)
        .bind(cols.failure_reason)
        .bind(cols.cancelled_at)
        .execute(&mut *self.tx)
        .await
        .map_err(|e| classify_sqlx_error(&e))?;

        for (idx, line) in ship.lines.iter().enumerate() {
            let (req_g, req_p) = match line.requested_quantity {
                Quantity::Grams(g) => (Some(g), None),
                Quantity::Pieces(p) => (None, Some(p)),
            };
            let (pick_g, pick_p) = match line.picked_quantity {
                Some(Quantity::Grams(g)) => (Some(g), None),
                Some(Quantity::Pieces(p)) => (None, Some(p)),
                None => (None, None),
            };
            sqlx::query(
                "INSERT INTO shipping.shipment_lines ( \
                    order_number, position, product_code, product_name, \
                    requested_grams, requested_pieces, picked_grams, picked_pieces \
                 ) VALUES ($1,$2,$3,$4,$5,$6,$7,$8)",
            )
            .bind(&ship.order_number)
            .bind((idx + 1) as i32)
            .bind(&line.product_code)
            .bind(&line.product_name)
            .bind(req_g)
            .bind(req_p)
            .bind(pick_g)
            .bind(pick_p)
            .execute(&mut *self.tx)
            .await
            .map_err(|e| classify_sqlx_error(&e))?;
        }
        Ok(())
    }

    async fn update_shipment(
        &mut self,
        ship: &Shipment,
        expected_version: i32,
    ) -> Result<(), CommitError> {
        let cols = extract_shipment_columns(ship);
        let res = sqlx::query(
            "UPDATE shipping.shipments SET \
                version = $1, stage = $2, picked_at = $3, carrier_id = $4, \
                tracking_number = $5, handed_over_at = $6, dispatch_recorded_at = $7, \
                delivered_at = $8, failure_reason = $9, cancelled_at = $10 \
             WHERE order_number = $11 AND version = $12",
        )
        .bind(ship.version)
        .bind(ship.stage.as_str())
        .bind(cols.picked_at)
        .bind(cols.carrier_id)
        .bind(cols.tracking_number)
        .bind(cols.handed_over_at)
        .bind(cols.dispatch_recorded_at)
        .bind(cols.delivered_at)
        .bind(cols.failure_reason)
        .bind(cols.cancelled_at)
        .bind(&ship.order_number)
        .bind(expected_version)
        .execute(&mut *self.tx)
        .await
        .map_err(|e| classify_sqlx_error(&e))?;

        if res.rows_affected() == 0 {
            return Err(CommitError::Conflict);
        }

        for (idx, line) in ship.lines.iter().enumerate() {
            let (pick_g, pick_p) = match line.picked_quantity {
                Some(Quantity::Grams(g)) => (Some(g), None),
                Some(Quantity::Pieces(p)) => (None, Some(p)),
                None => (None, None),
            };
            sqlx::query(
                "UPDATE shipping.shipment_lines \
                 SET picked_grams = $1, picked_pieces = $2 \
                 WHERE order_number = $3 AND position = $4",
            )
            .bind(pick_g)
            .bind(pick_p)
            .bind(&ship.order_number)
            .bind((idx + 1) as i32)
            .execute(&mut *self.tx)
            .await
            .map_err(|e| classify_sqlx_error(&e))?;
        }
        Ok(())
    }

    async fn is_tracking_number_taken_by_other(
        &mut self,
        tracking_number: &str,
        order_number: &str,
    ) -> Result<bool, CommitError> {
        sqlx::query_scalar::<_, bool>(
            "SELECT EXISTS(SELECT 1 FROM shipping.shipments \
             WHERE tracking_number = $1 AND order_number <> $2)",
        )
        .bind(tracking_number)
        .bind(order_number)
        .fetch_one(&mut *self.tx)
        .await
        .map_err(|e| classify_sqlx_error(&e))
    }

    async fn record_escalation_once(
        &mut self,
        esc: &ShippingEscalation,
    ) -> Result<(), CommitError> {
        sqlx::query(
            "INSERT INTO shipping.escalations \
                (kind, order_number, carrier_id, tracking_number, handed_over_at, recorded_at) \
             VALUES ($1,$2,$3,$4,$5,$6) \
             ON CONFLICT (kind, order_number) DO NOTHING",
        )
        .bind(esc.kind.as_str())
        .bind(&esc.order_number)
        .bind(&esc.carrier_id)
        .bind(&esc.tracking_number)
        .bind(esc.handed_over_at)
        .bind(esc.recorded_at)
        .execute(&mut *self.tx)
        .await
        .map_err(|e| classify_sqlx_error(&e))?;
        Ok(())
    }

    async fn append_events(
        &mut self,
        events: &[ShippingEvent],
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

struct ShipmentColumns<'a> {
    picked_at: Option<DateTime<Utc>>,
    carrier_id: Option<&'a str>,
    tracking_number: Option<&'a str>,
    handed_over_at: Option<DateTime<Utc>>,
    dispatch_recorded_at: Option<DateTime<Utc>>,
    delivered_at: Option<DateTime<Utc>>,
    failure_reason: Option<&'a str>,
    cancelled_at: Option<DateTime<Utc>>,
}

fn extract_shipment_columns(ship: &Shipment) -> ShipmentColumns<'_> {
    let mut cols = ShipmentColumns {
        picked_at: None,
        carrier_id: None,
        tracking_number: None,
        handed_over_at: None,
        dispatch_recorded_at: None,
        delivered_at: None,
        failure_reason: None,
        cancelled_at: None,
    };
    match &ship.stage {
        ShipmentStage::AwaitingPicking => {}
        ShipmentStage::Picked { picked_at } | ShipmentStage::Unfulfillable { picked_at } => {
            cols.picked_at = Some(*picked_at);
        }
        ShipmentStage::Dispatched {
            picked_at,
            carrier_id,
            tracking_number,
            handed_over_at,
            dispatch_recorded_at,
        } => {
            cols.picked_at = Some(*picked_at);
            cols.carrier_id = Some(carrier_id.as_str());
            cols.tracking_number = Some(tracking_number.as_str());
            cols.handed_over_at = Some(*handed_over_at);
            cols.dispatch_recorded_at = Some(*dispatch_recorded_at);
        }
        ShipmentStage::Delivered {
            picked_at,
            carrier_id,
            tracking_number,
            handed_over_at,
            dispatch_recorded_at,
            delivered_at,
        } => {
            cols.picked_at = Some(*picked_at);
            cols.carrier_id = Some(carrier_id.as_str());
            cols.tracking_number = Some(tracking_number.as_str());
            cols.handed_over_at = Some(*handed_over_at);
            cols.dispatch_recorded_at = Some(*dispatch_recorded_at);
            cols.delivered_at = Some(*delivered_at);
        }
        ShipmentStage::DeliveryFailed {
            picked_at,
            carrier_id,
            tracking_number,
            handed_over_at,
            dispatch_recorded_at,
            failure_reason,
        } => {
            cols.picked_at = Some(*picked_at);
            cols.carrier_id = Some(carrier_id.as_str());
            cols.tracking_number = Some(tracking_number.as_str());
            cols.handed_over_at = Some(*handed_over_at);
            cols.dispatch_recorded_at = Some(*dispatch_recorded_at);
            cols.failure_reason = Some(failure_reason.as_str());
        }
        ShipmentStage::Cancelled {
            prior_picked_at,
            cancelled_at,
        } => {
            cols.picked_at = *prior_picked_at;
            cols.cancelled_at = Some(*cancelled_at);
        }
    }
    cols
}

fn hydrate_shipment(
    r: ShipmentRow,
    line_rows: Vec<ShipmentLineRow>,
) -> Result<Shipment, StoreError> {
    let stage = match r.stage.as_str() {
        "awaiting-picking" => ShipmentStage::AwaitingPicking,
        "picked" => ShipmentStage::Picked {
            picked_at: req_field(r.picked_at, "shipments.picked_at")?,
        },
        "unfulfillable" => ShipmentStage::Unfulfillable {
            picked_at: req_field(r.picked_at, "shipments.picked_at")?,
        },
        "dispatched" => ShipmentStage::Dispatched {
            picked_at: req_field(r.picked_at, "shipments.picked_at")?,
            carrier_id: req_field(r.carrier_id, "shipments.carrier_id")?,
            tracking_number: req_field(r.tracking_number, "shipments.tracking_number")?,
            handed_over_at: req_field(r.handed_over_at, "shipments.handed_over_at")?,
            dispatch_recorded_at: req_field(
                r.dispatch_recorded_at,
                "shipments.dispatch_recorded_at",
            )?,
        },
        "delivered" => ShipmentStage::Delivered {
            picked_at: req_field(r.picked_at, "shipments.picked_at")?,
            carrier_id: req_field(r.carrier_id, "shipments.carrier_id")?,
            tracking_number: req_field(r.tracking_number, "shipments.tracking_number")?,
            handed_over_at: req_field(r.handed_over_at, "shipments.handed_over_at")?,
            dispatch_recorded_at: req_field(
                r.dispatch_recorded_at,
                "shipments.dispatch_recorded_at",
            )?,
            delivered_at: req_field(r.delivered_at, "shipments.delivered_at")?,
        },
        "delivery-failed" => {
            let reason_str = req_field(r.failure_reason, "shipments.failure_reason")?;
            let failure_reason = match reason_str.as_str() {
                "recipient-absent" => FailureReason::RecipientAbsent,
                "parcel-damaged" => FailureReason::ParcelDamaged,
                "parcel-lost" => FailureReason::ParcelLost,
                other => {
                    return Err(StoreError::CorruptRow {
                        field: "shipments.failure_reason",
                        detail: other.to_owned(),
                    });
                }
            };
            ShipmentStage::DeliveryFailed {
                picked_at: req_field(r.picked_at, "shipments.picked_at")?,
                carrier_id: req_field(r.carrier_id, "shipments.carrier_id")?,
                tracking_number: req_field(r.tracking_number, "shipments.tracking_number")?,
                handed_over_at: req_field(r.handed_over_at, "shipments.handed_over_at")?,
                dispatch_recorded_at: req_field(
                    r.dispatch_recorded_at,
                    "shipments.dispatch_recorded_at",
                )?,
                failure_reason,
            }
        }
        "cancelled" => ShipmentStage::Cancelled {
            prior_picked_at: r.picked_at,
            cancelled_at: req_field(r.cancelled_at, "shipments.cancelled_at")?,
        },
        other => {
            return Err(StoreError::CorruptRow {
                field: "shipments.stage",
                detail: other.to_owned(),
            });
        }
    };

    let mut lines = Vec::with_capacity(line_rows.len());
    for lr in line_rows {
        let (selling_method, requested_quantity) = match (lr.requested_grams, lr.requested_pieces) {
            (Some(g), None) => (SellingMethod::Weighed, Quantity::Grams(g)),
            (None, Some(p)) => (SellingMethod::Unit, Quantity::Pieces(p)),
            _ => {
                return Err(StoreError::CorruptRow {
                    field: "shipment_lines.requested_quantity",
                    detail: format!("invalid sum columns on {}", lr.product_code),
                });
            }
        };
        let picked_quantity = match (lr.picked_grams, lr.picked_pieces) {
            (Some(g), None) => Some(Quantity::Grams(g)),
            (None, Some(p)) => Some(Quantity::Pieces(p)),
            (None, None) => None,
            _ => {
                return Err(StoreError::CorruptRow {
                    field: "shipment_lines.picked_quantity",
                    detail: format!("both picked columns set on {}", lr.product_code),
                });
            }
        };
        lines.push(ShipmentLine {
            product_code: lr.product_code,
            product_name: lr.product_name,
            selling_method,
            requested_quantity,
            picked_quantity,
        });
    }

    Ok(Shipment {
        order_number: r.order_number,
        version: r.version,
        stage,
        delivery_date: r.delivery_date,
        order_cut_off: r.order_cut_off,
        delivery_address: DeliveryAddress {
            recipient_name: r.recipient_name,
            street_and_number: r.street_and_number,
            city: r.city,
            postcode: r.postcode,
        },
        delivery_note: r.delivery_note,
        lines,
    })
}

fn req_field<T>(val: Option<T>, field: &'static str) -> Result<T, StoreError> {
    val.ok_or_else(|| StoreError::CorruptRow {
        field,
        detail: "unexpected NULL".to_owned(),
    })
}

#[cfg(test)]
mod tests {
    use super::escape_like_substring;

    #[test]
    fn escape_like_substring_escapes_percent_underscore_and_backslash_literals() {
        assert_eq!(escape_like_substring("sw1a"), "%sw1a%");
        assert_eq!(escape_like_substring("100%"), "%100\\%%");
        assert_eq!(escape_like_substring("trk_1"), "%trk\\_1%");
        assert_eq!(escape_like_substring("a\\b"), "%a\\\\b%");
        assert_eq!(escape_like_substring("x%_\\y"), "%x\\%\\_\\\\y%");
    }
}
