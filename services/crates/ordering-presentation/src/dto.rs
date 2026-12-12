//! Ordering HTTP request and response DTOs matching `contracts/http/ordering.openapi.yaml`.
//! @implements UC-001, UC-003, UC-009, UC-010, UC-011, UC-012, UC-013, UC-014, UC-015, UC-016

use chrono::{DateTime, NaiveDate, Utc};
use ordering_domain::order::{Order, OrderLineInput, OrderStage};
use ordering_domain::queries::{
    CatalogueProductView, OfferedProductView, OrderSummary, PageResult,
};
use ordering_domain::types::{
    CancellationReason, DeliveryAddress, PickedQuantity, RefundCause, RefundRecord, RefundStage,
    RequestedQuantity,
};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum WireQuantity {
    Grams(GramsQty),
    Pieces(PiecesQty),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GramsQty {
    pub grams: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PiecesQty {
    pub pieces: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AddressDto {
    pub recipient_name: String,
    pub street_and_number: String,
    pub city: String,
    pub postcode: String,
}

impl From<AddressDto> for DeliveryAddress {
    fn from(a: AddressDto) -> Self {
        Self {
            recipient_name: a.recipient_name,
            street_and_number: a.street_and_number,
            city: a.city,
            postcode: a.postcode,
        }
    }
}

impl From<&DeliveryAddress> for AddressDto {
    fn from(a: &DeliveryAddress) -> Self {
        Self {
            recipient_name: a.recipient_name.clone(),
            street_and_number: a.street_and_number.clone(),
            city: a.city.clone(),
            postcode: a.postcode.clone(),
        }
    }
}

// --- Requests ---

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlaceOrderLineRequest {
    pub product_code: String,
    pub requested_quantity: WireQuantity,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlaceOrderRequest {
    pub delivery_date: String,
    pub delivery_address: AddressDto,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delivery_note: Option<String>,
    pub lines: Vec<PlaceOrderLineRequest>,
}

impl PlaceOrderRequest {
    pub fn parse_delivery_date(&self) -> Option<NaiveDate> {
        // Strict YYYY-MM-DD syntax check
        if self.delivery_date.len() != 10
            || !self
                .delivery_date
                .bytes()
                .enumerate()
                .all(|(i, b)| match i {
                    4 | 7 => b == b'-',
                    _ => b.is_ascii_digit(),
                })
        {
            return None;
        }
        NaiveDate::parse_from_str(&self.delivery_date, "%Y-%m-%d").ok()
    }

    pub fn to_domain_lines(&self) -> Vec<OrderLineInput> {
        let mut out = Vec::with_capacity(self.lines.len());
        for l in &self.lines {
            let qty = match &l.requested_quantity {
                WireQuantity::Grams(GramsQty { grams }) => {
                    RequestedQuantity::Grams(i32::try_from(*grams).unwrap_or(i32::MAX))
                }
                WireQuantity::Pieces(PiecesQty { pieces }) => {
                    RequestedQuantity::Pieces(i32::try_from(*pieces).unwrap_or(i32::MAX))
                }
            };
            out.push(OrderLineInput {
                product_code: l.product_code.clone(),
                requested_quantity: qty,
            });
        }
        out
    }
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

// --- Responses ---

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlacedOrderLineResponse {
    pub product_code: String,
    pub product_name: String,
    pub requested_quantity: WireQuantity,
    pub agreed_price_cents: i64,
    pub estimated_amount_cents: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlacedOrderResponse {
    pub order_number: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delivery_note: Option<String>,
    pub lines: Vec<PlacedOrderLineResponse>,
    pub delivery_fee_cents: i64,
    pub estimated_total_cents: i64,
    pub maximum_total_cents: i64,
    pub order_cut_off: String,
}

impl From<&Order> for PlacedOrderResponse {
    fn from(o: &Order) -> Self {
        Self {
            order_number: o.order_number.clone(),
            delivery_note: o.delivery_note.clone(),
            lines: o
                .lines
                .iter()
                .map(|l| PlacedOrderLineResponse {
                    product_code: l.product_code.clone(),
                    product_name: l.product_name.clone(),
                    requested_quantity: match l.requested_quantity {
                        RequestedQuantity::Grams(g) => WireQuantity::Grams(GramsQty {
                            grams: i64::from(g),
                        }),
                        RequestedQuantity::Pieces(p) => WireQuantity::Pieces(PiecesQty {
                            pieces: i64::from(p),
                        }),
                    },
                    agreed_price_cents: l.agreed_price_cents,
                    estimated_amount_cents: l.estimated_amount_cents,
                })
                .collect(),
            delivery_fee_cents: o.delivery_fee_cents,
            estimated_total_cents: o.estimated_total_cents,
            maximum_total_cents: o.maximum_total_cents,
            order_cut_off: clock::format_rfc3339_utc(o.order_cut_off),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CancellationResponse {
    pub order_number: String,
    pub cancellation_reason: String,
    pub charged_cents: i64,
}

impl CancellationResponse {
    pub fn new(order_number: String, reason: CancellationReason) -> Self {
        Self {
            order_number,
            cancellation_reason: reason.as_str().to_owned(),
            charged_cents: 0,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RefundResponse {
    pub reference: String,
    pub amount_cents: i64,
    pub cause: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub product_code: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    pub stage: String,
}

impl From<&RefundRecord> for RefundResponse {
    fn from(r: &RefundRecord) -> Self {
        let (cause, product_code, reason) = match &r.cause {
            RefundCause::DeliveryRefund => ("delivery-refund".to_owned(), None, None),
            RefundCause::LineRefund {
                product_code,
                reason,
            } => (
                "line-refund".to_owned(),
                Some(product_code.clone()),
                Some(reason.as_str().to_owned()),
            ),
        };
        let stage = match r.stage {
            RefundStage::Granted => "granted",
            RefundStage::Paid(_) => "paid",
        };
        Self {
            reference: r.reference.clone(),
            amount_cents: r.amount_cents,
            cause,
            product_code,
            reason,
            stage: stage.to_owned(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProductConfirmationResponse {
    pub product_code: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrderViewLineResponse {
    pub product_code: String,
    pub product_name: String,
    pub requested_quantity: WireQuantity,
    pub agreed_price_cents: i64,
    pub estimated_amount_cents: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub picked_quantity: Option<WireQuantity>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub final_amount_cents: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrderViewTotalsResponse {
    pub delivery_fee_cents: i64,
    pub estimated_total_cents: i64,
    pub maximum_total_cents: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub final_total_cents: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrderViewPaymentResponse {
    pub status: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub latest_decline_reason: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub authorized_cents: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub captured_cents: Option<i64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub released_cents: Option<i64>,
    pub refunded_cents: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrderViewShipmentResponse {
    pub carrier_id: String,
    pub tracking_number: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub outcome: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub delivered_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub failure_reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HistoryEntryResponse {
    pub event: String,
    pub occurred_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrderViewResponse {
    pub order_number: String,
    pub stage: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cancellation_reason: Option<String>,
    pub delivery_date: String,
    pub delivery_address: AddressDto,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delivery_note: Option<String>,
    pub order_cut_off: String,
    pub can_be_cancelled: bool,
    pub lines: Vec<OrderViewLineResponse>,
    pub totals: OrderViewTotalsResponse,
    pub payment: OrderViewPaymentResponse,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shipment: Option<OrderViewShipmentResponse>,
    pub refunds: Vec<RefundResponse>,
    pub history: Vec<HistoryEntryResponse>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub latest_event_at: Option<String>,
}

impl OrderViewResponse {
    pub fn from_order(order: &Order, now: DateTime<Utc>) -> Self {
        let cancellation_reason = match &order.stage {
            OrderStage::Cancelled { reason, .. } => Some(reason.as_str().to_owned()),
            _ => None,
        };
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
            _ => None,
        };
        let shipment = match &order.stage {
            OrderStage::Dispatched {
                carrier_id,
                tracking_number,
                ..
            } => Some(OrderViewShipmentResponse {
                carrier_id: carrier_id.clone(),
                tracking_number: tracking_number.clone(),
                outcome: None,
                delivered_at: None,
                failure_reason: None,
            }),
            OrderStage::Delivered {
                carrier_id,
                tracking_number,
                delivered_at,
                ..
            } => Some(OrderViewShipmentResponse {
                carrier_id: carrier_id.clone(),
                tracking_number: tracking_number.clone(),
                outcome: Some("delivered".to_owned()),
                delivered_at: Some(clock::format_rfc3339_utc(*delivered_at)),
                failure_reason: None,
            }),
            OrderStage::Undelivered {
                carrier_id,
                tracking_number,
                failure_reason,
                ..
            } => Some(OrderViewShipmentResponse {
                carrier_id: carrier_id.clone(),
                tracking_number: tracking_number.clone(),
                outcome: Some("failed".to_owned()),
                delivered_at: None,
                failure_reason: Some(failure_reason.as_str().to_owned()),
            }),
            _ => None,
        };

        let mut sorted_history = order.history.clone();
        sorted_history.sort_by_key(|h| h.occurred_at);

        Self {
            order_number: order.order_number.clone(),
            stage: order.stage.as_str().to_owned(),
            cancellation_reason,
            delivery_date: order.delivery_date.format("%Y-%m-%d").to_string(),
            delivery_address: AddressDto::from(&order.delivery_address),
            delivery_note: order.delivery_note.clone(),
            order_cut_off: clock::format_rfc3339_utc(order.order_cut_off),
            can_be_cancelled: order.can_be_cancelled(now),
            lines: order
                .lines
                .iter()
                .map(|l| OrderViewLineResponse {
                    product_code: l.product_code.clone(),
                    product_name: l.product_name.clone(),
                    requested_quantity: match l.requested_quantity {
                        RequestedQuantity::Grams(g) => WireQuantity::Grams(GramsQty {
                            grams: i64::from(g),
                        }),
                        RequestedQuantity::Pieces(p) => WireQuantity::Pieces(PiecesQty {
                            pieces: i64::from(p),
                        }),
                    },
                    agreed_price_cents: l.agreed_price_cents,
                    estimated_amount_cents: l.estimated_amount_cents,
                    picked_quantity: l.picked_quantity.map(|pq| match pq {
                        PickedQuantity::Grams(g) => WireQuantity::Grams(GramsQty { grams: g }),
                        PickedQuantity::Pieces(p) => WireQuantity::Pieces(PiecesQty { pieces: p }),
                    }),
                    final_amount_cents: l.final_amount_cents,
                })
                .collect(),
            totals: OrderViewTotalsResponse {
                delivery_fee_cents: order.delivery_fee_cents,
                estimated_total_cents: order.estimated_total_cents,
                maximum_total_cents: order.maximum_total_cents,
                final_total_cents,
            },
            payment: OrderViewPaymentResponse {
                status: order.payment.status.as_str().to_owned(),
                latest_decline_reason: order.payment.latest_decline_reason.clone(),
                authorized_cents: order.payment.authorized_cents,
                captured_cents: order.payment.captured_cents,
                released_cents: order.payment.released_cents,
                refunded_cents: order.refunded_cents(),
            },
            shipment,
            refunds: order.refunds.iter().map(RefundResponse::from).collect(),
            history: sorted_history
                .iter()
                .map(|h| HistoryEntryResponse {
                    event: h.event.clone(),
                    occurred_at: clock::format_rfc3339_utc(h.occurred_at),
                })
                .collect(),
            latest_event_at: order.latest_event_at().map(clock::format_rfc3339_utc),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OfferedProductDto {
    pub code: String,
    pub name: String,
    pub selling_method: String,
    pub price_cents: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OfferedCatalogueResponse {
    pub products: Vec<OfferedProductDto>,
    pub next_cursor: Option<String>,
}

impl From<PageResult<OfferedProductView>> for OfferedCatalogueResponse {
    fn from(page: PageResult<OfferedProductView>) -> Self {
        Self {
            products: page
                .items
                .into_iter()
                .map(|p| OfferedProductDto {
                    code: p.code,
                    name: p.name,
                    selling_method: p.selling_method.as_str().to_owned(),
                    price_cents: p.price_cents,
                })
                .collect(),
            next_cursor: page.next_cursor,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CatalogueProductDto {
    pub code: String,
    pub name: String,
    pub selling_method: String,
    pub price_cents: i64,
    pub offer_status: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CatalogueProductsResponse {
    pub products: Vec<CatalogueProductDto>,
    pub next_cursor: Option<String>,
}

impl From<PageResult<CatalogueProductView>> for CatalogueProductsResponse {
    fn from(page: PageResult<CatalogueProductView>) -> Self {
        Self {
            products: page
                .items
                .into_iter()
                .map(|p| CatalogueProductDto {
                    code: p.code,
                    name: p.name,
                    selling_method: p.selling_method.as_str().to_owned(),
                    price_cents: p.price_cents,
                    offer_status: p.offer_status.as_str().to_owned(),
                })
                .collect(),
            next_cursor: page.next_cursor,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrderSummaryDto {
    pub order_number: String,
    pub stage: String,
    pub placed_at: String,
    pub delivery_date: String,
    pub order_cut_off: String,
    pub line_count: usize,
    pub delivery_fee_cents: i64,
    pub estimated_total_cents: i64,
    pub maximum_total_cents: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub final_total_cents: Option<i64>,
    pub payment_status: String,
    pub cancellable: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CustomerOrdersResponse {
    pub orders: Vec<OrderSummaryDto>,
    pub next_cursor: Option<String>,
}

impl From<PageResult<OrderSummary>> for CustomerOrdersResponse {
    fn from(page: PageResult<OrderSummary>) -> Self {
        Self {
            orders: page
                .items
                .into_iter()
                .map(|o| OrderSummaryDto {
                    order_number: o.order_number,
                    stage: o.stage.as_str().to_owned(),
                    placed_at: clock::format_rfc3339_utc(o.placed_at),
                    delivery_date: o.delivery_date.format("%Y-%m-%d").to_string(),
                    order_cut_off: clock::format_rfc3339_utc(o.order_cut_off),
                    line_count: o.line_count,
                    delivery_fee_cents: o.delivery_fee_cents,
                    estimated_total_cents: o.estimated_total_cents,
                    maximum_total_cents: o.maximum_total_cents,
                    final_total_cents: o.final_total_cents,
                    payment_status: o.payment_status.as_str().to_owned(),
                    cancellable: o.cancellable,
                })
                .collect(),
            next_cursor: page.next_cursor,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use serde_json::Value;

    use super::*;

    fn samples_dir() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../contracts/samples/http")
    }

    #[test]
    fn roundtrips_ordering_http_golden_samples_losslessly() {
        let req_text =
            std::fs::read_to_string(samples_dir().join("ordering-place-order-request.json"))
                .unwrap();
        let req_expected: Value = serde_json::from_str(&req_text).unwrap();
        let req: PlaceOrderRequest = serde_json::from_str(&req_text).unwrap();
        assert_eq!(req.delivery_note, None);
        assert_eq!(serde_json::to_value(&req).unwrap(), req_expected);

        let req_note_text = std::fs::read_to_string(
            samples_dir().join("ordering-place-order-request-with-note.json"),
        )
        .unwrap();
        let req_note_expected: Value = serde_json::from_str(&req_note_text).unwrap();
        let req_note: PlaceOrderRequest = serde_json::from_str(&req_note_text).unwrap();
        assert_eq!(
            req_note.delivery_note.as_deref(),
            Some("Leave by the back gate")
        );
        assert_eq!(serde_json::to_value(&req_note).unwrap(), req_note_expected);

        // Explicit `"delivery_note": null` MUST decode identically to omitted AND produce the exact same fingerprint!
        let req_null_text = std::fs::read_to_string(
            samples_dir().join("ordering-place-order-request-null-note.json"),
        )
        .unwrap();
        let req_null: PlaceOrderRequest = serde_json::from_str(&req_null_text).unwrap();
        assert_eq!(req_null, req);
        assert_eq!(req_null.delivery_note, None);
        let dd = req.parse_delivery_date().unwrap();
        let addr_absent: DeliveryAddress = req.delivery_address.clone().into();
        let addr_null: DeliveryAddress = req_null.delivery_address.clone().into();
        let addr_note: DeliveryAddress = req_note.delivery_address.clone().into();
        let fp_absent = ordering_application::fingerprints::place_order(
            dd,
            &addr_absent,
            req.delivery_note.as_deref(),
            &req.to_domain_lines(),
        );
        let fp_null = ordering_application::fingerprints::place_order(
            dd,
            &addr_null,
            req_null.delivery_note.as_deref(),
            &req_null.to_domain_lines(),
        );
        let fp_note = ordering_application::fingerprints::place_order(
            dd,
            &addr_note,
            req_note.delivery_note.as_deref(),
            &req_note.to_domain_lines(),
        );
        const PHASE_6_SKILLS_FINGERPRINT: &str =
            "4804e1177478fe7de2931b771e8d1ebeb6d54fa89d0fdf6afb8afca945018503";
        assert_eq!(
            fp_absent, PHASE_6_SKILLS_FINGERPRINT,
            "omitted delivery_note must match literal phase/6-skills fingerprint"
        );
        assert_eq!(
            fp_null, PHASE_6_SKILLS_FINGERPRINT,
            "explicit null delivery_note must yield the exact same literal phase/6-skills fingerprint as omitted"
        );
        assert_ne!(
            fp_note, fp_absent,
            "present delivery_note must change the idempotence fingerprint"
        );

        let placed_text =
            std::fs::read_to_string(samples_dir().join("ordering-placed-order-response.json"))
                .unwrap();
        let placed_expected: Value = serde_json::from_str(&placed_text).unwrap();
        let placed: PlacedOrderResponse = serde_json::from_str(&placed_text).unwrap();
        assert_eq!(serde_json::to_value(&placed).unwrap(), placed_expected);

        let placed_note_text = std::fs::read_to_string(
            samples_dir().join("ordering-placed-order-response-with-note.json"),
        )
        .unwrap();
        let placed_note_expected: Value = serde_json::from_str(&placed_note_text).unwrap();
        let placed_note: PlacedOrderResponse = serde_json::from_str(&placed_note_text).unwrap();
        assert_eq!(
            serde_json::to_value(&placed_note).unwrap(),
            placed_note_expected
        );

        let view_text =
            std::fs::read_to_string(samples_dir().join("ordering-order-view-delivered.json"))
                .unwrap();
        let view_expected: Value = serde_json::from_str(&view_text).unwrap();
        let view: OrderViewResponse = serde_json::from_str(&view_text).unwrap();
        assert_eq!(serde_json::to_value(&view).unwrap(), view_expected);

        let view_note_text =
            std::fs::read_to_string(samples_dir().join("ordering-order-view-with-note.json"))
                .unwrap();
        let view_note_expected: Value = serde_json::from_str(&view_note_text).unwrap();
        let view_note: OrderViewResponse = serde_json::from_str(&view_note_text).unwrap();
        assert_eq!(
            serde_json::to_value(&view_note).unwrap(),
            view_note_expected
        );
    }
}
