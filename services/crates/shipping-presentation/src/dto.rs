//! Shipping HTTP request and response DTOs matching `contracts/http/shipping.openapi.yaml`.
//! @implements UC-005, UC-006, UC-007, UC-008, UC-017

use serde::{Deserialize, Serialize};
use shipping_application::use_cases::DispatchConfirmation;
use shipping_domain::queries::{CarrierShipmentSummary, PageResult};
use shipping_domain::shipment::{PickLineInput, Quantity, Shipment};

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

// --- Requests ---

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PickingResultLineRequest {
    pub product_code: String,
    pub picked_quantity: WireQuantity,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PickingResultRequest {
    pub lines: Vec<PickingResultLineRequest>,
}

impl PickingResultRequest {
    pub fn to_domain_lines(&self) -> Vec<PickLineInput> {
        self.lines
            .iter()
            .map(|l| PickLineInput {
                product_code: l.product_code.clone(),
                picked_quantity: match &l.picked_quantity {
                    WireQuantity::Grams(GramsQty { grams }) => {
                        Quantity::Grams(i32::try_from(*grams).unwrap_or(i32::MAX))
                    }
                    WireQuantity::Pieces(PiecesQty { pieces }) => {
                        Quantity::Pieces(i32::try_from(*pieces).unwrap_or(i32::MAX))
                    }
                },
            })
            .collect()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DispatchRequest {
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

// --- Responses ---

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PickingListLineResponse {
    pub product_code: String,
    pub product_name: String,
    pub requested_quantity: WireQuantity,
    pub upper_weight_limit_grams: Option<i32>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PickingListShipmentResponse {
    pub order_number: String,
    pub delivery_date: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delivery_note: Option<String>,
    pub lines: Vec<PickingListLineResponse>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PickingListResponse {
    pub shipments: Vec<PickingListShipmentResponse>,
}

impl PickingListResponse {
    pub fn from_shipments(shipments: &[Shipment]) -> Self {
        Self {
            shipments: shipments
                .iter()
                .map(|s| PickingListShipmentResponse {
                    order_number: s.order_number.clone(),
                    delivery_date: s.delivery_date.format("%Y-%m-%d").to_string(),
                    delivery_note: s.delivery_note.clone(),
                    lines: s
                        .lines
                        .iter()
                        .map(|l| {
                            let requested_quantity = match l.requested_quantity {
                                Quantity::Grams(g) => WireQuantity::Grams(GramsQty {
                                    grams: i64::from(g),
                                }),
                                Quantity::Pieces(p) => WireQuantity::Pieces(PiecesQty {
                                    pieces: i64::from(p),
                                }),
                            };
                            PickingListLineResponse {
                                product_code: l.product_code.clone(),
                                product_name: l.product_name.clone(),
                                requested_quantity,
                                upper_weight_limit_grams: l.upper_weight_limit_grams(),
                            }
                        })
                        .collect(),
                })
                .collect(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PickingConfirmationResponse {
    pub order_number: String,
    pub shipment_stage: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DispatchConfirmationResponse {
    pub order_number: String,
    pub carrier_id: String,
    pub tracking_number: String,
    pub handed_over_at: String,
}

impl From<DispatchConfirmation> for DispatchConfirmationResponse {
    fn from(c: DispatchConfirmation) -> Self {
        Self {
            order_number: c.order_number,
            carrier_id: c.carrier_id,
            tracking_number: c.tracking_number,
            handed_over_at: clock::format_rfc3339_utc(c.handed_over_at),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DeliveryConfirmationResponse {
    pub order_number: String,
    pub shipment_stage: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShipmentAddressDto {
    pub recipient_name: String,
    pub street_and_number: String,
    pub city: String,
    pub postcode: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CarrierShipmentSummaryDto {
    pub order_number: String,
    pub shipment_stage: String,
    pub delivery_date: String,
    pub order_cut_off: String,
    pub delivery_address: ShipmentAddressDto,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delivery_note: Option<String>,
    pub line_count: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub carrier_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tracking_number: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub handed_over_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub delivered_at: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub failure_reason: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CarrierShipmentsResponse {
    pub shipments: Vec<CarrierShipmentSummaryDto>,
    pub next_cursor: Option<String>,
}

impl From<PageResult<CarrierShipmentSummary>> for CarrierShipmentsResponse {
    fn from(page: PageResult<CarrierShipmentSummary>) -> Self {
        Self {
            shipments: page
                .items
                .into_iter()
                .map(|s| CarrierShipmentSummaryDto {
                    order_number: s.order_number,
                    shipment_stage: s.shipment_stage.as_str().to_owned(),
                    delivery_date: s.delivery_date.format("%Y-%m-%d").to_string(),
                    order_cut_off: clock::format_rfc3339_utc(s.order_cut_off),
                    delivery_address: ShipmentAddressDto {
                        recipient_name: s.delivery_address.recipient_name,
                        street_and_number: s.delivery_address.street_and_number,
                        city: s.delivery_address.city,
                        postcode: s.delivery_address.postcode,
                    },
                    delivery_note: s.delivery_note,
                    line_count: s.line_count,
                    carrier_id: s.carrier_id,
                    tracking_number: s.tracking_number,
                    handed_over_at: s.handed_over_at.map(clock::format_rfc3339_utc),
                    delivered_at: s.delivered_at.map(clock::format_rfc3339_utc),
                    failure_reason: s.failure_reason.map(|fr| fr.as_str().to_owned()),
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
    fn roundtrips_shipping_http_golden_samples_losslessly() {
        let list_text =
            std::fs::read_to_string(samples_dir().join("shipping-picking-list.json")).unwrap();
        let list_expected: Value = serde_json::from_str(&list_text).unwrap();
        let list: PickingListResponse = serde_json::from_str(&list_text).unwrap();
        assert_eq!(serde_json::to_value(&list).unwrap(), list_expected);

        let list_note_text =
            std::fs::read_to_string(samples_dir().join("shipping-picking-list-with-note.json"))
                .unwrap();
        let list_note_expected: Value = serde_json::from_str(&list_note_text).unwrap();
        let list_note: PickingListResponse = serde_json::from_str(&list_note_text).unwrap();
        assert_eq!(
            list_note.shipments[0].delivery_note.as_deref(),
            Some("Leave by the back gate")
        );
        assert_eq!(
            serde_json::to_value(&list_note).unwrap(),
            list_note_expected
        );

        let pick_text =
            std::fs::read_to_string(samples_dir().join("shipping-picking-result-request.json"))
                .unwrap();
        let pick_expected: Value = serde_json::from_str(&pick_text).unwrap();
        let pick: PickingResultRequest = serde_json::from_str(&pick_text).unwrap();
        assert_eq!(serde_json::to_value(&pick).unwrap(), pick_expected);
    }
}
