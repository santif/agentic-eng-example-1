//! Wire DTOs strictly aligned with `contracts/http/{ordering,billing,shipping}.openapi.yaml`.
//! @implements ADR-0004, ADR-0017, UC-001, UC-002, UC-003, UC-005, UC-006, UC-007, UC-008, UC-009, UC-010, UC-011, UC-012, UC-013, UC-014, UC-015, UC-016, UC-017

use serde::{Deserialize, Serialize};

/// Quantity in grams (weighed product) or pieces (unit product).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Quantity {
    Grams { grams: i64 },
    Pieces { pieces: i64 },
}

impl Quantity {
    pub fn format_human(&self) -> String {
        match self {
            Quantity::Grams { grams } => {
                if *grams >= 1000 && grams % 1000 == 0 {
                    format!("{} kg", grams / 1000)
                } else {
                    format!("{grams} g")
                }
            }
            Quantity::Pieces { pieces } => {
                if *pieces == 1 {
                    "1 pc".to_owned()
                } else {
                    format!("{pieces} pcs")
                }
            }
        }
    }
}

/// Formats integer cents into a decimal money string (e.g. `2491` -> `24.91`).
pub fn format_cents(cents: i64) -> String {
    let sign = if cents < 0 { "-" } else { "" };
    let abs = cents.unsigned_abs();
    format!("{sign}{}.{:02}", abs / 100, abs % 100)
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Address {
    pub recipient_name: String,
    pub street_and_number: String,
    pub city: String,
    pub postcode: String,
}

// --- Ordering requests ---

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlaceOrderLineRequest {
    pub product_code: String,
    pub requested_quantity: Quantity,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlaceOrderRequest {
    pub delivery_date: String,
    pub delivery_address: Address,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delivery_note: Option<String>,
    pub lines: Vec<PlaceOrderLineRequest>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LineRefundRequest {
    pub product_code: String,
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AddProductRequest {
    pub code: String,
    pub name: String,
    pub selling_method: String,
    pub price_cents: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProductPriceRequest {
    pub price_cents: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OfferStatusRequest {
    pub offer_status: String,
}

// --- Ordering responses ---

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlacedOrderLine {
    pub product_code: String,
    pub product_name: String,
    pub requested_quantity: Quantity,
    pub agreed_price_cents: i64,
    pub estimated_amount_cents: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlacedOrderResponse {
    pub order_number: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delivery_note: Option<String>,
    pub lines: Vec<PlacedOrderLine>,
    pub delivery_fee_cents: i64,
    pub estimated_total_cents: i64,
    pub maximum_total_cents: i64,
    pub order_cut_off: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CancellationResponse {
    pub order_number: String,
    pub cancellation_reason: String,
    pub charged_cents: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RefundResponse {
    pub reference: String,
    pub amount_cents: i64,
    pub cause: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub product_code: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    pub stage: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrderViewLine {
    pub product_code: String,
    pub product_name: String,
    pub requested_quantity: Quantity,
    pub agreed_price_cents: i64,
    pub estimated_amount_cents: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub picked_quantity: Option<Quantity>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub final_amount_cents: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrderViewTotals {
    pub delivery_fee_cents: i64,
    pub estimated_total_cents: i64,
    pub maximum_total_cents: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub final_total_cents: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrderViewPayment {
    pub status: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub latest_decline_reason: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub authorized_cents: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub captured_cents: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub released_cents: Option<i64>,
    pub refunded_cents: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrderViewShipment {
    pub carrier_id: String,
    pub tracking_number: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outcome: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delivered_at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failure_reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrderHistoryEntry {
    pub event: String,
    pub occurred_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrderViewResponse {
    pub order_number: String,
    pub stage: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cancellation_reason: Option<String>,
    pub delivery_date: String,
    pub delivery_address: Address,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delivery_note: Option<String>,
    pub order_cut_off: String,
    pub can_be_cancelled: bool,
    pub lines: Vec<OrderViewLine>,
    pub totals: OrderViewTotals,
    pub payment: OrderViewPayment,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shipment: Option<OrderViewShipment>,
    pub refunds: Vec<RefundResponse>,
    pub history: Vec<OrderHistoryEntry>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub latest_event_at: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProductConfirmationResponse {
    pub product_code: String,
}

// --- Billing ---

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PaymentAttemptRequest {
    pub payment_method: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AttemptStatusResponse {
    pub order_number: String,
    pub attempt_status: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub authorized_cents: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decline_reason: Option<String>,
}

// --- Shipping ---

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PickingListLine {
    pub product_code: String,
    pub product_name: String,
    pub requested_quantity: Quantity,
    pub upper_weight_limit_grams: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PickingListShipment {
    pub order_number: String,
    pub delivery_date: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delivery_note: Option<String>,
    pub lines: Vec<PickingListLine>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PickingListResponse {
    pub shipments: Vec<PickingListShipment>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PickingResultLineRequest {
    pub product_code: String,
    pub picked_quantity: Quantity,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PickingResultRequest {
    pub lines: Vec<PickingResultLineRequest>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PickingConfirmationResponse {
    pub order_number: String,
    pub shipment_stage: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DispatchRequest {
    pub tracking_number: String,
    pub handed_over_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DispatchConfirmationResponse {
    pub order_number: String,
    pub carrier_id: String,
    pub tracking_number: String,
    pub handed_over_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeliveryOutcomeRequest {
    pub outcome: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delivered_at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failure_reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeliveryConfirmationResponse {
    pub order_number: String,
    pub shipment_stage: String,
}

// --- Paginated read-query DTOs (UC-014..UC-017) ---

/// Query parameters for `GET /ordering/catalogue` (`UC-014`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct OfferedCatalogueQuery {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub q: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub selling_method: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sort: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cursor: Option<String>,
}

/// Query parameters for `GET /ordering/products` (`UC-015`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct CatalogueProductsQuery {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub q: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub offer_status: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub selling_method: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sort: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cursor: Option<String>,
}

/// Query parameters for `GET /ordering/orders` (`UC-016`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct CustomerOrdersQuery {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub q: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stage: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sort: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cursor: Option<String>,
}

/// Query parameters for `GET /shipping/shipments` (`UC-017`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct CarrierShipmentsQuery {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub q: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stage: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub delivery_date: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub sort: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub limit: Option<u32>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cursor: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OfferedProductItem {
    pub code: String,
    pub name: String,
    pub selling_method: String,
    pub price_cents: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OfferedCatalogueResponse {
    pub products: Vec<OfferedProductItem>,
    pub next_cursor: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CatalogueProductItem {
    pub code: String,
    pub name: String,
    pub selling_method: String,
    pub price_cents: i64,
    pub offer_status: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CatalogueProductListResponse {
    pub products: Vec<CatalogueProductItem>,
    pub next_cursor: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CustomerOrderSummaryItem {
    pub order_number: String,
    pub stage: String,
    pub placed_at: String,
    pub delivery_date: String,
    pub order_cut_off: String,
    pub line_count: i64,
    pub delivery_fee_cents: i64,
    pub estimated_total_cents: i64,
    pub maximum_total_cents: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub final_total_cents: Option<i64>,
    pub payment_status: String,
    pub cancellable: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CustomerOrderListResponse {
    pub orders: Vec<CustomerOrderSummaryItem>,
    pub next_cursor: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CarrierShipmentSummaryItem {
    pub order_number: String,
    pub shipment_stage: String,
    pub delivery_date: String,
    pub order_cut_off: String,
    pub delivery_address: Address,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delivery_note: Option<String>,
    pub line_count: i64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub carrier_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tracking_number: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub handed_over_at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delivered_at: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failure_reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CarrierShipmentListResponse {
    pub shipments: Vec<CarrierShipmentSummaryItem>,
    pub next_cursor: Option<String>,
}
