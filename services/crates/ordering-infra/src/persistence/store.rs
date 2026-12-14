//! Normalized PostgreSQL store implementing `OrderingStore` and `OrderingTx` over `ordering.*`.
//! @implements UC-001, UC-003, UC-009, UC-010, UC-011, UC-012, UC-013, UC-014, UC-015, UC-016, ORD-R001, ORD-R002, ORD-R003, ORD-R004, ORD-R005, ORD-R006, ORD-R007, ORD-R008, ORD-R009, BR-GEN-002, BR-GEN-003, BR-GEN-004, BR-ORD-028, BR-ORD-029, BR-ORD-030, ADR-0005

use std::collections::HashMap;

use async_trait::async_trait;
use chrono::{DateTime, NaiveDate, Utc};
use ordering_application::ports::{OrderingStore, OrderingTx, RequestRecord};
use ordering_domain::order::{Order, OrderLine, OrderStage, OrderingEvent};
use ordering_domain::queries::{
    CatalogueCursorBoundary, CatalogueProductView, CatalogueProductsQuery, CatalogueSort,
    CustomerOrderCursorBoundary, CustomerOrderSort, CustomerOrdersQuery, OfferedCatalogueQuery,
    OfferedProductView, OrderStageFilter, OrderSummary, PageResult,
};
use ordering_domain::types::{
    CancellationReason, DeliveryAddress, FailureReason, HistoryEntry, OfferStatus,
    PaymentDisplayStatus, PaymentFacts, PickedQuantity, Product, RefundCause, RefundReason,
    RefundRecord, RefundStage, RequestedQuantity, SellingMethod,
};
use pgkit::{StoreError, classify_sqlx_error};
use sqlx::postgres::Postgres;
use sqlx::{FromRow, PgPool, QueryBuilder, Transaction};
use uuid::Uuid;
use workflow::CommitError;

use crate::messaging::events_dto::encode_outgoing;

const SCHEMA: &str = "ordering";

#[derive(Clone)]
pub struct PgOrderingStore {
    pool: PgPool,
}

impl PgOrderingStore {
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    pub fn pool(&self) -> &PgPool {
        &self.pool
    }
}

pub struct PgOrderingTx<'a> {
    tx: Transaction<'a, Postgres>,
}

#[async_trait]
impl OrderingStore for PgOrderingStore {
    type Tx = PgOrderingTx<'static>;

    async fn begin(&self) -> Result<Self::Tx, CommitError> {
        let tx = self
            .pool
            .begin()
            .await
            .map_err(|e| classify_sqlx_error(&e))?;
        Ok(PgOrderingTx { tx })
    }

    async fn read_order(&self, order_number: &str) -> Result<Option<Order>, CommitError> {
        let mut tx = self.begin().await?;
        let order = tx.load_order(order_number).await?;
        tx.commit().await?;
        Ok(order)
    }

    async fn query_offered_catalogue(
        &self,
        query: &OfferedCatalogueQuery,
    ) -> Result<PageResult<OfferedProductView>, CommitError> {
        let products = fetch_catalogue_page(
            &self.pool,
            Some(OfferStatus::OnOffer),
            query.selling_method,
            query.search.as_deref(),
            query.sort,
            query.after.as_ref(),
            query.limit.get(),
        )
        .await?;

        let page_len = query.limit.get();
        let has_more = products.len() > page_len;
        let slice = &products[..products.len().min(page_len)];
        let next_cursor = if has_more {
            slice
                .last()
                .map(|last| query.encode_cursor(&last.code, &last.name, last.price_cents))
        } else {
            None
        };
        Ok(PageResult {
            items: slice.iter().map(OfferedProductView::from_product).collect(),
            next_cursor,
        })
    }

    async fn query_catalogue_products(
        &self,
        query: &CatalogueProductsQuery,
    ) -> Result<PageResult<CatalogueProductView>, CommitError> {
        let products = fetch_catalogue_page(
            &self.pool,
            query.offer_status,
            query.selling_method,
            query.search.as_deref(),
            query.sort,
            query.after.as_ref(),
            query.limit.get(),
        )
        .await?;

        let page_len = query.limit.get();
        let has_more = products.len() > page_len;
        let slice = &products[..products.len().min(page_len)];
        let next_cursor = if has_more {
            slice
                .last()
                .map(|last| query.encode_cursor(&last.code, &last.name, last.price_cents))
        } else {
            None
        };
        Ok(PageResult {
            items: slice
                .iter()
                .map(CatalogueProductView::from_product)
                .collect(),
            next_cursor,
        })
    }

    async fn query_customer_orders(
        &self,
        query: &CustomerOrdersQuery,
        now: DateTime<Utc>,
    ) -> Result<PageResult<OrderSummary>, CommitError> {
        if query.customer_id.contains('\0')
            || query.search.as_deref().is_some_and(|s| s.contains('\0'))
        {
            return Ok(PageResult {
                items: Vec::new(),
                next_cursor: None,
            });
        }
        let mut qb = QueryBuilder::<Postgres>::new(
            "SELECT o.order_number, o.stage, o.placed_at, o.delivery_date, o.order_cut_off, \
                    (SELECT COUNT(*) FROM ordering.order_lines l WHERE l.order_number = o.order_number) AS line_count, \
                    o.delivery_fee_cents, o.estimated_total_cents, o.maximum_total_cents, \
                    o.final_total_cents, o.authorized_cents, o.settlement \
             FROM ordering.orders o \
             WHERE o.customer_id = ",
        );
        qb.push_bind(&query.customer_id);

        if let Some(st) = query.stage {
            qb.push(" AND o.stage = ").push_bind(st.as_str());
        }
        if let Some(needle) = query.search.as_deref() {
            let pat = escape_like_substring(needle);
            qb.push(" AND LOWER(o.order_number) LIKE ")
                .push_bind(pat)
                .push(" ESCAPE '\\'");
        }
        if let Some(boundary) = &query.after {
            match boundary {
                CustomerOrderCursorBoundary::PlacedAtDesc {
                    placed_at,
                    order_number,
                } => {
                    qb.push(" AND (o.placed_at < ")
                        .push_bind(*placed_at)
                        .push(" OR (o.placed_at = ")
                        .push_bind(*placed_at)
                        .push(" AND o.order_number COLLATE \"C\" < ")
                        .push_bind(order_number)
                        .push("))");
                }
                CustomerOrderCursorBoundary::DeliveryDateAsc {
                    delivery_date,
                    order_number,
                } => {
                    qb.push(" AND (o.delivery_date > ")
                        .push_bind(*delivery_date)
                        .push(" OR (o.delivery_date = ")
                        .push_bind(*delivery_date)
                        .push(" AND o.order_number COLLATE \"C\" < ")
                        .push_bind(order_number)
                        .push("))");
                }
            }
        }

        match query.sort {
            CustomerOrderSort::PlacedAtDesc => {
                qb.push(" ORDER BY o.placed_at DESC, o.order_number COLLATE \"C\" DESC");
            }
            CustomerOrderSort::DeliveryDateAsc => {
                qb.push(" ORDER BY o.delivery_date ASC, o.order_number COLLATE \"C\" DESC");
            }
        }

        let page_len = query.limit.get();
        qb.push(" LIMIT ").push_bind((page_len as i64) + 1);

        let rows = qb
            .build_query_as::<OrderSummaryRow>()
            .fetch_all(&self.pool)
            .await
            .map_err(|e| classify_sqlx_error(&e))?;

        let mut summaries = Vec::with_capacity(rows.len());
        for row in rows {
            summaries.push(hydrate_order_summary(row, now).map_err(map_store_err)?);
        }

        let has_more = summaries.len() > page_len;
        if has_more {
            summaries.truncate(page_len);
        }
        let next_cursor = if has_more {
            summaries.last().map(|last| {
                query.encode_cursor(&last.order_number, last.placed_at, last.delivery_date)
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
struct OrderSummaryRow {
    order_number: String,
    stage: String,
    placed_at: DateTime<Utc>,
    delivery_date: NaiveDate,
    order_cut_off: DateTime<Utc>,
    line_count: i64,
    delivery_fee_cents: i64,
    estimated_total_cents: i64,
    maximum_total_cents: i64,
    final_total_cents: Option<i64>,
    authorized_cents: Option<i64>,
    settlement: Option<String>,
}

fn hydrate_order_summary(
    r: OrderSummaryRow,
    now: DateTime<Utc>,
) -> Result<OrderSummary, StoreError> {
    let Some(stage) = OrderStageFilter::parse(&r.stage) else {
        return Err(StoreError::CorruptRow {
            field: "orders.stage",
            detail: r.stage,
        });
    };
    let payment_status = match r.settlement.as_deref() {
        Some("captured") => PaymentDisplayStatus::Captured,
        Some("voided") => PaymentDisplayStatus::Voided,
        Some(other) => {
            return Err(StoreError::CorruptRow {
                field: "orders.settlement",
                detail: other.to_owned(),
            });
        }
        None => {
            if r.authorized_cents.is_some() {
                PaymentDisplayStatus::Authorized
            } else if stage == OrderStageFilter::Cancelled {
                PaymentDisplayStatus::ClosedAtZero
            } else {
                PaymentDisplayStatus::Open
            }
        }
    };
    let final_total_cents = match stage {
        OrderStageFilter::Finalized
        | OrderStageFilter::Dispatched
        | OrderStageFilter::Delivered
        | OrderStageFilter::Undelivered => {
            Some(req_field(r.final_total_cents, "orders.final_total_cents")?)
        }
        OrderStageFilter::AwaitingPayment
        | OrderStageFilter::Confirmed
        | OrderStageFilter::Cancelled => None,
    };
    let cancellable = now < r.order_cut_off
        && matches!(
            stage,
            OrderStageFilter::AwaitingPayment | OrderStageFilter::Confirmed
        );
    let line_count = usize::try_from(r.line_count.max(0)).unwrap_or(0);

    Ok(OrderSummary {
        order_number: r.order_number,
        stage,
        placed_at: r.placed_at,
        delivery_date: r.delivery_date,
        order_cut_off: r.order_cut_off,
        line_count,
        delivery_fee_cents: r.delivery_fee_cents,
        estimated_total_cents: r.estimated_total_cents,
        maximum_total_cents: r.maximum_total_cents,
        final_total_cents,
        payment_status,
        cancellable,
    })
}

async fn fetch_catalogue_page(
    pool: &PgPool,
    offer_status: Option<OfferStatus>,
    selling_method: Option<SellingMethod>,
    search: Option<&str>,
    sort: CatalogueSort,
    after: Option<&CatalogueCursorBoundary>,
    page_len: usize,
) -> Result<Vec<Product>, CommitError> {
    if search.is_some_and(|s| s.contains('\0')) {
        return Ok(Vec::new());
    }
    let mut qb = QueryBuilder::<Postgres>::new(
        "SELECT code, version, name, selling_method, price_cents, offer_status \
         FROM ordering.products WHERE 1 = 1",
    );
    if let Some(os) = offer_status {
        qb.push(" AND offer_status = ").push_bind(os.as_str());
    }
    if let Some(sm) = selling_method {
        qb.push(" AND selling_method = ").push_bind(sm.as_str());
    }
    if let Some(needle) = search {
        let pat = escape_like_substring(needle);
        qb.push(" AND (LOWER(code) LIKE ")
            .push_bind(pat.clone())
            .push(" ESCAPE '\\' OR LOWER(name) LIKE ")
            .push_bind(pat)
            .push(" ESCAPE '\\')");
    }
    if let Some(boundary) = after {
        match boundary {
            CatalogueCursorBoundary::NameAsc { name, code } => {
                qb.push(" AND (name COLLATE \"C\" > ")
                    .push_bind(name)
                    .push(" OR (name COLLATE \"C\" = ")
                    .push_bind(name)
                    .push(" AND code COLLATE \"C\" > ")
                    .push_bind(code)
                    .push("))");
            }
            CatalogueCursorBoundary::CodeAsc { code } => {
                qb.push(" AND code COLLATE \"C\" > ").push_bind(code);
            }
            CatalogueCursorBoundary::PriceAsc { price_cents, code } => {
                qb.push(" AND (price_cents > ")
                    .push_bind(*price_cents)
                    .push(" OR (price_cents = ")
                    .push_bind(*price_cents)
                    .push(" AND code COLLATE \"C\" > ")
                    .push_bind(code)
                    .push("))");
            }
            CatalogueCursorBoundary::PriceDesc { price_cents, code } => {
                qb.push(" AND (price_cents < ")
                    .push_bind(*price_cents)
                    .push(" OR (price_cents = ")
                    .push_bind(*price_cents)
                    .push(" AND code COLLATE \"C\" > ")
                    .push_bind(code)
                    .push("))");
            }
        }
    }

    match sort {
        CatalogueSort::NameAsc => {
            qb.push(" ORDER BY name COLLATE \"C\" ASC, code COLLATE \"C\" ASC");
        }
        CatalogueSort::CodeAsc => {
            qb.push(" ORDER BY code COLLATE \"C\" ASC");
        }
        CatalogueSort::PriceAsc => {
            qb.push(" ORDER BY price_cents ASC, code COLLATE \"C\" ASC");
        }
        CatalogueSort::PriceDesc => {
            qb.push(" ORDER BY price_cents DESC, code COLLATE \"C\" ASC");
        }
    }

    qb.push(" LIMIT ").push_bind((page_len as i64) + 1);

    let rows = qb
        .build_query_as::<ProductRow>()
        .fetch_all(pool)
        .await
        .map_err(|e| classify_sqlx_error(&e))?;

    let mut products = Vec::with_capacity(rows.len());
    for row in rows {
        products.push(Product::try_from(row).map_err(map_store_err)?);
    }
    Ok(products)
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

#[derive(FromRow)]
struct ProductRow {
    code: String,
    version: i32,
    name: String,
    selling_method: String,
    price_cents: i64,
    offer_status: String,
}

impl TryFrom<ProductRow> for Product {
    type Error = StoreError;

    fn try_from(r: ProductRow) -> Result<Self, Self::Error> {
        let selling_method = match r.selling_method.as_str() {
            "weighed" => SellingMethod::Weighed,
            "unit" => SellingMethod::Unit,
            other => {
                return Err(StoreError::CorruptRow {
                    field: "products.selling_method",
                    detail: other.to_owned(),
                });
            }
        };
        let offer_status = match r.offer_status.as_str() {
            "on-offer" => OfferStatus::OnOffer,
            "withdrawn" => OfferStatus::Withdrawn,
            other => {
                return Err(StoreError::CorruptRow {
                    field: "products.offer_status",
                    detail: other.to_owned(),
                });
            }
        };
        Ok(Product {
            code: r.code,
            version: r.version,
            name: r.name,
            selling_method,
            price_cents: r.price_cents,
            offer_status,
        })
    }
}

#[derive(FromRow)]
struct OrderRow {
    order_number: String,
    version: i32,
    stage: String,
    customer_id: String,
    placed_at: DateTime<Utc>,
    delivery_date: NaiveDate,
    recipient_name: String,
    street_and_number: String,
    city: String,
    postcode: String,
    delivery_note: Option<String>,
    order_cut_off: DateTime<Utc>,
    delivery_fee_cents: i64,
    estimated_merchandise_total_cents: i64,
    estimated_total_cents: i64,
    maximum_merchandise_total_cents: i64,
    maximum_total_cents: i64,
    confirmed_at: Option<DateTime<Utc>>,
    final_merchandise_total_cents: Option<i64>,
    final_total_cents: Option<i64>,
    carrier_id: Option<String>,
    tracking_number: Option<String>,
    handed_over_at: Option<DateTime<Utc>>,
    delivered_at: Option<DateTime<Utc>>,
    failure_reason: Option<String>,
    cancellation_reason: Option<String>,
    cancelled_at: Option<DateTime<Utc>>,
    latest_decline_reason: Option<String>,
    authorized_cents: Option<i64>,
    settlement: Option<String>,
    captured_cents: Option<i64>,
    released_cents: Option<i64>,
}

#[derive(FromRow)]
struct OrderLineRow {
    product_code: String,
    product_name: String,
    requested_grams: Option<i32>,
    requested_pieces: Option<i32>,
    agreed_price_cents: i64,
    estimated_amount_cents: i64,
    picked_grams: Option<i64>,
    picked_pieces: Option<i64>,
    final_amount_cents: Option<i64>,
}

#[derive(FromRow)]
struct RefundRow {
    reference: String,
    amount_cents: i64,
    cause: String,
    product_code: Option<String>,
    reason: Option<String>,
    granted_at: DateTime<Utc>,
    paid_at: Option<DateTime<Utc>>,
}

#[derive(FromRow)]
struct HistoryRow {
    event: String,
    occurred_at: DateTime<Utc>,
}

fn map_store_err(err: StoreError) -> CommitError {
    match err {
        StoreError::Sql(sql_err) => classify_sqlx_error(&sql_err),
        other => CommitError::Unavailable(other.to_string()),
    }
}

#[async_trait]
impl OrderingTx for PgOrderingTx<'static> {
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

    async fn next_order_number(&mut self) -> Result<String, CommitError> {
        let n = sqlx::query_scalar::<_, i64>("SELECT nextval('ordering.order_number_seq')")
            .fetch_one(&mut *self.tx)
            .await
            .map_err(|e| classify_sqlx_error(&e))?;
        Ok(format!("O-{n}"))
    }

    async fn next_refund_reference(&mut self) -> Result<String, CommitError> {
        let n = sqlx::query_scalar::<_, i64>("SELECT nextval('ordering.refund_reference_seq')")
            .fetch_one(&mut *self.tx)
            .await
            .map_err(|e| classify_sqlx_error(&e))?;
        Ok(format!("REF-{n}"))
    }

    async fn load_products(
        &mut self,
        codes: &[String],
    ) -> Result<HashMap<String, Product>, CommitError> {
        let rows = sqlx::query_as::<_, ProductRow>(
            "SELECT code, version, name, selling_method, price_cents, offer_status \
             FROM ordering.products WHERE code = ANY($1)",
        )
        .bind(codes)
        .fetch_all(&mut *self.tx)
        .await
        .map_err(|e| classify_sqlx_error(&e))?;

        let mut map = HashMap::with_capacity(rows.len());
        for row in rows {
            let p = Product::try_from(row).map_err(map_store_err)?;
            map.insert(p.code.clone(), p);
        }
        Ok(map)
    }

    async fn load_product(&mut self, code: &str) -> Result<Option<Product>, CommitError> {
        let row = sqlx::query_as::<_, ProductRow>(
            "SELECT code, version, name, selling_method, price_cents, offer_status \
             FROM ordering.products WHERE code = $1",
        )
        .bind(code)
        .fetch_optional(&mut *self.tx)
        .await
        .map_err(|e| classify_sqlx_error(&e))?;

        row.map(|r| Product::try_from(r).map_err(map_store_err))
            .transpose()
    }

    async fn insert_product(&mut self, product: &Product) -> Result<(), CommitError> {
        sqlx::query(
            "INSERT INTO ordering.products (code, version, name, selling_method, price_cents, offer_status) \
             VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(&product.code)
        .bind(product.version)
        .bind(&product.name)
        .bind(product.selling_method.as_str())
        .bind(product.price_cents)
        .bind(product.offer_status.as_str())
        .execute(&mut *self.tx)
        .await
        .map_err(|e| classify_sqlx_error(&e))?;
        Ok(())
    }

    async fn update_product(
        &mut self,
        product: &Product,
        expected_version: i32,
    ) -> Result<(), CommitError> {
        let res = sqlx::query(
            "UPDATE ordering.products \
             SET version = $1, name = $2, price_cents = $3, offer_status = $4 \
             WHERE code = $5 AND version = $6",
        )
        .bind(product.version)
        .bind(&product.name)
        .bind(product.price_cents)
        .bind(product.offer_status.as_str())
        .bind(&product.code)
        .bind(expected_version)
        .execute(&mut *self.tx)
        .await
        .map_err(|e| classify_sqlx_error(&e))?;
        if res.rows_affected() == 0 {
            return Err(CommitError::Conflict);
        }
        Ok(())
    }

    async fn load_order(&mut self, order_number: &str) -> Result<Option<Order>, CommitError> {
        let row = sqlx::query_as::<_, OrderRow>(
            "SELECT order_number, version, stage, customer_id, placed_at, delivery_date, \
                    recipient_name, street_and_number, city, postcode, delivery_note, order_cut_off, \
                    delivery_fee_cents, estimated_merchandise_total_cents, estimated_total_cents, \
                    maximum_merchandise_total_cents, maximum_total_cents, \
                    confirmed_at, final_merchandise_total_cents, final_total_cents, \
                    carrier_id, tracking_number, handed_over_at, delivered_at, failure_reason, \
                    cancellation_reason, cancelled_at, latest_decline_reason, authorized_cents, \
                    settlement, captured_cents, released_cents \
             FROM ordering.orders WHERE order_number = $1",
        )
        .bind(order_number)
        .fetch_optional(&mut *self.tx)
        .await
        .map_err(|e| classify_sqlx_error(&e))?;

        let Some(row) = row else {
            return Ok(None);
        };

        let line_rows = sqlx::query_as::<_, OrderLineRow>(
            "SELECT product_code, product_name, requested_grams, requested_pieces, \
                    agreed_price_cents, estimated_amount_cents, picked_grams, picked_pieces, \
                    final_amount_cents \
             FROM ordering.order_lines WHERE order_number = $1 ORDER BY position ASC",
        )
        .bind(order_number)
        .fetch_all(&mut *self.tx)
        .await
        .map_err(|e| classify_sqlx_error(&e))?;

        let refund_rows = sqlx::query_as::<_, RefundRow>(
            "SELECT reference, amount_cents, cause, product_code, reason, granted_at, paid_at \
             FROM ordering.refunds WHERE order_number = $1 ORDER BY position ASC",
        )
        .bind(order_number)
        .fetch_all(&mut *self.tx)
        .await
        .map_err(|e| classify_sqlx_error(&e))?;

        let history_rows = sqlx::query_as::<_, HistoryRow>(
            "SELECT event, occurred_at FROM ordering.order_history \
             WHERE order_number = $1 ORDER BY position ASC",
        )
        .bind(order_number)
        .fetch_all(&mut *self.tx)
        .await
        .map_err(|e| classify_sqlx_error(&e))?;

        let order =
            hydrate_order(row, line_rows, refund_rows, history_rows).map_err(map_store_err)?;
        Ok(Some(order))
    }

    async fn insert_order(&mut self, order: &Order) -> Result<(), CommitError> {
        let cols = extract_order_columns(order);
        sqlx::query(
            "INSERT INTO ordering.orders ( \
                order_number, version, stage, customer_id, placed_at, delivery_date, \
                recipient_name, street_and_number, city, postcode, delivery_note, order_cut_off, \
                delivery_fee_cents, estimated_merchandise_total_cents, estimated_total_cents, \
                maximum_merchandise_total_cents, maximum_total_cents, \
                confirmed_at, final_merchandise_total_cents, final_total_cents, \
                carrier_id, tracking_number, handed_over_at, delivered_at, failure_reason, \
                cancellation_reason, cancelled_at, latest_decline_reason, authorized_cents, \
                settlement, captured_cents, released_cents \
             ) VALUES ( \
                $1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16,$17,$18,$19,$20,$21,$22,$23,$24,$25,$26,$27,$28,$29,$30,$31,$32 \
             )",
        )
        .bind(&order.order_number)
        .bind(order.version)
        .bind(order.stage.as_str())
        .bind(&order.customer_id)
        .bind(order.placed_at)
        .bind(order.delivery_date)
        .bind(&order.delivery_address.recipient_name)
        .bind(&order.delivery_address.street_and_number)
        .bind(&order.delivery_address.city)
        .bind(&order.delivery_address.postcode)
        .bind(&order.delivery_note)
        .bind(order.order_cut_off)
        .bind(order.delivery_fee_cents)
        .bind(order.estimated_merchandise_total_cents)
        .bind(order.estimated_total_cents)
        .bind(order.maximum_merchandise_total_cents)
        .bind(order.maximum_total_cents)
        .bind(cols.confirmed_at)
        .bind(cols.final_merchandise_total_cents)
        .bind(cols.final_total_cents)
        .bind(cols.carrier_id)
        .bind(cols.tracking_number)
        .bind(cols.handed_over_at)
        .bind(cols.delivered_at)
        .bind(cols.failure_reason)
        .bind(cols.cancellation_reason)
        .bind(cols.cancelled_at)
        .bind(&order.payment.latest_decline_reason)
        .bind(order.payment.authorized_cents)
        .bind(cols.settlement)
        .bind(order.payment.captured_cents)
        .bind(order.payment.released_cents)
        .execute(&mut *self.tx)
        .await
        .map_err(|e| classify_sqlx_error(&e))?;

        for (idx, line) in order.lines.iter().enumerate() {
            let (req_g, req_p) = match line.requested_quantity {
                RequestedQuantity::Grams(g) => (Some(g), None),
                RequestedQuantity::Pieces(p) => (None, Some(p)),
            };
            let (pick_g, pick_p) = match line.picked_quantity {
                Some(PickedQuantity::Grams(g)) => (Some(g), None),
                Some(PickedQuantity::Pieces(p)) => (None, Some(p)),
                None => (None, None),
            };
            sqlx::query(
                "INSERT INTO ordering.order_lines ( \
                    order_number, position, product_code, product_name, \
                    requested_grams, requested_pieces, agreed_price_cents, estimated_amount_cents, \
                    picked_grams, picked_pieces, final_amount_cents \
                 ) VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11)",
            )
            .bind(&order.order_number)
            .bind((idx + 1) as i32)
            .bind(&line.product_code)
            .bind(&line.product_name)
            .bind(req_g)
            .bind(req_p)
            .bind(line.agreed_price_cents)
            .bind(line.estimated_amount_cents)
            .bind(pick_g)
            .bind(pick_p)
            .bind(line.final_amount_cents)
            .execute(&mut *self.tx)
            .await
            .map_err(|e| classify_sqlx_error(&e))?;
        }

        self.sync_refunds_and_history(order).await
    }

    async fn update_order(
        &mut self,
        order: &Order,
        expected_version: i32,
    ) -> Result<(), CommitError> {
        let cols = extract_order_columns(order);
        let res = sqlx::query(
            "UPDATE ordering.orders SET \
                version = $1, stage = $2, confirmed_at = $3, \
                final_merchandise_total_cents = $4, final_total_cents = $5, \
                carrier_id = $6, tracking_number = $7, handed_over_at = $8, \
                delivered_at = $9, failure_reason = $10, cancellation_reason = $11, \
                cancelled_at = $12, latest_decline_reason = $13, authorized_cents = $14, \
                settlement = $15, captured_cents = $16, released_cents = $17 \
             WHERE order_number = $18 AND version = $19",
        )
        .bind(order.version)
        .bind(order.stage.as_str())
        .bind(cols.confirmed_at)
        .bind(cols.final_merchandise_total_cents)
        .bind(cols.final_total_cents)
        .bind(cols.carrier_id)
        .bind(cols.tracking_number)
        .bind(cols.handed_over_at)
        .bind(cols.delivered_at)
        .bind(cols.failure_reason)
        .bind(cols.cancellation_reason)
        .bind(cols.cancelled_at)
        .bind(&order.payment.latest_decline_reason)
        .bind(order.payment.authorized_cents)
        .bind(cols.settlement)
        .bind(order.payment.captured_cents)
        .bind(order.payment.released_cents)
        .bind(&order.order_number)
        .bind(expected_version)
        .execute(&mut *self.tx)
        .await
        .map_err(|e| classify_sqlx_error(&e))?;

        if res.rows_affected() == 0 {
            return Err(CommitError::Conflict);
        }

        for (idx, line) in order.lines.iter().enumerate() {
            let (pick_g, pick_p) = match line.picked_quantity {
                Some(PickedQuantity::Grams(g)) => (Some(g), None),
                Some(PickedQuantity::Pieces(p)) => (None, Some(p)),
                None => (None, None),
            };
            sqlx::query(
                "UPDATE ordering.order_lines \
                 SET picked_grams = $1, picked_pieces = $2, final_amount_cents = $3 \
                 WHERE order_number = $4 AND position = $5",
            )
            .bind(pick_g)
            .bind(pick_p)
            .bind(line.final_amount_cents)
            .bind(&order.order_number)
            .bind((idx + 1) as i32)
            .execute(&mut *self.tx)
            .await
            .map_err(|e| classify_sqlx_error(&e))?;
        }

        self.sync_refunds_and_history(order).await
    }

    async fn append_events(
        &mut self,
        events: &[OrderingEvent],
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

impl PgOrderingTx<'static> {
    async fn sync_refunds_and_history(&mut self, order: &Order) -> Result<(), CommitError> {
        for (idx, refund) in order.refunds.iter().enumerate() {
            let (cause, product_code, reason) = match &refund.cause {
                RefundCause::DeliveryRefund => ("delivery-refund", None, None),
                RefundCause::LineRefund {
                    product_code,
                    reason,
                } => (
                    "line-refund",
                    Some(product_code.as_str()),
                    Some(reason.as_str()),
                ),
            };
            let paid_at = match refund.stage {
                RefundStage::Granted => None,
                RefundStage::Paid(dt) => Some(dt),
            };
            sqlx::query(
                "INSERT INTO ordering.refunds \
                    (reference, order_number, position, amount_cents, cause, product_code, reason, granted_at, paid_at) \
                 VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9) \
                 ON CONFLICT (reference) DO UPDATE SET paid_at = EXCLUDED.paid_at",
            )
            .bind(&refund.reference)
            .bind(&order.order_number)
            .bind((idx + 1) as i32)
            .bind(refund.amount_cents)
            .bind(cause)
            .bind(product_code)
            .bind(reason)
            .bind(refund.granted_at)
            .bind(paid_at)
            .execute(&mut *self.tx)
            .await
            .map_err(|e| classify_sqlx_error(&e))?;
        }

        sqlx::query("DELETE FROM ordering.order_history WHERE order_number = $1")
            .bind(&order.order_number)
            .execute(&mut *self.tx)
            .await
            .map_err(|e| classify_sqlx_error(&e))?;

        for (idx, entry) in order.history.iter().enumerate() {
            sqlx::query(
                "INSERT INTO ordering.order_history (order_number, position, event, occurred_at) \
                 VALUES ($1, $2, $3, $4)",
            )
            .bind(&order.order_number)
            .bind((idx + 1) as i32)
            .bind(&entry.event)
            .bind(entry.occurred_at)
            .execute(&mut *self.tx)
            .await
            .map_err(|e| classify_sqlx_error(&e))?;
        }
        Ok(())
    }
}

struct ExtractedOrderColumns<'a> {
    confirmed_at: Option<DateTime<Utc>>,
    final_merchandise_total_cents: Option<i64>,
    final_total_cents: Option<i64>,
    carrier_id: Option<&'a str>,
    tracking_number: Option<&'a str>,
    handed_over_at: Option<DateTime<Utc>>,
    delivered_at: Option<DateTime<Utc>>,
    failure_reason: Option<&'a str>,
    cancellation_reason: Option<&'a str>,
    cancelled_at: Option<DateTime<Utc>>,
    settlement: Option<&'static str>,
}

fn extract_order_columns(order: &Order) -> ExtractedOrderColumns<'_> {
    let settlement = match order.payment.status {
        PaymentDisplayStatus::Captured => Some("captured"),
        PaymentDisplayStatus::Voided => Some("voided"),
        _ => None,
    };
    let mut cols = ExtractedOrderColumns {
        confirmed_at: None,
        final_merchandise_total_cents: None,
        final_total_cents: None,
        carrier_id: None,
        tracking_number: None,
        handed_over_at: None,
        delivered_at: None,
        failure_reason: None,
        cancellation_reason: None,
        cancelled_at: None,
        settlement,
    };
    match &order.stage {
        OrderStage::AwaitingPayment => {}
        OrderStage::Confirmed { confirmed_at } => {
            cols.confirmed_at = Some(*confirmed_at);
        }
        OrderStage::Finalized {
            confirmed_at,
            final_merchandise_total_cents,
            final_total_cents,
        } => {
            cols.confirmed_at = Some(*confirmed_at);
            cols.final_merchandise_total_cents = Some(*final_merchandise_total_cents);
            cols.final_total_cents = Some(*final_total_cents);
        }
        OrderStage::Dispatched {
            confirmed_at,
            final_merchandise_total_cents,
            final_total_cents,
            carrier_id,
            tracking_number,
            handed_over_at,
        } => {
            cols.confirmed_at = Some(*confirmed_at);
            cols.final_merchandise_total_cents = Some(*final_merchandise_total_cents);
            cols.final_total_cents = Some(*final_total_cents);
            cols.carrier_id = Some(carrier_id.as_str());
            cols.tracking_number = Some(tracking_number.as_str());
            cols.handed_over_at = Some(*handed_over_at);
        }
        OrderStage::Delivered {
            confirmed_at,
            final_merchandise_total_cents,
            final_total_cents,
            carrier_id,
            tracking_number,
            handed_over_at,
            delivered_at,
        } => {
            cols.confirmed_at = Some(*confirmed_at);
            cols.final_merchandise_total_cents = Some(*final_merchandise_total_cents);
            cols.final_total_cents = Some(*final_total_cents);
            cols.carrier_id = Some(carrier_id.as_str());
            cols.tracking_number = Some(tracking_number.as_str());
            cols.handed_over_at = Some(*handed_over_at);
            cols.delivered_at = Some(*delivered_at);
        }
        OrderStage::Undelivered {
            confirmed_at,
            final_merchandise_total_cents,
            final_total_cents,
            carrier_id,
            tracking_number,
            handed_over_at,
            failure_reason,
        } => {
            cols.confirmed_at = Some(*confirmed_at);
            cols.final_merchandise_total_cents = Some(*final_merchandise_total_cents);
            cols.final_total_cents = Some(*final_total_cents);
            cols.carrier_id = Some(carrier_id.as_str());
            cols.tracking_number = Some(tracking_number.as_str());
            cols.handed_over_at = Some(*handed_over_at);
            cols.failure_reason = Some(failure_reason.as_str());
        }
        OrderStage::Cancelled {
            reason,
            cancelled_at,
        } => {
            cols.cancellation_reason = Some(reason.as_str());
            cols.cancelled_at = Some(*cancelled_at);
        }
    }
    cols
}

fn hydrate_order(
    r: OrderRow,
    line_rows: Vec<OrderLineRow>,
    refund_rows: Vec<RefundRow>,
    history_rows: Vec<HistoryRow>,
) -> Result<Order, StoreError> {
    let stage = match r.stage.as_str() {
        "awaiting-payment" => OrderStage::AwaitingPayment,
        "confirmed" => OrderStage::Confirmed {
            confirmed_at: req_field(r.confirmed_at, "orders.confirmed_at")?,
        },
        "finalized" => OrderStage::Finalized {
            confirmed_at: r.confirmed_at.unwrap_or(r.placed_at),
            final_merchandise_total_cents: req_field(
                r.final_merchandise_total_cents,
                "orders.final_merchandise_total_cents",
            )?,
            final_total_cents: req_field(r.final_total_cents, "orders.final_total_cents")?,
        },
        "dispatched" => OrderStage::Dispatched {
            confirmed_at: r.confirmed_at.unwrap_or(r.placed_at),
            final_merchandise_total_cents: req_field(
                r.final_merchandise_total_cents,
                "orders.final_merchandise_total_cents",
            )?,
            final_total_cents: req_field(r.final_total_cents, "orders.final_total_cents")?,
            carrier_id: req_field(r.carrier_id, "orders.carrier_id")?,
            tracking_number: req_field(r.tracking_number, "orders.tracking_number")?,
            handed_over_at: req_field(r.handed_over_at, "orders.handed_over_at")?,
        },
        "delivered" => OrderStage::Delivered {
            confirmed_at: r.confirmed_at.unwrap_or(r.placed_at),
            final_merchandise_total_cents: req_field(
                r.final_merchandise_total_cents,
                "orders.final_merchandise_total_cents",
            )?,
            final_total_cents: req_field(r.final_total_cents, "orders.final_total_cents")?,
            carrier_id: req_field(r.carrier_id, "orders.carrier_id")?,
            tracking_number: req_field(r.tracking_number, "orders.tracking_number")?,
            handed_over_at: req_field(r.handed_over_at, "orders.handed_over_at")?,
            delivered_at: req_field(r.delivered_at, "orders.delivered_at")?,
        },
        "undelivered" => {
            let reason_str = req_field(r.failure_reason, "orders.failure_reason")?;
            let failure_reason = match reason_str.as_str() {
                "recipient-absent" => FailureReason::RecipientAbsent,
                "parcel-damaged" => FailureReason::ParcelDamaged,
                "parcel-lost" => FailureReason::ParcelLost,
                other => {
                    return Err(StoreError::CorruptRow {
                        field: "orders.failure_reason",
                        detail: other.to_owned(),
                    });
                }
            };
            OrderStage::Undelivered {
                confirmed_at: r.confirmed_at.unwrap_or(r.placed_at),
                final_merchandise_total_cents: req_field(
                    r.final_merchandise_total_cents,
                    "orders.final_merchandise_total_cents",
                )?,
                final_total_cents: req_field(r.final_total_cents, "orders.final_total_cents")?,
                carrier_id: req_field(r.carrier_id, "orders.carrier_id")?,
                tracking_number: req_field(r.tracking_number, "orders.tracking_number")?,
                handed_over_at: req_field(r.handed_over_at, "orders.handed_over_at")?,
                failure_reason,
            }
        }
        "cancelled" => {
            let reason_str = req_field(r.cancellation_reason, "orders.cancellation_reason")?;
            let reason = match reason_str.as_str() {
                "customer-request" => CancellationReason::CustomerRequest,
                "payment-lapsed" => CancellationReason::PaymentLapsed,
                "shipment-unfulfillable" => CancellationReason::ShipmentUnfulfillable,
                other => {
                    return Err(StoreError::CorruptRow {
                        field: "orders.cancellation_reason",
                        detail: other.to_owned(),
                    });
                }
            };
            OrderStage::Cancelled {
                reason,
                cancelled_at: req_field(r.cancelled_at, "orders.cancelled_at")?,
            }
        }
        other => {
            return Err(StoreError::CorruptRow {
                field: "orders.stage",
                detail: other.to_owned(),
            });
        }
    };

    let payment_status = match r.settlement.as_deref() {
        Some("captured") => PaymentDisplayStatus::Captured,
        Some("voided") => PaymentDisplayStatus::Voided,
        Some(other) => {
            return Err(StoreError::CorruptRow {
                field: "orders.settlement",
                detail: other.to_owned(),
            });
        }
        None => {
            if r.authorized_cents.is_some() {
                PaymentDisplayStatus::Authorized
            } else if matches!(stage, OrderStage::Cancelled { .. }) {
                PaymentDisplayStatus::ClosedAtZero
            } else {
                PaymentDisplayStatus::Open
            }
        }
    };

    let mut lines = Vec::with_capacity(line_rows.len());
    for lr in line_rows {
        let (selling_method, requested_quantity) = match (lr.requested_grams, lr.requested_pieces) {
            (Some(g), None) => (SellingMethod::Weighed, RequestedQuantity::Grams(g)),
            (None, Some(p)) => (SellingMethod::Unit, RequestedQuantity::Pieces(p)),
            _ => {
                return Err(StoreError::CorruptRow {
                    field: "order_lines.requested_quantity",
                    detail: format!("invalid sum columns on {}", lr.product_code),
                });
            }
        };
        let picked_quantity = match (lr.picked_grams, lr.picked_pieces) {
            (Some(g), None) => Some(PickedQuantity::Grams(g)),
            (None, Some(p)) => Some(PickedQuantity::Pieces(p)),
            (None, None) => None,
            _ => {
                return Err(StoreError::CorruptRow {
                    field: "order_lines.picked_quantity",
                    detail: format!("both picked columns set on {}", lr.product_code),
                });
            }
        };
        lines.push(OrderLine {
            product_code: lr.product_code,
            product_name: lr.product_name,
            selling_method,
            requested_quantity,
            agreed_price_cents: lr.agreed_price_cents,
            estimated_amount_cents: lr.estimated_amount_cents,
            picked_quantity,
            final_amount_cents: lr.final_amount_cents,
        });
    }

    let mut refunds = Vec::with_capacity(refund_rows.len());
    for rr in refund_rows {
        let cause = match rr.cause.as_str() {
            "delivery-refund" => RefundCause::DeliveryRefund,
            "line-refund" => {
                let product_code = req_field(rr.product_code, "refunds.product_code")?;
                let reason_str = req_field(rr.reason, "refunds.reason")?;
                let reason = match reason_str.as_str() {
                    "damaged" => RefundReason::Damaged,
                    "poor-quality" => RefundReason::PoorQuality,
                    "wrong-product" => RefundReason::WrongProduct,
                    other => {
                        return Err(StoreError::CorruptRow {
                            field: "refunds.reason",
                            detail: other.to_owned(),
                        });
                    }
                };
                RefundCause::LineRefund {
                    product_code,
                    reason,
                }
            }
            other => {
                return Err(StoreError::CorruptRow {
                    field: "refunds.cause",
                    detail: other.to_owned(),
                });
            }
        };
        let stage = match rr.paid_at {
            Some(dt) => RefundStage::Paid(dt),
            None => RefundStage::Granted,
        };
        refunds.push(RefundRecord {
            reference: rr.reference,
            amount_cents: rr.amount_cents,
            cause,
            granted_at: rr.granted_at,
            stage,
        });
    }

    let history = history_rows
        .into_iter()
        .map(|h| HistoryEntry {
            event: h.event,
            occurred_at: h.occurred_at,
        })
        .collect();

    Ok(Order {
        order_number: r.order_number,
        version: r.version,
        stage,
        customer_id: r.customer_id,
        placed_at: r.placed_at,
        delivery_date: r.delivery_date,
        delivery_address: DeliveryAddress {
            recipient_name: r.recipient_name,
            street_and_number: r.street_and_number,
            city: r.city,
            postcode: r.postcode,
        },
        delivery_note: r.delivery_note,
        order_cut_off: r.order_cut_off,
        lines,
        delivery_fee_cents: r.delivery_fee_cents,
        estimated_merchandise_total_cents: r.estimated_merchandise_total_cents,
        estimated_total_cents: r.estimated_total_cents,
        maximum_merchandise_total_cents: r.maximum_merchandise_total_cents,
        maximum_total_cents: r.maximum_total_cents,
        payment: PaymentFacts {
            status: payment_status,
            latest_decline_reason: r.latest_decline_reason,
            authorized_cents: r.authorized_cents,
            captured_cents: r.captured_cents,
            released_cents: r.released_cents,
        },
        refunds,
        history,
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
        assert_eq!(escape_like_substring("pear"), "%pear%");
        assert_eq!(escape_like_substring("100%"), "%100\\%%");
        assert_eq!(escape_like_substring("o_1001"), "%o\\_1001%");
        assert_eq!(escape_like_substring("a\\b"), "%a\\\\b%");
        assert_eq!(
            escape_like_substring("50%_off\\deal"),
            "%50\\%\\_off\\\\deal%"
        );
    }
}
