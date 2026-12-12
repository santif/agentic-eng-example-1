//! Pure paginated read-query specifications, cursor codecs, and slice evaluation for Ordering
//! (`UC-014`, `UC-015`, `UC-016`).
//! @implements UC-014, UC-015, UC-016, BR-GEN-002, BR-GEN-003, BR-GEN-004, BR-ORD-028, BR-ORD-029, BR-ORD-030

use std::cmp::Ordering as CmpOrdering;

use chrono::{DateTime, Datelike, NaiveDate, Utc};

use crate::order::{Order, OrderStage};
use crate::types::{OfferStatus, PaymentDisplayStatus, Product, SellingMethod};

pub const DEFAULT_PAGE_SIZE: usize = 20;
pub const MIN_PAGE_SIZE: usize = 1;
pub const MAX_PAGE_SIZE: usize = 100;

/// Validated page size within `1..=100`, defaulting to `20` when omitted (`BR-GEN-003`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PageSize(usize);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PageLimitOutOfBounds;

impl PageSize {
    pub fn parse_optional(raw: Option<&str>) -> Result<Self, PageLimitOutOfBounds> {
        match raw {
            None => Ok(Self(DEFAULT_PAGE_SIZE)),
            Some(s) => {
                let parsed = s.parse::<i64>().map_err(|_| PageLimitOutOfBounds)?;
                Self::from_i64(parsed)
            }
        }
    }

    pub fn from_i64(value: i64) -> Result<Self, PageLimitOutOfBounds> {
        if !(MIN_PAGE_SIZE as i64..=MAX_PAGE_SIZE as i64).contains(&value) {
            return Err(PageLimitOutOfBounds);
        }
        Ok(Self(value as usize))
    }

    pub fn get(self) -> usize {
        self.0
    }
}

/// Generic cursor-paginated slice result.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PageResult<T> {
    pub items: Vec<T>,
    pub next_cursor: Option<String>,
}

/// Closed catalogue sort orders (`BR-ORD-029`), always tie-broken by lexicographical `code ASC`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CatalogueSort {
    NameAsc,
    CodeAsc,
    PriceAsc,
    PriceDesc,
}

impl CatalogueSort {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "name_asc" => Some(Self::NameAsc),
            "code_asc" => Some(Self::CodeAsc),
            "price_asc" => Some(Self::PriceAsc),
            "price_desc" => Some(Self::PriceDesc),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::NameAsc => "name_asc",
            Self::CodeAsc => "code_asc",
            Self::PriceAsc => "price_asc",
            Self::PriceDesc => "price_desc",
        }
    }

    pub fn compare_products(self, a: &Product, b: &Product) -> CmpOrdering {
        match self {
            Self::NameAsc => a.name.cmp(&b.name).then_with(|| a.code.cmp(&b.code)),
            Self::CodeAsc => a.code.cmp(&b.code),
            Self::PriceAsc => a
                .price_cents
                .cmp(&b.price_cents)
                .then_with(|| a.code.cmp(&b.code)),
            Self::PriceDesc => b
                .price_cents
                .cmp(&a.price_cents)
                .then_with(|| a.code.cmp(&b.code)),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CatalogueCursorBoundary {
    NameAsc { name: String, code: String },
    CodeAsc { code: String },
    PriceAsc { price_cents: i64, code: String },
    PriceDesc { price_cents: i64, code: String },
}

impl CatalogueCursorBoundary {
    pub fn is_strictly_before(&self, product: &Product) -> bool {
        match self {
            Self::NameAsc { name, code } => {
                product.name.as_str() > name.as_str()
                    || (product.name == *name && product.code.as_str() > code.as_str())
            }
            Self::CodeAsc { code } => product.code.as_str() > code.as_str(),
            Self::PriceAsc { price_cents, code } => {
                product.price_cents > *price_cents
                    || (product.price_cents == *price_cents
                        && product.code.as_str() > code.as_str())
            }
            Self::PriceDesc { price_cents, code } => {
                product.price_cents < *price_cents
                    || (product.price_cents == *price_cents
                        && product.code.as_str() > code.as_str())
            }
        }
    }

    fn from_raw_parts(sort: CatalogueSort, sort_val: &str, code: &str) -> Option<Self> {
        if code.is_empty() {
            return None;
        }
        match sort {
            CatalogueSort::NameAsc => Some(Self::NameAsc {
                name: sort_val.to_owned(),
                code: code.to_owned(),
            }),
            CatalogueSort::CodeAsc => {
                if sort_val != code {
                    return None;
                }
                Some(Self::CodeAsc {
                    code: code.to_owned(),
                })
            }
            CatalogueSort::PriceAsc => {
                let price_cents = sort_val.parse::<i64>().ok().filter(|p| *p >= 1)?;
                Some(Self::PriceAsc {
                    price_cents,
                    code: code.to_owned(),
                })
            }
            CatalogueSort::PriceDesc => {
                let price_cents = sort_val.parse::<i64>().ok().filter(|p| *p >= 1)?;
                Some(Self::PriceDesc {
                    price_cents,
                    code: code.to_owned(),
                })
            }
        }
    }
}

fn catalogue_sort_boundary_value(
    sort: CatalogueSort,
    code: &str,
    name: &str,
    price: i64,
) -> String {
    match sort {
        CatalogueSort::NameAsc => name.to_owned(),
        CatalogueSort::CodeAsc => code.to_owned(),
        CatalogueSort::PriceAsc | CatalogueSort::PriceDesc => price.to_string(),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OfferedCatalogueRefusal {
    PageLimitOutOfBounds,
    SellingMethodUnknown,
    SortOrderUnknown,
    CursorInvalid,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OfferedCatalogueQuery {
    pub search: Option<String>,
    pub selling_method: Option<SellingMethod>,
    pub sort: CatalogueSort,
    pub limit: PageSize,
    pub after: Option<CatalogueCursorBoundary>,
}

impl OfferedCatalogueQuery {
    pub fn validate(
        q: Option<&str>,
        selling_method_raw: Option<&str>,
        sort_raw: Option<&str>,
        limit_raw: Option<&str>,
        cursor_raw: Option<&str>,
    ) -> Result<Self, OfferedCatalogueRefusal> {
        let limit = PageSize::parse_optional(limit_raw)
            .map_err(|_| OfferedCatalogueRefusal::PageLimitOutOfBounds)?;
        let selling_method = match selling_method_raw {
            None => None,
            Some(raw) => Some(
                SellingMethod::parse(raw).ok_or(OfferedCatalogueRefusal::SellingMethodUnknown)?,
            ),
        };
        let sort = match sort_raw {
            None => CatalogueSort::NameAsc,
            Some(raw) => {
                CatalogueSort::parse(raw).ok_or(OfferedCatalogueRefusal::SortOrderUnknown)?
            }
        };
        let search = normalize_search_text(q);

        let after = match cursor_raw {
            None => None,
            Some(token) => {
                let fields =
                    decode_cursor_fields(token).ok_or(OfferedCatalogueRefusal::CursorInvalid)?;
                if fields.len() != 6 {
                    return Err(OfferedCatalogueRefusal::CursorInvalid);
                }
                let expected_q = search.as_deref().unwrap_or("");
                let expected_sm = selling_method.map(SellingMethod::as_str).unwrap_or("");
                if fields[0] != "uc014"
                    || fields[1] != expected_q
                    || fields[2] != expected_sm
                    || fields[3] != sort.as_str()
                {
                    return Err(OfferedCatalogueRefusal::CursorInvalid);
                }
                Some(
                    CatalogueCursorBoundary::from_raw_parts(sort, &fields[4], &fields[5])
                        .ok_or(OfferedCatalogueRefusal::CursorInvalid)?,
                )
            }
        };

        Ok(Self {
            search,
            selling_method,
            sort,
            limit,
            after,
        })
    }

    pub fn encode_cursor(&self, last_code: &str, last_name: &str, last_price_cents: i64) -> String {
        let q_str = self.search.as_deref().unwrap_or("");
        let sm_str = self.selling_method.map(SellingMethod::as_str).unwrap_or("");
        let sort_val =
            catalogue_sort_boundary_value(self.sort, last_code, last_name, last_price_cents);
        encode_cursor_fields(&[
            "uc014",
            q_str,
            sm_str,
            self.sort.as_str(),
            &sort_val,
            last_code,
        ])
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OfferedProductView {
    pub code: String,
    pub name: String,
    pub selling_method: SellingMethod,
    pub price_cents: i64,
}

impl OfferedProductView {
    pub fn from_product(p: &Product) -> Self {
        Self {
            code: p.code.clone(),
            name: p.name.clone(),
            selling_method: p.selling_method,
            price_cents: p.price_cents,
        }
    }
}

/// Pure domain execution of `UC-014` (`BR-ORD-028`, `BR-ORD-029`, `BR-GEN-003`, `BR-GEN-004`).
pub fn browse_offered_catalogue(
    products: &[Product],
    query: &OfferedCatalogueQuery,
) -> PageResult<OfferedProductView> {
    let mut matched: Vec<&Product> = products
        .iter()
        .filter(|p| p.offer_status == OfferStatus::OnOffer)
        .filter(|p| query.selling_method.is_none_or(|sm| p.selling_method == sm))
        .filter(|p| matches_product_search(p, query.search.as_deref()))
        .collect();

    matched.sort_by(|a, b| query.sort.compare_products(a, b));

    let post_cursor: Vec<&Product> = match &query.after {
        None => matched,
        Some(boundary) => matched
            .into_iter()
            .filter(|p| boundary.is_strictly_before(p))
            .collect(),
    };

    let page_len = query.limit.get();
    let has_more = post_cursor.len() > page_len;
    let slice = &post_cursor[..post_cursor.len().min(page_len)];
    let next_cursor = if has_more {
        slice
            .last()
            .map(|last| query.encode_cursor(&last.code, &last.name, last.price_cents))
    } else {
        None
    };

    PageResult {
        items: slice
            .iter()
            .map(|p| OfferedProductView::from_product(p))
            .collect(),
        next_cursor,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CatalogueProductsRefusal {
    PageLimitOutOfBounds,
    OfferStatusUnknown,
    SellingMethodUnknown,
    SortOrderUnknown,
    CursorInvalid,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogueProductsQuery {
    pub search: Option<String>,
    pub offer_status: Option<OfferStatus>,
    pub selling_method: Option<SellingMethod>,
    pub sort: CatalogueSort,
    pub limit: PageSize,
    pub after: Option<CatalogueCursorBoundary>,
}

impl CatalogueProductsQuery {
    pub fn validate(
        q: Option<&str>,
        offer_status_raw: Option<&str>,
        selling_method_raw: Option<&str>,
        sort_raw: Option<&str>,
        limit_raw: Option<&str>,
        cursor_raw: Option<&str>,
    ) -> Result<Self, CatalogueProductsRefusal> {
        let limit = PageSize::parse_optional(limit_raw)
            .map_err(|_| CatalogueProductsRefusal::PageLimitOutOfBounds)?;
        let offer_status = match offer_status_raw {
            None => None,
            Some(raw) => {
                Some(OfferStatus::parse(raw).ok_or(CatalogueProductsRefusal::OfferStatusUnknown)?)
            }
        };
        let selling_method = match selling_method_raw {
            None => None,
            Some(raw) => Some(
                SellingMethod::parse(raw).ok_or(CatalogueProductsRefusal::SellingMethodUnknown)?,
            ),
        };
        let sort = match sort_raw {
            None => CatalogueSort::NameAsc,
            Some(raw) => {
                CatalogueSort::parse(raw).ok_or(CatalogueProductsRefusal::SortOrderUnknown)?
            }
        };
        let search = normalize_search_text(q);

        let after = match cursor_raw {
            None => None,
            Some(token) => {
                let fields =
                    decode_cursor_fields(token).ok_or(CatalogueProductsRefusal::CursorInvalid)?;
                if fields.len() != 7 {
                    return Err(CatalogueProductsRefusal::CursorInvalid);
                }
                let expected_q = search.as_deref().unwrap_or("");
                let expected_os = offer_status.map(OfferStatus::as_str).unwrap_or("");
                let expected_sm = selling_method.map(SellingMethod::as_str).unwrap_or("");
                if fields[0] != "uc015"
                    || fields[1] != expected_q
                    || fields[2] != expected_os
                    || fields[3] != expected_sm
                    || fields[4] != sort.as_str()
                {
                    return Err(CatalogueProductsRefusal::CursorInvalid);
                }
                Some(
                    CatalogueCursorBoundary::from_raw_parts(sort, &fields[5], &fields[6])
                        .ok_or(CatalogueProductsRefusal::CursorInvalid)?,
                )
            }
        };

        Ok(Self {
            search,
            offer_status,
            selling_method,
            sort,
            limit,
            after,
        })
    }

    pub fn encode_cursor(&self, last_code: &str, last_name: &str, last_price_cents: i64) -> String {
        let q_str = self.search.as_deref().unwrap_or("");
        let os_str = self.offer_status.map(OfferStatus::as_str).unwrap_or("");
        let sm_str = self.selling_method.map(SellingMethod::as_str).unwrap_or("");
        let sort_val =
            catalogue_sort_boundary_value(self.sort, last_code, last_name, last_price_cents);
        encode_cursor_fields(&[
            "uc015",
            q_str,
            os_str,
            sm_str,
            self.sort.as_str(),
            &sort_val,
            last_code,
        ])
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogueProductView {
    pub code: String,
    pub name: String,
    pub selling_method: SellingMethod,
    pub price_cents: i64,
    pub offer_status: OfferStatus,
}

impl CatalogueProductView {
    pub fn from_product(p: &Product) -> Self {
        Self {
            code: p.code.clone(),
            name: p.name.clone(),
            selling_method: p.selling_method,
            price_cents: p.price_cents,
            offer_status: p.offer_status,
        }
    }
}

/// Pure domain execution of `UC-015` (`BR-ORD-029`, `BR-GEN-003`, `BR-GEN-004`).
pub fn list_catalogue_products(
    products: &[Product],
    query: &CatalogueProductsQuery,
) -> PageResult<CatalogueProductView> {
    let mut matched: Vec<&Product> = products
        .iter()
        .filter(|p| query.offer_status.is_none_or(|os| p.offer_status == os))
        .filter(|p| query.selling_method.is_none_or(|sm| p.selling_method == sm))
        .filter(|p| matches_product_search(p, query.search.as_deref()))
        .collect();

    matched.sort_by(|a, b| query.sort.compare_products(a, b));

    let post_cursor: Vec<&Product> = match &query.after {
        None => matched,
        Some(boundary) => matched
            .into_iter()
            .filter(|p| boundary.is_strictly_before(p))
            .collect(),
    };

    let page_len = query.limit.get();
    let has_more = post_cursor.len() > page_len;
    let slice = &post_cursor[..post_cursor.len().min(page_len)];
    let next_cursor = if has_more {
        slice
            .last()
            .map(|last| query.encode_cursor(&last.code, &last.name, last.price_cents))
    } else {
        None
    };

    PageResult {
        items: slice
            .iter()
            .map(|p| CatalogueProductView::from_product(p))
            .collect(),
        next_cursor,
    }
}

/// Closed 7-stage filter set for customer orders (`BR-ORD-030`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OrderStageFilter {
    AwaitingPayment,
    Confirmed,
    Finalized,
    Dispatched,
    Delivered,
    Undelivered,
    Cancelled,
}

impl OrderStageFilter {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "awaiting-payment" => Some(Self::AwaitingPayment),
            "confirmed" => Some(Self::Confirmed),
            "finalized" => Some(Self::Finalized),
            "dispatched" => Some(Self::Dispatched),
            "delivered" => Some(Self::Delivered),
            "undelivered" => Some(Self::Undelivered),
            "cancelled" => Some(Self::Cancelled),
            _ => None,
        }
    }

    pub fn from_stage(stage: &OrderStage) -> Self {
        match stage {
            OrderStage::AwaitingPayment => Self::AwaitingPayment,
            OrderStage::Confirmed { .. } => Self::Confirmed,
            OrderStage::Finalized { .. } => Self::Finalized,
            OrderStage::Dispatched { .. } => Self::Dispatched,
            OrderStage::Delivered { .. } => Self::Delivered,
            OrderStage::Undelivered { .. } => Self::Undelivered,
            OrderStage::Cancelled { .. } => Self::Cancelled,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::AwaitingPayment => "awaiting-payment",
            Self::Confirmed => "confirmed",
            Self::Finalized => "finalized",
            Self::Dispatched => "dispatched",
            Self::Delivered => "delivered",
            Self::Undelivered => "undelivered",
            Self::Cancelled => "cancelled",
        }
    }

    pub fn matches(self, stage: &OrderStage) -> bool {
        Self::from_stage(stage) == self
    }
}

/// Closed customer order list sort orders (`BR-ORD-030`), tie-broken by `order_number DESC`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CustomerOrderSort {
    PlacedAtDesc,
    DeliveryDateAsc,
}

impl CustomerOrderSort {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "placed_at_desc" => Some(Self::PlacedAtDesc),
            "delivery_date_asc" => Some(Self::DeliveryDateAsc),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::PlacedAtDesc => "placed_at_desc",
            Self::DeliveryDateAsc => "delivery_date_asc",
        }
    }

    pub fn compare_orders(self, a: &Order, b: &Order) -> CmpOrdering {
        match self {
            Self::PlacedAtDesc => b
                .placed_at
                .cmp(&a.placed_at)
                .then_with(|| b.order_number.cmp(&a.order_number)),
            Self::DeliveryDateAsc => a
                .delivery_date
                .cmp(&b.delivery_date)
                .then_with(|| b.order_number.cmp(&a.order_number)),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CustomerOrderCursorBoundary {
    PlacedAtDesc {
        placed_at: DateTime<Utc>,
        order_number: String,
    },
    DeliveryDateAsc {
        delivery_date: NaiveDate,
        order_number: String,
    },
}

impl CustomerOrderCursorBoundary {
    pub fn is_strictly_before(&self, order: &Order) -> bool {
        match self {
            Self::PlacedAtDesc {
                placed_at,
                order_number,
            } => {
                order.placed_at < *placed_at
                    || (order.placed_at == *placed_at
                        && order.order_number.as_str() < order_number.as_str())
            }
            Self::DeliveryDateAsc {
                delivery_date,
                order_number,
            } => {
                order.delivery_date > *delivery_date
                    || (order.delivery_date == *delivery_date
                        && order.order_number.as_str() < order_number.as_str())
            }
        }
    }

    fn from_raw_parts(sort: CustomerOrderSort, sort_val: &str, order_number: &str) -> Option<Self> {
        if order_number.is_empty() {
            return None;
        }
        match sort {
            CustomerOrderSort::PlacedAtDesc => {
                let micros = sort_val.parse::<i64>().ok()?;
                let placed_at = DateTime::from_timestamp_micros(micros)
                    .filter(|dt| (1..=9999).contains(&dt.year()))?;
                Some(Self::PlacedAtDesc {
                    placed_at,
                    order_number: order_number.to_owned(),
                })
            }
            CustomerOrderSort::DeliveryDateAsc => {
                let delivery_date = parse_strict_iso_date(sort_val)?;
                Some(Self::DeliveryDateAsc {
                    delivery_date,
                    order_number: order_number.to_owned(),
                })
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CustomerOrdersRefusal {
    PageLimitOutOfBounds,
    OrderStageUnknown,
    SortOrderUnknown,
    CursorInvalid,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CustomerOrdersQuery {
    pub customer_id: String,
    pub search: Option<String>,
    pub stage: Option<OrderStageFilter>,
    pub sort: CustomerOrderSort,
    pub limit: PageSize,
    pub after: Option<CustomerOrderCursorBoundary>,
}

impl CustomerOrdersQuery {
    pub fn validate(
        customer_id: &str,
        q: Option<&str>,
        stage_raw: Option<&str>,
        sort_raw: Option<&str>,
        limit_raw: Option<&str>,
        cursor_raw: Option<&str>,
    ) -> Result<Self, CustomerOrdersRefusal> {
        let limit = PageSize::parse_optional(limit_raw)
            .map_err(|_| CustomerOrdersRefusal::PageLimitOutOfBounds)?;
        let stage = match stage_raw {
            None => None,
            Some(raw) => {
                Some(OrderStageFilter::parse(raw).ok_or(CustomerOrdersRefusal::OrderStageUnknown)?)
            }
        };
        let sort = match sort_raw {
            None => CustomerOrderSort::PlacedAtDesc,
            Some(raw) => {
                CustomerOrderSort::parse(raw).ok_or(CustomerOrdersRefusal::SortOrderUnknown)?
            }
        };
        let search = normalize_search_text(q);

        let after = match cursor_raw {
            None => None,
            Some(token) => {
                let fields =
                    decode_cursor_fields(token).ok_or(CustomerOrdersRefusal::CursorInvalid)?;
                if fields.len() != 7 {
                    return Err(CustomerOrdersRefusal::CursorInvalid);
                }
                let expected_q = search.as_deref().unwrap_or("");
                let expected_stage = stage.map(OrderStageFilter::as_str).unwrap_or("");
                if fields[0] != "uc016"
                    || fields[1] != customer_id
                    || fields[2] != expected_q
                    || fields[3] != expected_stage
                    || fields[4] != sort.as_str()
                {
                    return Err(CustomerOrdersRefusal::CursorInvalid);
                }
                Some(
                    CustomerOrderCursorBoundary::from_raw_parts(sort, &fields[5], &fields[6])
                        .ok_or(CustomerOrdersRefusal::CursorInvalid)?,
                )
            }
        };

        Ok(Self {
            customer_id: customer_id.to_owned(),
            search,
            stage,
            sort,
            limit,
            after,
        })
    }

    pub fn encode_cursor(
        &self,
        last_order_number: &str,
        last_placed_at: DateTime<Utc>,
        last_delivery_date: NaiveDate,
    ) -> String {
        let q_str = self.search.as_deref().unwrap_or("");
        let stage_str = self.stage.map(OrderStageFilter::as_str).unwrap_or("");
        let sort_val = match self.sort {
            CustomerOrderSort::PlacedAtDesc => last_placed_at.timestamp_micros().to_string(),
            CustomerOrderSort::DeliveryDateAsc => last_delivery_date.format("%Y-%m-%d").to_string(),
        };
        encode_cursor_fields(&[
            "uc016",
            &self.customer_id,
            q_str,
            stage_str,
            self.sort.as_str(),
            &sort_val,
            last_order_number,
        ])
    }
}

/// Summary view of a customer order for `UC-016` (`BR-ORD-030`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OrderSummary {
    pub order_number: String,
    pub stage: OrderStageFilter,
    pub placed_at: DateTime<Utc>,
    pub delivery_date: NaiveDate,
    pub order_cut_off: DateTime<Utc>,
    pub line_count: usize,
    pub delivery_fee_cents: i64,
    pub estimated_total_cents: i64,
    pub maximum_total_cents: i64,
    pub final_total_cents: Option<i64>,
    pub payment_status: PaymentDisplayStatus,
    pub cancellable: bool,
}

impl OrderSummary {
    pub fn project(order: &Order, now: DateTime<Utc>) -> Self {
        let final_total_cents = match &order.stage {
            OrderStage::Finalized {
                final_total_cents, ..
            }
            | OrderStage::Dispatched {
                final_total_cents, ..
            }
            | OrderStage::Delivered {
                final_total_cents, ..
            }
            | OrderStage::Undelivered {
                final_total_cents, ..
            } => Some(*final_total_cents),
            OrderStage::AwaitingPayment
            | OrderStage::Confirmed { .. }
            | OrderStage::Cancelled { .. } => None,
        };
        let cancellable = is_order_cancellable_at(&order.stage, order.order_cut_off, now);
        Self {
            order_number: order.order_number.clone(),
            stage: OrderStageFilter::from_stage(&order.stage),
            placed_at: order.placed_at,
            delivery_date: order.delivery_date,
            order_cut_off: order.order_cut_off,
            line_count: order.lines.len(),
            delivery_fee_cents: order.delivery_fee_cents,
            estimated_total_cents: order.estimated_total_cents,
            maximum_total_cents: order.maximum_total_cents,
            final_total_cents,
            payment_status: order.payment.status,
            cancellable,
        }
    }
}

pub fn is_order_cancellable_at(
    stage: &OrderStage,
    order_cut_off: DateTime<Utc>,
    now: DateTime<Utc>,
) -> bool {
    now < order_cut_off
        && matches!(
            stage,
            OrderStage::AwaitingPayment | OrderStage::Confirmed { .. }
        )
}

/// Pure domain execution of `UC-016` (`BR-GEN-002`, `BR-ORD-030`, `BR-GEN-003`, `BR-GEN-004`).
pub fn list_customer_orders(
    orders: &[Order],
    query: &CustomerOrdersQuery,
    now: DateTime<Utc>,
) -> PageResult<OrderSummary> {
    let mut matched: Vec<&Order> = orders
        .iter()
        .filter(|o| o.customer_id == query.customer_id)
        .filter(|o| query.stage.is_none_or(|st| st.matches(&o.stage)))
        .filter(|o| match query.search.as_deref() {
            None => true,
            Some(needle) => o.order_number.to_lowercase().contains(needle),
        })
        .collect();

    matched.sort_by(|a, b| query.sort.compare_orders(a, b));

    let post_cursor: Vec<&Order> = match &query.after {
        None => matched,
        Some(boundary) => matched
            .into_iter()
            .filter(|o| boundary.is_strictly_before(o))
            .collect(),
    };

    let page_len = query.limit.get();
    let has_more = post_cursor.len() > page_len;
    let slice = &post_cursor[..post_cursor.len().min(page_len)];
    let next_cursor = if has_more {
        slice
            .last()
            .map(|last| query.encode_cursor(&last.order_number, last.placed_at, last.delivery_date))
    } else {
        None
    };

    PageResult {
        items: slice
            .iter()
            .map(|o| OrderSummary::project(o, now))
            .collect(),
        next_cursor,
    }
}

pub fn normalize_search_text(raw: Option<&str>) -> Option<String> {
    let trimmed = raw?.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_lowercase())
    }
}

fn matches_product_search(product: &Product, normalized_search: Option<&str>) -> bool {
    match normalized_search {
        None => true,
        Some(needle) => {
            product.code.to_lowercase().contains(needle)
                || product.name.to_lowercase().contains(needle)
        }
    }
}

fn parse_strict_iso_date(raw: &str) -> Option<NaiveDate> {
    if raw.len() != 10 {
        return None;
    }
    let bytes = raw.as_bytes();
    if bytes[4] != b'-' || bytes[7] != b'-' {
        return None;
    }
    if !bytes
        .iter()
        .enumerate()
        .all(|(i, b)| i == 4 || i == 7 || b.is_ascii_digit())
    {
        return None;
    }
    NaiveDate::parse_from_str(raw, "%Y-%m-%d")
        .ok()
        .filter(|d| (1..=9999).contains(&d.year()))
}

/// Encodes netstring-framed cursor fields `"c1;<byte_len>:<utf8_val>;..."` as RFC 4648 §5
/// URL-safe Base64 without padding.
pub fn encode_cursor_fields(fields: &[&str]) -> String {
    let mut raw = String::from("c1;");
    for f in fields {
        raw.push_str(&f.len().to_string());
        raw.push(':');
        raw.push_str(f);
        raw.push(';');
    }
    base64url_encode_nopad(raw.as_bytes())
}

/// Decodes an RFC 4648 §5 URL-safe no-pad Base64 netstring cursor `"c1;<byte_len>:<utf8_val>;..."`.
pub fn decode_cursor_fields(token: &str) -> Option<Vec<String>> {
    if token.is_empty() {
        return None;
    }
    let bytes = base64url_decode_nopad(token)?;
    let text = String::from_utf8(bytes).ok()?;
    if text.contains('\0') {
        return None;
    }
    let mut rest = text.strip_prefix("c1;")?;
    let mut fields = Vec::new();
    while !rest.is_empty() {
        let (len_str, after_colon) = rest.split_once(':')?;
        if len_str.is_empty() || (len_str.len() > 1 && len_str.starts_with('0')) {
            return None;
        }
        if !len_str.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let byte_len = len_str.parse::<usize>().ok()?;
        let end_with_sep = byte_len.checked_add(1)?;
        if after_colon.len() < end_with_sep {
            return None;
        }
        if !after_colon.is_char_boundary(byte_len) {
            return None;
        }
        let val = after_colon.get(..byte_len)?;
        if after_colon.as_bytes().get(byte_len) != Some(&b';') {
            return None;
        }
        fields.push(val.to_owned());
        rest = after_colon.get(end_with_sep..)?;
    }
    if fields.is_empty() {
        return None;
    }
    Some(fields)
}

const B64URL_ALPHABET: &[u8; 64] =
    b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

fn base64url_encode_nopad(input: &[u8]) -> String {
    let mut out = String::with_capacity(input.len().div_ceil(3) * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0];
        let b1 = if chunk.len() > 1 { chunk[1] } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] } else { 0 };

        out.push(B64URL_ALPHABET[(b0 >> 2) as usize] as char);
        out.push(B64URL_ALPHABET[(((b0 & 0x03) << 4) | (b1 >> 4)) as usize] as char);
        if chunk.len() > 1 {
            out.push(B64URL_ALPHABET[(((b1 & 0x0f) << 2) | (b2 >> 6)) as usize] as char);
        }
        if chunk.len() > 2 {
            out.push(B64URL_ALPHABET[(b2 & 0x3f) as usize] as char);
        }
    }
    out
}

fn b64url_val(byte: u8) -> Option<u8> {
    match byte {
        b'A'..=b'Z' => Some(byte - b'A'),
        b'a'..=b'z' => Some(byte - b'a' + 26),
        b'0'..=b'9' => Some(byte - b'0' + 52),
        b'-' => Some(62),
        b'_' => Some(63),
        _ => None,
    }
}

fn base64url_decode_nopad(token: &str) -> Option<Vec<u8>> {
    let bytes = token.as_bytes();
    if bytes.len() % 4 == 1 {
        return None;
    }
    let mut out = Vec::with_capacity(bytes.len() * 3 / 4);
    let mut i = 0;
    while i + 4 <= bytes.len() {
        let v0 = b64url_val(bytes[i])?;
        let v1 = b64url_val(bytes[i + 1])?;
        let v2 = b64url_val(bytes[i + 2])?;
        let v3 = b64url_val(bytes[i + 3])?;
        out.push((v0 << 2) | (v1 >> 4));
        out.push((v1 << 4) | (v2 >> 2));
        out.push((v2 << 6) | v3);
        i += 4;
    }
    match bytes.len() - i {
        0 => {}
        2 => {
            let v0 = b64url_val(bytes[i])?;
            let v1 = b64url_val(bytes[i + 1])?;
            if (v1 & 0x0f) != 0 {
                return None;
            }
            out.push((v0 << 2) | (v1 >> 4));
        }
        3 => {
            let v0 = b64url_val(bytes[i])?;
            let v1 = b64url_val(bytes[i + 1])?;
            let v2 = b64url_val(bytes[i + 2])?;
            if (v2 & 0x03) != 0 {
                return None;
            }
            out.push((v0 << 2) | (v1 >> 4));
            out.push((v1 << 4) | (v2 >> 2));
        }
        _ => return None,
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use chrono::TimeZone;

    use super::*;
    use crate::order::OrderLine;
    use crate::types::{DeliveryAddress, PaymentFacts, PickedQuantity, RequestedQuantity};

    fn sample_product(
        code: &str,
        name: &str,
        sm: SellingMethod,
        price_cents: i64,
        status: OfferStatus,
    ) -> Product {
        Product {
            code: code.to_owned(),
            version: 1,
            name: name.to_owned(),
            selling_method: sm,
            price_cents,
            offer_status: status,
        }
    }

    fn sample_order(
        order_number: &str,
        customer_id: &str,
        stage: OrderStage,
        placed_at: DateTime<Utc>,
        delivery_date: NaiveDate,
        order_cut_off: DateTime<Utc>,
        payment_status: PaymentDisplayStatus,
    ) -> Order {
        Order {
            order_number: order_number.to_owned(),
            version: 1,
            customer_id: customer_id.to_owned(),
            placed_at,
            delivery_date,
            delivery_address: DeliveryAddress {
                recipient_name: "Ada Lovelace".to_owned(),
                street_and_number: "12 High St".to_owned(),
                city: "London".to_owned(),
                postcode: "SW1A 1AA".to_owned(),
            },
            delivery_note: None,
            order_cut_off,
            lines: vec![OrderLine {
                product_code: "PEAR-CONF".to_owned(),
                product_name: "Conference pears".to_owned(),
                selling_method: SellingMethod::Weighed,
                requested_quantity: RequestedQuantity::Grams(1000),
                agreed_price_cents: 2000,
                estimated_amount_cents: 2000,
                picked_quantity: Some(PickedQuantity::Grams(1000)),
                final_amount_cents: Some(2000),
            }],
            delivery_fee_cents: 490,
            estimated_merchandise_total_cents: 2000,
            estimated_total_cents: 2490,
            maximum_merchandise_total_cents: 2200,
            maximum_total_cents: 2690,
            stage,
            payment: PaymentFacts {
                status: payment_status,
                latest_decline_reason: None,
                authorized_cents: None,
                captured_cents: None,
                released_cents: None,
            },
            refunds: Vec::new(),
            history: Vec::new(),
        }
    }

    // --- BR-GEN-003 (7 rows) ---
    #[test]
    fn br_gen_003_row_1_omitted_defaults_to_20() {
        assert_eq!(PageSize::parse_optional(None).unwrap().get(), 20);
    }

    #[test]
    fn br_gen_003_row_2_minimum_1_allowed() {
        assert_eq!(PageSize::parse_optional(Some("1")).unwrap().get(), 1);
    }

    #[test]
    fn br_gen_003_row_3_standard_20_allowed() {
        assert_eq!(PageSize::parse_optional(Some("20")).unwrap().get(), 20);
    }

    #[test]
    fn br_gen_003_row_4_maximum_100_allowed() {
        assert_eq!(PageSize::parse_optional(Some("100")).unwrap().get(), 100);
    }

    #[test]
    fn br_gen_003_row_5_zero_refused() {
        assert_eq!(
            PageSize::parse_optional(Some("0")),
            Err(PageLimitOutOfBounds)
        );
    }

    #[test]
    fn br_gen_003_row_6_negative_refused() {
        assert_eq!(
            PageSize::parse_optional(Some("-5")),
            Err(PageLimitOutOfBounds)
        );
    }

    #[test]
    fn br_gen_003_row_7_above_100_refused() {
        assert_eq!(
            PageSize::parse_optional(Some("101")),
            Err(PageLimitOutOfBounds)
        );
    }

    // --- BR-GEN-004 (6 rows + golden cursor parity) ---
    #[test]
    fn br_gen_004_row_1_first_page_emits_bound_cursor_when_more_remain() {
        let products = vec![
            sample_product(
                "PEAR-A",
                "Pear A",
                SellingMethod::Weighed,
                250,
                OfferStatus::OnOffer,
            ),
            sample_product(
                "PEAR-B",
                "Pear B",
                SellingMethod::Weighed,
                250,
                OfferStatus::OnOffer,
            ),
            sample_product(
                "PEAR-C",
                "Pear C",
                SellingMethod::Weighed,
                250,
                OfferStatus::OnOffer,
            ),
        ];
        let q = OfferedCatalogueQuery::validate(Some("pear"), None, None, Some("2"), None).unwrap();
        let page1 = browse_offered_catalogue(&products, &q);
        let codes: Vec<&str> = page1.items.iter().map(|p| p.code.as_str()).collect();
        assert_eq!(codes, vec!["PEAR-A", "PEAR-B"]);
        assert!(page1.next_cursor.is_some());
    }

    #[test]
    fn br_gen_004_row_2_second_page_advances_strictly_past_boundary_with_no_next_cursor() {
        let products = vec![
            sample_product(
                "PEAR-A",
                "Pear A",
                SellingMethod::Weighed,
                250,
                OfferStatus::OnOffer,
            ),
            sample_product(
                "PEAR-B",
                "Pear B",
                SellingMethod::Weighed,
                250,
                OfferStatus::OnOffer,
            ),
            sample_product(
                "PEAR-C",
                "Pear C",
                SellingMethod::Weighed,
                250,
                OfferStatus::OnOffer,
            ),
        ];
        let q1 =
            OfferedCatalogueQuery::validate(Some("pear"), None, None, Some("2"), None).unwrap();
        let page1 = browse_offered_catalogue(&products, &q1);
        let q2 = OfferedCatalogueQuery::validate(
            Some("pear"),
            None,
            None,
            Some("2"),
            page1.next_cursor.as_deref(),
        )
        .unwrap();
        let page2 = browse_offered_catalogue(&products, &q2);
        let codes: Vec<&str> = page2.items.iter().map(|p| p.code.as_str()).collect();
        assert_eq!(codes, vec!["PEAR-C"]);
        assert_eq!(page2.next_cursor, None);
    }

    #[test]
    fn br_gen_004_row_3_exact_page_boundary_omits_next_cursor() {
        let products = vec![
            sample_product(
                "PEAR-A",
                "Pear A",
                SellingMethod::Weighed,
                250,
                OfferStatus::OnOffer,
            ),
            sample_product(
                "PEAR-B",
                "Pear B",
                SellingMethod::Weighed,
                250,
                OfferStatus::OnOffer,
            ),
        ];
        let q = OfferedCatalogueQuery::validate(Some("pear"), None, None, Some("2"), None).unwrap();
        let page = browse_offered_catalogue(&products, &q);
        assert_eq!(page.items.len(), 2);
        assert_eq!(page.next_cursor, None);
    }

    #[test]
    fn br_gen_004_row_4_malformed_cursor_refused() {
        assert_eq!(
            OfferedCatalogueQuery::validate(
                Some("pear"),
                None,
                None,
                Some("2"),
                Some("%%%not-a-valid-cursor%%%")
            ),
            Err(OfferedCatalogueRefusal::CursorInvalid)
        );
    }

    #[test]
    fn br_gen_004_row_5_cursor_mismatched_with_sort_order_refused() {
        let q1 =
            OfferedCatalogueQuery::validate(Some("pear"), None, None, Some("2"), None).unwrap();
        let cursor = q1.encode_cursor("PEAR-B", "Pear B", 250);
        assert_eq!(
            OfferedCatalogueQuery::validate(
                Some("pear"),
                None,
                Some("price_asc"),
                Some("2"),
                Some(&cursor)
            ),
            Err(OfferedCatalogueRefusal::CursorInvalid)
        );
    }

    #[test]
    fn br_gen_004_row_6_cursor_mismatched_with_filter_criteria_refused() {
        let q1 =
            OfferedCatalogueQuery::validate(Some("pear"), None, None, Some("2"), None).unwrap();
        let cursor = q1.encode_cursor("PEAR-B", "Pear B", 250);
        assert_eq!(
            OfferedCatalogueQuery::validate(Some("apple"), None, None, Some("2"), Some(&cursor)),
            Err(OfferedCatalogueRefusal::CursorInvalid)
        );
    }

    #[test]
    fn uc_015_golden_sample_cursor_matches_byte_for_byte() {
        let products = vec![
            sample_product(
                "PEAR-CONF",
                "Conference pears",
                SellingMethod::Weighed,
                201,
                OfferStatus::OnOffer,
            ),
            sample_product(
                "APPL-GALA",
                "Gala apples",
                SellingMethod::Weighed,
                201,
                OfferStatus::Withdrawn,
            ),
            sample_product(
                "OIL-OLIV-1L",
                "Olive oil, 1 litre",
                SellingMethod::Unit,
                890,
                OfferStatus::OnOffer,
            ),
        ];
        let q = CatalogueProductsQuery::validate(None, None, None, None, Some("2"), None).unwrap();
        let page1 = list_catalogue_products(&products, &q);
        assert_eq!(
            page1.next_cursor.as_deref(),
            Some("YzE7NTp1YzAxNTswOjswOjswOjs4Om5hbWVfYXNjOzExOkdhbGEgYXBwbGVzOzk6QVBQTC1HQUxBOw")
        );
    }

    // --- BR-ORD-028 (3 rows) ---
    #[test]
    fn br_ord_028_row_1_excludes_withdrawn_products_when_search_omitted() {
        let products = vec![
            sample_product(
                "PEAR-CONF",
                "Conference pears",
                SellingMethod::Weighed,
                201,
                OfferStatus::OnOffer,
            ),
            sample_product(
                "APPL-GALA",
                "Gala apples",
                SellingMethod::Weighed,
                201,
                OfferStatus::Withdrawn,
            ),
        ];
        let q = OfferedCatalogueQuery::validate(None, None, None, None, None).unwrap();
        let res = browse_offered_catalogue(&products, &q);
        let codes: Vec<&str> = res.items.iter().map(|p| p.code.as_str()).collect();
        assert_eq!(codes, vec!["PEAR-CONF"]);
    }

    #[test]
    fn br_ord_028_row_2_excludes_withdrawn_products_even_when_search_matches() {
        let products = vec![
            sample_product(
                "PEAR-CONF",
                "Conference pears",
                SellingMethod::Weighed,
                201,
                OfferStatus::OnOffer,
            ),
            sample_product(
                "PEAR-BOSC",
                "Bosc pears",
                SellingMethod::Weighed,
                240,
                OfferStatus::Withdrawn,
            ),
        ];
        let q = OfferedCatalogueQuery::validate(Some("pear"), None, None, None, None).unwrap();
        let res = browse_offered_catalogue(&products, &q);
        let codes: Vec<&str> = res.items.iter().map(|p| p.code.as_str()).collect();
        assert_eq!(codes, vec!["PEAR-CONF"]);
    }

    #[test]
    fn br_ord_028_row_3_returns_empty_list_when_only_withdrawn_matches() {
        let products = vec![sample_product(
            "APPL-GALA",
            "Gala apples",
            SellingMethod::Weighed,
            201,
            OfferStatus::Withdrawn,
        )];
        let q = OfferedCatalogueQuery::validate(Some("gala"), None, None, None, None).unwrap();
        let res = browse_offered_catalogue(&products, &q);
        assert!(res.items.is_empty());
        assert_eq!(res.next_cursor, None);
    }

    // --- BR-ORD-029 (9 rows) ---
    #[test]
    fn br_ord_029_row_1_default_name_asc_breaks_ties_by_code_asc() {
        let products = vec![
            sample_product(
                "PEAR-B",
                "Pear",
                SellingMethod::Weighed,
                250,
                OfferStatus::OnOffer,
            ),
            sample_product(
                "PEAR-A",
                "Pear",
                SellingMethod::Weighed,
                250,
                OfferStatus::OnOffer,
            ),
        ];
        let q = CatalogueProductsQuery::validate(None, None, None, None, None, None).unwrap();
        let res = list_catalogue_products(&products, &q);
        let codes: Vec<&str> = res.items.iter().map(|p| p.code.as_str()).collect();
        assert_eq!(codes, vec!["PEAR-A", "PEAR-B"]);
    }

    #[test]
    fn br_ord_029_row_2_case_insensitive_product_name_search() {
        let products = vec![
            sample_product(
                "PEAR-CONF",
                "Conference pears",
                SellingMethod::Weighed,
                320,
                OfferStatus::OnOffer,
            ),
            sample_product(
                "OIL-OLIV",
                "Extra virgin olive oil",
                SellingMethod::Unit,
                950,
                OfferStatus::OnOffer,
            ),
        ];
        let q =
            CatalogueProductsQuery::validate(Some("conf"), None, None, None, None, None).unwrap();
        let res = list_catalogue_products(&products, &q);
        let codes: Vec<&str> = res.items.iter().map(|p| p.code.as_str()).collect();
        assert_eq!(codes, vec!["PEAR-CONF"]);
    }

    #[test]
    fn br_ord_029_row_3_case_insensitive_product_code_search() {
        let products = vec![
            sample_product(
                "PEAR-CONF",
                "Conference pears",
                SellingMethod::Weighed,
                320,
                OfferStatus::OnOffer,
            ),
            sample_product(
                "OIL-OLIV",
                "Extra virgin olive oil",
                SellingMethod::Unit,
                950,
                OfferStatus::OnOffer,
            ),
        ];
        let q =
            CatalogueProductsQuery::validate(Some("oil-"), None, None, None, None, None).unwrap();
        let res = list_catalogue_products(&products, &q);
        let codes: Vec<&str> = res.items.iter().map(|p| p.code.as_str()).collect();
        assert_eq!(codes, vec!["OIL-OLIV"]);
    }

    #[test]
    fn br_ord_029_row_4_combined_selling_method_and_offer_status_filter() {
        let products = vec![
            sample_product(
                "PEAR-CONF",
                "Conference pears",
                SellingMethod::Weighed,
                320,
                OfferStatus::OnOffer,
            ),
            sample_product(
                "PEAR-BOSC",
                "Bosc pears",
                SellingMethod::Weighed,
                320,
                OfferStatus::Withdrawn,
            ),
            sample_product(
                "OIL-OLIV",
                "Olive oil",
                SellingMethod::Unit,
                950,
                OfferStatus::Withdrawn,
            ),
        ];
        let q = CatalogueProductsQuery::validate(
            None,
            Some("withdrawn"),
            Some("weighed"),
            None,
            None,
            None,
        )
        .unwrap();
        let res = list_catalogue_products(&products, &q);
        let codes: Vec<&str> = res.items.iter().map(|p| p.code.as_str()).collect();
        assert_eq!(codes, vec!["PEAR-BOSC"]);
    }

    #[test]
    fn br_ord_029_row_5_price_asc_breaks_ties_by_code_asc() {
        let products = vec![
            sample_product(
                "PEAR-CONF",
                "Conference pears",
                SellingMethod::Weighed,
                280,
                OfferStatus::OnOffer,
            ),
            sample_product(
                "APPL-GALA",
                "Gala apples",
                SellingMethod::Weighed,
                280,
                OfferStatus::OnOffer,
            ),
            sample_product(
                "OIL-OLIV",
                "Olive oil",
                SellingMethod::Unit,
                950,
                OfferStatus::OnOffer,
            ),
        ];
        let q = CatalogueProductsQuery::validate(None, None, None, Some("price_asc"), None, None)
            .unwrap();
        let res = list_catalogue_products(&products, &q);
        let codes: Vec<&str> = res.items.iter().map(|p| p.code.as_str()).collect();
        assert_eq!(codes, vec!["APPL-GALA", "PEAR-CONF", "OIL-OLIV"]);
    }

    #[test]
    fn br_ord_029_row_6_price_desc_breaks_ties_by_code_asc() {
        let products = vec![
            sample_product(
                "PEAR-CONF",
                "Conference pears",
                SellingMethod::Weighed,
                280,
                OfferStatus::OnOffer,
            ),
            sample_product(
                "APPL-GALA",
                "Gala apples",
                SellingMethod::Weighed,
                280,
                OfferStatus::OnOffer,
            ),
            sample_product(
                "OIL-OLIV",
                "Olive oil",
                SellingMethod::Unit,
                950,
                OfferStatus::OnOffer,
            ),
        ];
        let q = CatalogueProductsQuery::validate(None, None, None, Some("price_desc"), None, None)
            .unwrap();
        let res = list_catalogue_products(&products, &q);
        let codes: Vec<&str> = res.items.iter().map(|p| p.code.as_str()).collect();
        assert_eq!(codes, vec!["OIL-OLIV", "APPL-GALA", "PEAR-CONF"]);
    }

    #[test]
    fn br_ord_029_row_7_unknown_selling_method_refused() {
        assert_eq!(
            CatalogueProductsQuery::validate(None, None, Some("bulk"), None, None, None),
            Err(CatalogueProductsRefusal::SellingMethodUnknown)
        );
    }

    #[test]
    fn br_ord_029_row_8_unknown_offer_status_refused() {
        assert_eq!(
            CatalogueProductsQuery::validate(None, Some("archived"), None, None, None, None),
            Err(CatalogueProductsRefusal::OfferStatusUnknown)
        );
    }

    #[test]
    fn br_ord_029_row_9_unknown_sort_order_refused() {
        assert_eq!(
            CatalogueProductsQuery::validate(None, None, None, Some("newest"), None, None),
            Err(CatalogueProductsRefusal::SortOrderUnknown)
        );
    }

    // --- BR-ORD-030 (8 rows) + BR-GEN-002 ownership ---
    #[test]
    fn br_ord_030_row_1_default_placed_at_desc_breaks_ties_by_order_number_desc() {
        let t = Utc.with_ymd_and_hms(2026, 4, 10, 10, 0, 0).unwrap();
        let cutoff = Utc.with_ymd_and_hms(2026, 4, 11, 19, 0, 0).unwrap();
        let d = NaiveDate::from_ymd_opt(2026, 4, 12).unwrap();
        let orders = vec![
            sample_order(
                "O-1001",
                "C-1",
                OrderStage::Confirmed { confirmed_at: t },
                t,
                d,
                cutoff,
                PaymentDisplayStatus::Authorized,
            ),
            sample_order(
                "O-1002",
                "C-1",
                OrderStage::Confirmed { confirmed_at: t },
                t,
                d,
                cutoff,
                PaymentDisplayStatus::Authorized,
            ),
        ];
        let q = CustomerOrdersQuery::validate("C-1", None, None, None, None, None).unwrap();
        let res = list_customer_orders(&orders, &q, t);
        let nums: Vec<&str> = res.items.iter().map(|o| o.order_number.as_str()).collect();
        assert_eq!(nums, vec!["O-1002", "O-1001"]);
    }

    #[test]
    fn br_ord_030_row_2_delivery_date_asc_breaks_ties_by_order_number_desc() {
        let t = Utc.with_ymd_and_hms(2026, 4, 10, 10, 0, 0).unwrap();
        let cutoff = Utc.with_ymd_and_hms(2026, 4, 11, 19, 0, 0).unwrap();
        let d12 = NaiveDate::from_ymd_opt(2026, 4, 12).unwrap();
        let d13 = NaiveDate::from_ymd_opt(2026, 4, 13).unwrap();
        let orders = vec![
            sample_order(
                "O-1001",
                "C-1",
                OrderStage::Confirmed { confirmed_at: t },
                t,
                d12,
                cutoff,
                PaymentDisplayStatus::Authorized,
            ),
            sample_order(
                "O-1003",
                "C-1",
                OrderStage::Confirmed { confirmed_at: t },
                t,
                d12,
                cutoff,
                PaymentDisplayStatus::Authorized,
            ),
            sample_order(
                "O-1002",
                "C-1",
                OrderStage::Confirmed { confirmed_at: t },
                t,
                d13,
                cutoff,
                PaymentDisplayStatus::Authorized,
            ),
        ];
        let q =
            CustomerOrdersQuery::validate("C-1", None, None, Some("delivery_date_asc"), None, None)
                .unwrap();
        let res = list_customer_orders(&orders, &q, t);
        let nums: Vec<&str> = res.items.iter().map(|o| o.order_number.as_str()).collect();
        assert_eq!(nums, vec!["O-1003", "O-1001", "O-1002"]);
    }

    #[test]
    fn br_ord_030_row_3_case_insensitive_order_number_search_and_own_orders_only() {
        let t = Utc.with_ymd_and_hms(2026, 4, 10, 10, 0, 0).unwrap();
        let cutoff = Utc.with_ymd_and_hms(2026, 4, 11, 19, 0, 0).unwrap();
        let d = NaiveDate::from_ymd_opt(2026, 4, 12).unwrap();
        let orders = vec![
            sample_order(
                "O-1001",
                "C-1",
                OrderStage::Confirmed { confirmed_at: t },
                t,
                d,
                cutoff,
                PaymentDisplayStatus::Authorized,
            ),
            sample_order(
                "O-1002",
                "C-1",
                OrderStage::Confirmed { confirmed_at: t },
                t,
                d,
                cutoff,
                PaymentDisplayStatus::Authorized,
            ),
            sample_order(
                "O-1002-OTHER",
                "C-2",
                OrderStage::Confirmed { confirmed_at: t },
                t,
                d,
                cutoff,
                PaymentDisplayStatus::Authorized,
            ),
        ];
        let q =
            CustomerOrdersQuery::validate("C-1", Some("o-1002"), None, None, None, None).unwrap();
        let res = list_customer_orders(&orders, &q, t);
        let nums: Vec<&str> = res.items.iter().map(|o| o.order_number.as_str()).collect();
        assert_eq!(nums, vec!["O-1002"]);
    }

    #[test]
    fn br_ord_030_row_4_stage_filter_selects_matching_stage() {
        let t = Utc.with_ymd_and_hms(2026, 4, 10, 10, 0, 0).unwrap();
        let cutoff = Utc.with_ymd_and_hms(2026, 4, 11, 19, 0, 0).unwrap();
        let d = NaiveDate::from_ymd_opt(2026, 4, 12).unwrap();
        let orders = vec![
            sample_order(
                "O-1001",
                "C-1",
                OrderStage::Confirmed { confirmed_at: t },
                t,
                d,
                cutoff,
                PaymentDisplayStatus::Authorized,
            ),
            sample_order(
                "O-1002",
                "C-1",
                OrderStage::Delivered {
                    confirmed_at: t,
                    final_merchandise_total_cents: 1889,
                    final_total_cents: 2379,
                    carrier_id: "CARR-1".to_owned(),
                    tracking_number: "TRK-1".to_owned(),
                    handed_over_at: cutoff,
                    delivered_at: cutoff,
                },
                t,
                d,
                cutoff,
                PaymentDisplayStatus::Captured,
            ),
        ];
        let q = CustomerOrdersQuery::validate("C-1", None, Some("confirmed"), None, None, None)
            .unwrap();
        let res = list_customer_orders(&orders, &q, t);
        let nums: Vec<&str> = res.items.iter().map(|o| o.order_number.as_str()).collect();
        assert_eq!(nums, vec!["O-1001"]);
    }

    #[test]
    fn br_ord_030_row_5_confirmed_strictly_before_cutoff_is_cancellable_without_final_total() {
        let placed = Utc.with_ymd_and_hms(2026, 4, 10, 10, 0, 0).unwrap();
        let cutoff = Utc.with_ymd_and_hms(2026, 4, 11, 19, 0, 0).unwrap();
        let now = Utc.with_ymd_and_hms(2026, 4, 11, 18, 59, 59).unwrap();
        let d = NaiveDate::from_ymd_opt(2026, 4, 12).unwrap();
        let orders = vec![sample_order(
            "O-1001",
            "C-1",
            OrderStage::Confirmed {
                confirmed_at: placed,
            },
            placed,
            d,
            cutoff,
            PaymentDisplayStatus::Authorized,
        )];
        let q = CustomerOrdersQuery::validate("C-1", None, None, None, None, None).unwrap();
        let res = list_customer_orders(&orders, &q, now);
        assert!(res.items[0].cancellable);
        assert_eq!(res.items[0].final_total_cents, None);
    }

    #[test]
    fn br_ord_030_row_6_at_exact_cutoff_not_cancellable_and_finalized_exposes_final_total() {
        let placed = Utc.with_ymd_and_hms(2026, 4, 10, 10, 0, 0).unwrap();
        let cutoff = Utc.with_ymd_and_hms(2026, 4, 11, 19, 0, 0).unwrap();
        let d = NaiveDate::from_ymd_opt(2026, 4, 12).unwrap();
        let orders = vec![
            sample_order(
                "O-1001",
                "C-1",
                OrderStage::Confirmed {
                    confirmed_at: placed,
                },
                placed,
                d,
                cutoff,
                PaymentDisplayStatus::Authorized,
            ),
            sample_order(
                "O-1002",
                "C-1",
                OrderStage::Finalized {
                    confirmed_at: placed,
                    final_merchandise_total_cents: 1889,
                    final_total_cents: 2379,
                },
                placed,
                d,
                cutoff,
                PaymentDisplayStatus::Captured,
            ),
        ];
        let q = CustomerOrdersQuery::validate("C-1", None, None, None, None, None).unwrap();
        let res = list_customer_orders(&orders, &q, cutoff);
        // Sorted placed_at DESC, order_number DESC -> O-1002 first, O-1001 second.
        assert_eq!(res.items[0].order_number, "O-1002");
        assert!(!res.items[0].cancellable);
        assert_eq!(res.items[0].final_total_cents, Some(2379));
        assert_eq!(res.items[1].order_number, "O-1001");
        assert!(!res.items[1].cancellable);
        assert_eq!(res.items[1].final_total_cents, None);
    }

    #[test]
    fn br_ord_030_row_7_unknown_order_stage_refused() {
        assert_eq!(
            CustomerOrdersQuery::validate("C-1", None, Some("shipped"), None, None, None),
            Err(CustomerOrdersRefusal::OrderStageUnknown)
        );
    }

    #[test]
    fn br_ord_030_row_8_unknown_customer_order_sort_refused() {
        assert_eq!(
            CustomerOrdersQuery::validate("C-1", None, None, Some("amount_desc"), None, None),
            Err(CustomerOrdersRefusal::SortOrderUnknown)
        );
    }

    #[test]
    fn cursor_decoder_rejects_usize_max_overflow_nul_bytes_and_out_of_range_timestamps() {
        // `c1;18446744073709551615:;` -> must return CursorInvalid without integer overflow panic.
        let overflow_cursor = "YzE7MTg0NDY3NDQwNzM3MDk1NTE2MTU6Ow";
        assert_eq!(decode_cursor_fields(overflow_cursor), None);
        assert_eq!(
            OfferedCatalogueQuery::validate(None, None, None, None, Some(overflow_cursor)),
            Err(OfferedCatalogueRefusal::CursorInvalid)
        );
        assert_eq!(
            CatalogueProductsQuery::validate(None, None, None, None, None, Some(overflow_cursor)),
            Err(CatalogueProductsRefusal::CursorInvalid)
        );
        assert_eq!(
            CustomerOrdersQuery::validate("C-1", None, None, None, None, Some(overflow_cursor)),
            Err(CustomerOrdersRefusal::CursorInvalid)
        );

        // Embedded NUL byte inside cursor fields -> CursorInvalid.
        let nul_cat_cursor =
            encode_cursor_fields(&["uc014", "", "", "name_asc", "Pear\0X", "PEAR\0X"]);
        assert_eq!(
            OfferedCatalogueQuery::validate(None, None, None, None, Some(&nul_cat_cursor)),
            Err(OfferedCatalogueRefusal::CursorInvalid)
        );
        let nul_ord_cursor = encode_cursor_fields(&[
            "uc016",
            "C-1",
            "",
            "",
            "placed_at_desc",
            "1775820000000000",
            "O-1\0X",
        ]);
        assert_eq!(
            CustomerOrdersQuery::validate("C-1", None, None, None, None, Some(&nul_ord_cursor)),
            Err(CustomerOrdersRefusal::CursorInvalid)
        );

        // Year -5000 and year 0 timestamps / dates -> CursorInvalid (matches PostgreSQL year 1..=9999 bounds).
        let neg_year_micros = Utc
            .with_ymd_and_hms(-5000, 1, 1, 0, 0, 0)
            .unwrap()
            .timestamp_micros()
            .to_string();
        let neg_year_cursor = encode_cursor_fields(&[
            "uc016",
            "C-1",
            "",
            "",
            "placed_at_desc",
            &neg_year_micros,
            "O-1001",
        ]);
        assert_eq!(
            CustomerOrdersQuery::validate("C-1", None, None, None, None, Some(&neg_year_cursor)),
            Err(CustomerOrdersRefusal::CursorInvalid)
        );

        let zero_year_date_cursor = encode_cursor_fields(&[
            "uc016",
            "C-1",
            "",
            "",
            "delivery_date_asc",
            "0000-01-01",
            "O-1001",
        ]);
        assert_eq!(
            CustomerOrdersQuery::validate(
                "C-1",
                None,
                None,
                Some("delivery_date_asc"),
                None,
                Some(&zero_year_date_cursor),
            ),
            Err(CustomerOrdersRefusal::CursorInvalid)
        );
    }

    #[test]
    fn search_treats_percent_underscore_and_backslash_as_literals_in_catalogue_and_orders() {
        let products = vec![
            sample_product(
                "OIL-100",
                "100% Pure_Olive\\Oil",
                SellingMethod::Unit,
                750,
                OfferStatus::OnOffer,
            ),
            sample_product(
                "OIL-200",
                "1000 PureXOlive/Oil",
                SellingMethod::Unit,
                750,
                OfferStatus::OnOffer,
            ),
        ];

        for literal in ["100%", "pure_olive", "olive\\oil"] {
            let q14 =
                OfferedCatalogueQuery::validate(Some(literal), None, None, None, None).unwrap();
            let r14 = browse_offered_catalogue(&products, &q14);
            assert_eq!(
                r14.items
                    .iter()
                    .map(|p| p.code.as_str())
                    .collect::<Vec<_>>(),
                vec!["OIL-100"],
                "literal: {literal}"
            );

            let q15 = CatalogueProductsQuery::validate(Some(literal), None, None, None, None, None)
                .unwrap();
            let r15 = list_catalogue_products(&products, &q15);
            assert_eq!(
                r15.items
                    .iter()
                    .map(|p| p.code.as_str())
                    .collect::<Vec<_>>(),
                vec!["OIL-100"],
                "literal: {literal}"
            );
        }

        let placed = Utc.with_ymd_and_hms(2026, 4, 10, 10, 0, 0).unwrap();
        let cutoff = Utc.with_ymd_and_hms(2026, 4, 11, 19, 0, 0).unwrap();
        let d = NaiveDate::from_ymd_opt(2026, 4, 12).unwrap();
        let orders = vec![
            sample_order(
                "O-100_A%1\\Z",
                "C-1",
                OrderStage::AwaitingPayment,
                placed,
                d,
                cutoff,
                PaymentDisplayStatus::Open,
            ),
            sample_order(
                "O-100XA99/Z",
                "C-1",
                OrderStage::AwaitingPayment,
                placed,
                d,
                cutoff,
                PaymentDisplayStatus::Open,
            ),
        ];
        for literal in ["_a", "%1", "\\z"] {
            let q16 = CustomerOrdersQuery::validate("C-1", Some(literal), None, None, None, None)
                .unwrap();
            let r16 = list_customer_orders(&orders, &q16, placed);
            assert_eq!(
                r16.items
                    .iter()
                    .map(|o| o.order_number.as_str())
                    .collect::<Vec<_>>(),
                vec!["O-100_A%1\\Z"],
                "literal: {literal}"
            );
        }
    }
}
