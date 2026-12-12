//! Shipping HTTP refusal mappers matching `contracts/refusals.yaml`.
//! @implements UC-005, UC-006, UC-007, UC-008, UC-017, BR-GEN-003, BR-GEN-004

use axum::http::StatusCode;
use axum::response::Response;
use serde_json::{Map, Value, json};
use shipping_application::use_cases::PickFailureRefusal;
use shipping_domain::queries::CarrierShipmentsRefusal;
use shipping_domain::shipment::{
    DeliveryOutcomeRefusal, DispatchRefusal, PickRefusal, PickingProblem, PickingViolation,
};
use workflow::Failure;

pub fn map_unavailable() -> Response {
    httpkit::refusal(StatusCode::SERVICE_UNAVAILABLE, "shipping-unavailable")
}

pub fn map_pick_failure(err: Failure<PickFailureRefusal>) -> Response {
    match err {
        Failure::Unavailable(_) => map_unavailable(),
        Failure::Refusal(PickFailureRefusal::RequestConflict) => {
            httpkit::refusal(StatusCode::CONFLICT, "request-identifier-conflict")
        }
        Failure::Refusal(PickFailureRefusal::Failed(r)) => match r {
            PickRefusal::PickingResultUnreadable(problems) => {
                let encoded: Vec<Value> = problems
                    .iter()
                    .map(|p| match p {
                        PickingProblem::ProductCodeBlank { line_position } => json!({
                            "problem": "product-code-blank",
                            "line_position": line_position,
                        }),
                    })
                    .collect();
                httpkit::refusal_with_fields(
                    StatusCode::BAD_REQUEST,
                    "picking-result-unreadable",
                    vec![("problems".to_owned(), Value::Array(encoded))],
                )
            }
            PickRefusal::ShipmentNotFound => {
                httpkit::refusal(StatusCode::NOT_FOUND, "shipment-not-found")
            }
            PickRefusal::PickingConflict => {
                httpkit::refusal(StatusCode::CONFLICT, "picking-conflict")
            }
            PickRefusal::ShipmentNotAwaitingPicking(stage) => httpkit::refusal_with_fields(
                StatusCode::CONFLICT,
                "shipment-not-awaiting-picking",
                vec![("shipment_stage".to_owned(), json!(stage))],
            ),
            PickRefusal::OrderCutOffNotReached(cut_off) => httpkit::refusal_with_fields(
                StatusCode::CONFLICT,
                "order-cut-off-not-reached",
                vec![(
                    "order_cut_off".to_owned(),
                    json!(clock::format_rfc3339_utc(cut_off)),
                )],
            ),
            PickRefusal::PickingResultInvalid(violations) => {
                let encoded: Vec<Value> = violations.iter().map(encode_picking_violation).collect();
                httpkit::refusal_with_fields(
                    StatusCode::UNPROCESSABLE_ENTITY,
                    "picking-result-invalid",
                    vec![("violations".to_owned(), Value::Array(encoded))],
                )
            }
        },
    }
}

pub fn encode_picking_violation(v: &PickingViolation) -> Value {
    let mut m = Map::new();
    match v {
        PickingViolation::LineNotCovered(code) => {
            m.insert("violation".to_owned(), json!("line-not-covered"));
            m.insert("product_code".to_owned(), json!(code));
        }
        PickingViolation::LineRepeated(code) => {
            m.insert("violation".to_owned(), json!("line-repeated"));
            m.insert("product_code".to_owned(), json!(code));
        }
        PickingViolation::LineNotOnShipment(code) => {
            m.insert("violation".to_owned(), json!("line-not-on-shipment"));
            m.insert("product_code".to_owned(), json!(code));
        }
        PickingViolation::WeightOutOfBounds {
            product_code,
            upper_weight_limit_grams,
        } => {
            m.insert("violation".to_owned(), json!("weight-out-of-bounds"));
            m.insert("product_code".to_owned(), json!(product_code));
            m.insert(
                "upper_weight_limit_grams".to_owned(),
                json!(upper_weight_limit_grams),
            );
        }
        PickingViolation::WeightRequired {
            product_code,
            upper_weight_limit_grams,
        } => {
            m.insert("violation".to_owned(), json!("weight-required"));
            m.insert("product_code".to_owned(), json!(product_code));
            m.insert(
                "upper_weight_limit_grams".to_owned(),
                json!(upper_weight_limit_grams),
            );
        }
        PickingViolation::PieceCountOutOfBounds {
            product_code,
            requested_pieces,
        } => {
            m.insert("violation".to_owned(), json!("piece-count-out-of-bounds"));
            m.insert("product_code".to_owned(), json!(product_code));
            m.insert("requested_pieces".to_owned(), json!(requested_pieces));
        }
        PickingViolation::PieceCountRequired {
            product_code,
            requested_pieces,
        } => {
            m.insert("violation".to_owned(), json!("piece-count-required"));
            m.insert("product_code".to_owned(), json!(product_code));
            m.insert("requested_pieces".to_owned(), json!(requested_pieces));
        }
    }
    Value::Object(m)
}

pub fn map_dispatch_failure(err: Failure<DispatchRefusal>) -> Response {
    match err {
        Failure::Unavailable(_) => map_unavailable(),
        Failure::Refusal(r) => match r {
            DispatchRefusal::TrackingNumberMalformed => httpkit::refusal(
                StatusCode::UNPROCESSABLE_ENTITY,
                "tracking-number-malformed",
            ),
            DispatchRefusal::ShipmentNotFound => {
                httpkit::refusal(StatusCode::NOT_FOUND, "shipment-not-found")
            }
            DispatchRefusal::DispatchConflict => {
                httpkit::refusal(StatusCode::CONFLICT, "dispatch-conflict")
            }
            DispatchRefusal::ShipmentCancelled => {
                httpkit::refusal(StatusCode::CONFLICT, "shipment-cancelled")
            }
            DispatchRefusal::ShipmentNotPicked(stage) => httpkit::refusal_with_fields(
                StatusCode::CONFLICT,
                "shipment-not-picked",
                vec![("shipment_stage".to_owned(), json!(stage))],
            ),
            DispatchRefusal::HandoverTimestampOutOfBounds { earliest, latest } => {
                httpkit::refusal_with_fields(
                    StatusCode::UNPROCESSABLE_ENTITY,
                    "handover-timestamp-out-of-bounds",
                    vec![
                        (
                            "earliest".to_owned(),
                            json!(clock::format_rfc3339_utc(earliest)),
                        ),
                        (
                            "latest".to_owned(),
                            json!(clock::format_rfc3339_utc(latest)),
                        ),
                    ],
                )
            }
            DispatchRefusal::TrackingNumberTaken => {
                httpkit::refusal(StatusCode::CONFLICT, "tracking-number-taken")
            }
        },
    }
}

pub fn map_delivery_outcome_failure(err: Failure<DeliveryOutcomeRefusal>) -> Response {
    match err {
        Failure::Unavailable(_) => map_unavailable(),
        Failure::Refusal(r) => match r {
            DeliveryOutcomeRefusal::DeliveryOutcomeUnknown => {
                httpkit::refusal(StatusCode::UNPROCESSABLE_ENTITY, "delivery-outcome-unknown")
            }
            DeliveryOutcomeRefusal::DeliveryTimestampMissing => httpkit::refusal(
                StatusCode::UNPROCESSABLE_ENTITY,
                "delivery-timestamp-missing",
            ),
            DeliveryOutcomeRefusal::FailureReasonUnknown => {
                httpkit::refusal(StatusCode::UNPROCESSABLE_ENTITY, "failure-reason-unknown")
            }
            DeliveryOutcomeRefusal::ShipmentNotFound => {
                httpkit::refusal(StatusCode::NOT_FOUND, "shipment-not-found")
            }
            DeliveryOutcomeRefusal::NotTheDispatchingCarrier => {
                httpkit::refusal(StatusCode::FORBIDDEN, "not-the-dispatching-carrier")
            }
            DeliveryOutcomeRefusal::DeliveryOutcomeConflict => {
                httpkit::refusal(StatusCode::CONFLICT, "delivery-outcome-conflict")
            }
            DeliveryOutcomeRefusal::ShipmentNotDispatched(stage) => httpkit::refusal_with_fields(
                StatusCode::CONFLICT,
                "shipment-not-dispatched",
                vec![("shipment_stage".to_owned(), json!(stage))],
            ),
            DeliveryOutcomeRefusal::DeliveryTimestampOutOfBounds { earliest, latest } => {
                httpkit::refusal_with_fields(
                    StatusCode::UNPROCESSABLE_ENTITY,
                    "delivery-timestamp-out-of-bounds",
                    vec![
                        (
                            "earliest".to_owned(),
                            json!(clock::format_rfc3339_utc(earliest)),
                        ),
                        (
                            "latest".to_owned(),
                            json!(clock::format_rfc3339_utc(latest)),
                        ),
                    ],
                )
            }
        },
    }
}

pub fn map_carrier_shipments_failure(err: Failure<CarrierShipmentsRefusal>) -> Response {
    match err {
        Failure::Unavailable(_) => map_unavailable(),
        Failure::Refusal(r) => match r {
            CarrierShipmentsRefusal::PageLimitOutOfBounds => {
                httpkit::refusal(StatusCode::UNPROCESSABLE_ENTITY, "page-limit-out-of-bounds")
            }
            CarrierShipmentsRefusal::ShipmentStageUnknown => {
                httpkit::refusal(StatusCode::UNPROCESSABLE_ENTITY, "shipment-stage-unknown")
            }
            CarrierShipmentsRefusal::DeliveryDateInvalid => {
                httpkit::refusal(StatusCode::UNPROCESSABLE_ENTITY, "delivery-date-invalid")
            }
            CarrierShipmentsRefusal::SortOrderUnknown => {
                httpkit::refusal(StatusCode::UNPROCESSABLE_ENTITY, "sort-order-unknown")
            }
            CarrierShipmentsRefusal::CursorInvalid => {
                httpkit::refusal(StatusCode::UNPROCESSABLE_ENTITY, "cursor-invalid")
            }
        },
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use axum::body::to_bytes;

    use super::*;

    fn samples_dir() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../contracts/samples/http")
    }

    async fn response_json(resp: Response) -> (StatusCode, Value) {
        let status = resp.status();
        let bytes = to_bytes(resp.into_body(), 64 * 1024).await.unwrap();
        let val: Value = serde_json::from_slice(&bytes).unwrap();
        (status, val)
    }

    #[tokio::test]
    async fn matches_shipping_refusal_golden_samples() {
        let cases: Vec<(&str, StatusCode, Response)> = vec![
            (
                "refusal-picking-result-invalid.json",
                StatusCode::UNPROCESSABLE_ENTITY,
                map_pick_failure(Failure::Refusal(PickFailureRefusal::Failed(
                    PickRefusal::PickingResultInvalid(vec![PickingViolation::WeightOutOfBounds {
                        product_code: "PEAR-CONF".to_owned(),
                        upper_weight_limit_grams: 550,
                    }]),
                ))),
            ),
            (
                "refusal-picking-result-unreadable.json",
                StatusCode::BAD_REQUEST,
                map_pick_failure(Failure::Refusal(PickFailureRefusal::Failed(
                    PickRefusal::PickingResultUnreadable(vec![PickingProblem::ProductCodeBlank {
                        line_position: 2,
                    }]),
                ))),
            ),
        ];

        for (file, expected_status, resp) in cases {
            let expected: Value =
                serde_json::from_str(&std::fs::read_to_string(samples_dir().join(file)).unwrap())
                    .unwrap();
            let (status, body) = response_json(resp).await;
            assert_eq!(status, expected_status, "status mismatch on {file}");
            assert_eq!(body, expected, "body mismatch on {file}");
        }
    }
}
