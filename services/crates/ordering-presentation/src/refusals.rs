//! Ordering HTTP refusal mappers matching `contracts/refusals.yaml`.
//! @implements UC-001, UC-003, UC-009, UC-010, UC-011, UC-012, UC-013, UC-014, UC-015, UC-016, BR-GEN-003, BR-GEN-004

use axum::http::StatusCode;
use axum::response::Response;
use ordering_application::use_cases::{
    CancelFailureRefusal, CatalogueFailureRefusal, LineRefundFailureRefusal, PlaceFailureRefusal,
    TrackRefusal,
};
use ordering_domain::catalogue::CatalogueRefusal;
use ordering_domain::order::{
    CancelRefusal, LineRefundRefusal, PlacementRefusal, PlacementViolation,
};
use ordering_domain::queries::{
    CatalogueProductsRefusal, CustomerOrdersRefusal, OfferedCatalogueRefusal,
};
use serde_json::{Map, Value, json};
use workflow::Failure;

pub fn map_place_failure(err: Failure<PlaceFailureRefusal>) -> Response {
    match err {
        Failure::Unavailable(_) => {
            httpkit::refusal(StatusCode::SERVICE_UNAVAILABLE, "ordering-unavailable")
        }
        Failure::Refusal(PlaceFailureRefusal::RequestConflict) => {
            httpkit::refusal(StatusCode::CONFLICT, "request-identifier-conflict")
        }
        Failure::Refusal(PlaceFailureRefusal::Invalid(
            PlacementRefusal::BelowMinimumOrderValue {
                estimated_merchandise_total_cents,
                minimum_cents,
            },
        )) => httpkit::refusal_with_fields(
            StatusCode::UNPROCESSABLE_ENTITY,
            "below-minimum-order-value",
            vec![
                (
                    "estimated_merchandise_total_cents".to_owned(),
                    json!(estimated_merchandise_total_cents),
                ),
                ("minimum_cents".to_owned(), json!(minimum_cents)),
            ],
        ),
        Failure::Refusal(PlaceFailureRefusal::Invalid(PlacementRefusal::OrderRequestInvalid(
            violations,
        ))) => {
            let encoded: Vec<Value> = violations.iter().map(encode_placement_violation).collect();
            httpkit::refusal_with_fields(
                StatusCode::UNPROCESSABLE_ENTITY,
                "order-request-invalid",
                vec![("violations".to_owned(), Value::Array(encoded))],
            )
        }
    }
}

pub fn encode_placement_violation(v: &PlacementViolation) -> Value {
    let mut m = Map::new();
    match v {
        PlacementViolation::NoOrderLine => {
            m.insert("violation".to_owned(), json!("no-order-line"));
        }
        PlacementViolation::ProductRepeated(code) => {
            m.insert("violation".to_owned(), json!("product-repeated"));
            m.insert("product_code".to_owned(), json!(code));
        }
        PlacementViolation::ProductNotOnOffer(code) => {
            m.insert("violation".to_owned(), json!("product-not-on-offer"));
            m.insert("product_code".to_owned(), json!(code));
        }
        PlacementViolation::WeightOutOfBounds(code) => {
            m.insert("violation".to_owned(), json!("weight-out-of-bounds"));
            m.insert("product_code".to_owned(), json!(code));
        }
        PlacementViolation::PieceCountOutOfBounds(code) => {
            m.insert("violation".to_owned(), json!("piece-count-out-of-bounds"));
            m.insert("product_code".to_owned(), json!(code));
        }
        PlacementViolation::MeasureMismatch {
            product_code,
            selling_method,
        } => {
            m.insert("violation".to_owned(), json!("measure-mismatch"));
            m.insert("product_code".to_owned(), json!(product_code));
            m.insert("selling_method".to_owned(), json!(selling_method.as_str()));
        }
        PlacementViolation::AddressFieldBlank(field) => {
            m.insert("violation".to_owned(), json!("address-field-blank"));
            m.insert("field".to_owned(), json!(field));
        }
        PlacementViolation::DeliveryNoteInvalid => {
            m.insert("violation".to_owned(), json!("delivery-note-invalid"));
            m.insert("field".to_owned(), json!("delivery_note"));
        }
        PlacementViolation::OrderCutOffReached(cut_off) => {
            m.insert("violation".to_owned(), json!("order-cut-off-reached"));
            m.insert(
                "order_cut_off".to_owned(),
                json!(clock::format_rfc3339_utc(*cut_off)),
            );
        }
    }
    Value::Object(m)
}

pub fn map_track_failure(err: Failure<TrackRefusal>) -> Response {
    match err {
        Failure::Unavailable(_) => {
            httpkit::refusal(StatusCode::SERVICE_UNAVAILABLE, "ordering-unavailable")
        }
        Failure::Refusal(TrackRefusal::OrderNotFound) => {
            httpkit::refusal(StatusCode::NOT_FOUND, "order-not-found")
        }
    }
}

pub fn map_cancel_failure(err: Failure<CancelFailureRefusal>) -> Response {
    match err {
        Failure::Unavailable(_) => {
            httpkit::refusal(StatusCode::SERVICE_UNAVAILABLE, "ordering-unavailable")
        }
        Failure::Refusal(CancelFailureRefusal::RequestConflict) => {
            httpkit::refusal(StatusCode::CONFLICT, "request-identifier-conflict")
        }
        Failure::Refusal(CancelFailureRefusal::Failed(CancelRefusal::OrderNotFound)) => {
            httpkit::refusal(StatusCode::NOT_FOUND, "order-not-found")
        }
        Failure::Refusal(CancelFailureRefusal::Failed(CancelRefusal::OrderStageTooLate(stage))) => {
            httpkit::refusal_with_fields(
                StatusCode::CONFLICT,
                "order-stage-too-late",
                vec![("order_stage".to_owned(), json!(stage))],
            )
        }
        Failure::Refusal(CancelFailureRefusal::Failed(CancelRefusal::OrderCutOffReached(
            cut_off,
        ))) => httpkit::refusal_with_fields(
            StatusCode::CONFLICT,
            "order-cut-off-reached",
            vec![(
                "order_cut_off".to_owned(),
                json!(clock::format_rfc3339_utc(cut_off)),
            )],
        ),
    }
}

pub fn map_line_refund_failure(err: Failure<LineRefundFailureRefusal>) -> Response {
    match err {
        Failure::Unavailable(_) => {
            httpkit::refusal(StatusCode::SERVICE_UNAVAILABLE, "ordering-unavailable")
        }
        Failure::Refusal(LineRefundFailureRefusal::RequestConflict) => {
            httpkit::refusal(StatusCode::CONFLICT, "request-identifier-conflict")
        }
        Failure::Refusal(LineRefundFailureRefusal::Failed(r)) => match r {
            LineRefundRefusal::RefundReasonUnknown => {
                httpkit::refusal(StatusCode::UNPROCESSABLE_ENTITY, "refund-reason-unknown")
            }
            LineRefundRefusal::OrderNotFound => {
                httpkit::refusal(StatusCode::NOT_FOUND, "order-not-found")
            }
            LineRefundRefusal::OrderNotDelivered(stage) => httpkit::refusal_with_fields(
                StatusCode::CONFLICT,
                "order-not-delivered",
                vec![("order_stage".to_owned(), json!(stage))],
            ),
            LineRefundRefusal::OutsideRefundWindow { from, to } => httpkit::refusal_with_fields(
                StatusCode::CONFLICT,
                "outside-refund-window",
                vec![(
                    "window".to_owned(),
                    json!({
                        "from": clock::format_rfc3339_utc(from),
                        "to": clock::format_rfc3339_utc(to),
                    }),
                )],
            ),
            LineRefundRefusal::ProductNotOnOrder => {
                httpkit::refusal(StatusCode::UNPROCESSABLE_ENTITY, "product-not-on-order")
            }
            LineRefundRefusal::NothingCharged => {
                httpkit::refusal(StatusCode::CONFLICT, "nothing-charged")
            }
            LineRefundRefusal::LineAlreadyRefunded => {
                httpkit::refusal(StatusCode::CONFLICT, "line-already-refunded")
            }
        },
    }
}

pub fn map_catalogue_failure(err: Failure<CatalogueFailureRefusal>) -> Response {
    match err {
        Failure::Unavailable(_) => {
            httpkit::refusal(StatusCode::SERVICE_UNAVAILABLE, "ordering-unavailable")
        }
        Failure::Refusal(CatalogueFailureRefusal::RequestConflict) => {
            httpkit::refusal(StatusCode::CONFLICT, "request-identifier-conflict")
        }
        Failure::Refusal(CatalogueFailureRefusal::Failed(r)) => match r {
            CatalogueRefusal::ProductCodeBlank => {
                httpkit::refusal(StatusCode::UNPROCESSABLE_ENTITY, "product-code-blank")
            }
            CatalogueRefusal::ProductNameBlank => {
                httpkit::refusal(StatusCode::UNPROCESSABLE_ENTITY, "product-name-blank")
            }
            CatalogueRefusal::SellingMethodUnknown => {
                httpkit::refusal(StatusCode::UNPROCESSABLE_ENTITY, "selling-method-unknown")
            }
            CatalogueRefusal::ProductPriceBelowOneCent => httpkit::refusal(
                StatusCode::UNPROCESSABLE_ENTITY,
                "product-price-below-one-cent",
            ),
            CatalogueRefusal::OfferStatusUnknown => {
                httpkit::refusal(StatusCode::UNPROCESSABLE_ENTITY, "offer-status-unknown")
            }
            CatalogueRefusal::ProductCodeTaken => {
                httpkit::refusal(StatusCode::CONFLICT, "product-code-taken")
            }
            CatalogueRefusal::ProductNotFound => {
                httpkit::refusal(StatusCode::NOT_FOUND, "product-not-found")
            }
        },
    }
}

pub fn map_offered_catalogue_failure(err: Failure<OfferedCatalogueRefusal>) -> Response {
    match err {
        Failure::Unavailable(_) => {
            httpkit::refusal(StatusCode::SERVICE_UNAVAILABLE, "ordering-unavailable")
        }
        Failure::Refusal(r) => match r {
            OfferedCatalogueRefusal::PageLimitOutOfBounds => {
                httpkit::refusal(StatusCode::UNPROCESSABLE_ENTITY, "page-limit-out-of-bounds")
            }
            OfferedCatalogueRefusal::SellingMethodUnknown => {
                httpkit::refusal(StatusCode::UNPROCESSABLE_ENTITY, "selling-method-unknown")
            }
            OfferedCatalogueRefusal::SortOrderUnknown => {
                httpkit::refusal(StatusCode::UNPROCESSABLE_ENTITY, "sort-order-unknown")
            }
            OfferedCatalogueRefusal::CursorInvalid => {
                httpkit::refusal(StatusCode::UNPROCESSABLE_ENTITY, "cursor-invalid")
            }
        },
    }
}

pub fn map_catalogue_products_failure(err: Failure<CatalogueProductsRefusal>) -> Response {
    match err {
        Failure::Unavailable(_) => {
            httpkit::refusal(StatusCode::SERVICE_UNAVAILABLE, "ordering-unavailable")
        }
        Failure::Refusal(r) => match r {
            CatalogueProductsRefusal::PageLimitOutOfBounds => {
                httpkit::refusal(StatusCode::UNPROCESSABLE_ENTITY, "page-limit-out-of-bounds")
            }
            CatalogueProductsRefusal::OfferStatusUnknown => {
                httpkit::refusal(StatusCode::UNPROCESSABLE_ENTITY, "offer-status-unknown")
            }
            CatalogueProductsRefusal::SellingMethodUnknown => {
                httpkit::refusal(StatusCode::UNPROCESSABLE_ENTITY, "selling-method-unknown")
            }
            CatalogueProductsRefusal::SortOrderUnknown => {
                httpkit::refusal(StatusCode::UNPROCESSABLE_ENTITY, "sort-order-unknown")
            }
            CatalogueProductsRefusal::CursorInvalid => {
                httpkit::refusal(StatusCode::UNPROCESSABLE_ENTITY, "cursor-invalid")
            }
        },
    }
}

pub fn map_customer_orders_failure(err: Failure<CustomerOrdersRefusal>) -> Response {
    match err {
        Failure::Unavailable(_) => {
            httpkit::refusal(StatusCode::SERVICE_UNAVAILABLE, "ordering-unavailable")
        }
        Failure::Refusal(r) => match r {
            CustomerOrdersRefusal::PageLimitOutOfBounds => {
                httpkit::refusal(StatusCode::UNPROCESSABLE_ENTITY, "page-limit-out-of-bounds")
            }
            CustomerOrdersRefusal::OrderStageUnknown => {
                httpkit::refusal(StatusCode::UNPROCESSABLE_ENTITY, "order-stage-unknown")
            }
            CustomerOrdersRefusal::SortOrderUnknown => {
                httpkit::refusal(StatusCode::UNPROCESSABLE_ENTITY, "sort-order-unknown")
            }
            CustomerOrdersRefusal::CursorInvalid => {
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
    async fn matches_all_ordering_and_shared_refusal_golden_samples() {
        let ts = |s: &str| clock::parse_rfc3339_utc(s).unwrap();

        let cases: Vec<(&str, StatusCode, Response)> = vec![
            (
                "refusal-request-unreadable.json",
                StatusCode::BAD_REQUEST,
                httpkit::refusal(StatusCode::BAD_REQUEST, "request-unreadable"),
            ),
            (
                "refusal-unsupported-media-type.json",
                StatusCode::UNSUPPORTED_MEDIA_TYPE,
                httpkit::refusal(StatusCode::UNSUPPORTED_MEDIA_TYPE, "unsupported-media-type"),
            ),
            (
                "refusal-below-minimum-order-value.json",
                StatusCode::UNPROCESSABLE_ENTITY,
                map_place_failure(Failure::Refusal(PlaceFailureRefusal::Invalid(
                    PlacementRefusal::BelowMinimumOrderValue {
                        estimated_merchandise_total_cents: 101,
                        minimum_cents: 1500,
                    },
                ))),
            ),
            (
                "refusal-order-request-invalid.json",
                StatusCode::UNPROCESSABLE_ENTITY,
                map_place_failure(Failure::Refusal(PlaceFailureRefusal::Invalid(
                    PlacementRefusal::OrderRequestInvalid(vec![
                        PlacementViolation::WeightOutOfBounds("PEAR-CONF".to_owned()),
                    ]),
                ))),
            ),
            (
                "refusal-order-request-invalid-delivery-note.json",
                StatusCode::UNPROCESSABLE_ENTITY,
                map_place_failure(Failure::Refusal(PlaceFailureRefusal::Invalid(
                    PlacementRefusal::OrderRequestInvalid(vec![
                        PlacementViolation::DeliveryNoteInvalid,
                    ]),
                ))),
            ),
            (
                "refusal-order-cut-off-reached.json",
                StatusCode::CONFLICT,
                map_cancel_failure(Failure::Refusal(CancelFailureRefusal::Failed(
                    CancelRefusal::OrderCutOffReached(ts("2026-03-03T20:00:00Z")),
                ))),
            ),
            (
                "refusal-outside-refund-window.json",
                StatusCode::CONFLICT,
                map_line_refund_failure(Failure::Refusal(LineRefundFailureRefusal::Failed(
                    LineRefundRefusal::OutsideRefundWindow {
                        from: ts("2026-03-04T11:20:00Z"),
                        to: ts("2026-03-06T11:20:00Z"),
                    },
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
