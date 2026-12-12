//! Golden-sample round-trip and mock-gateway contract tests for `shop-api-client`.
//! @implements ADR-0004, ADR-0016, UC-001, UC-002, UC-003, UC-005, UC-006, UC-007, UC-008, UC-009, UC-010, UC-011, UC-012, UC-013

use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use axum::Router;
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;
use axum::routing::{get, post, put};
use serde_json::{Value, json};
use shop_api_client::{
    AddProductRequest, ApiError, AttemptStatusResponse, CollectionQueryOutcome,
    DeliveryOutcomeRequest, DispatchRequest, GatewayEndpoints, LineRefundRequest,
    OfferStatusRequest, OrderViewResponse, PaymentAttemptRequest, PickingListResponse,
    PickingResultRequest, PlaceOrderRequest, PlacedOrderResponse, ProductPriceRequest,
    RefusalPayload, ShopApiClient,
};
use tokio::net::TcpListener;

fn samples_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../contracts/samples/http")
}

fn load_sample(name: &str) -> String {
    let path = samples_dir().join(name);
    fs::read_to_string(&path).unwrap_or_else(|e| panic!("failed to read {}: {e}", path.display()))
}

#[test]
fn round_trips_all_http_and_refusal_golden_samples() {
    // PlaceOrderRequest samples (note: null delivery_note normalizes to omitted)
    for file in [
        "ordering-place-order-request.json",
        "ordering-place-order-request-with-note.json",
    ] {
        let raw = load_sample(file);
        let orig: Value = serde_json::from_str(&raw).unwrap();
        let dto: PlaceOrderRequest = serde_json::from_str(&raw).unwrap();
        let back: Value = serde_json::to_value(&dto).unwrap();
        assert_eq!(back, orig, "round-trip mismatch for {file}");
    }
    let null_note_dto: PlaceOrderRequest =
        serde_json::from_str(&load_sample("ordering-place-order-request-null-note.json")).unwrap();
    assert_eq!(null_note_dto.delivery_note, None);

    // PlacedOrderResponse samples
    for file in [
        "ordering-placed-order-response.json",
        "ordering-placed-order-response-with-note.json",
    ] {
        let raw = load_sample(file);
        let orig: Value = serde_json::from_str(&raw).unwrap();
        let dto: PlacedOrderResponse = serde_json::from_str(&raw).unwrap();
        let back: Value = serde_json::to_value(&dto).unwrap();
        assert_eq!(back, orig, "round-trip mismatch for {file}");
    }

    // OrderViewResponse samples
    for file in [
        "ordering-order-view-delivered.json",
        "ordering-order-view-with-note.json",
    ] {
        let raw = load_sample(file);
        let orig: Value = serde_json::from_str(&raw).unwrap();
        let dto: OrderViewResponse = serde_json::from_str(&raw).unwrap();
        let back: Value = serde_json::to_value(&dto).unwrap();
        assert_eq!(back, orig, "round-trip mismatch for {file}");
    }

    // Billing attempt sample
    {
        let raw = load_sample("billing-attempt-authorized.json");
        let orig: Value = serde_json::from_str(&raw).unwrap();
        let dto: AttemptStatusResponse = serde_json::from_str(&raw).unwrap();
        let back: Value = serde_json::to_value(&dto).unwrap();
        assert_eq!(back, orig);
    }

    // Shipping picking list & picking result samples
    for file in [
        "shipping-picking-list.json",
        "shipping-picking-list-with-note.json",
    ] {
        let raw = load_sample(file);
        let orig: Value = serde_json::from_str(&raw).unwrap();
        let dto: PickingListResponse = serde_json::from_str(&raw).unwrap();
        let back: Value = serde_json::to_value(&dto).unwrap();
        assert_eq!(back, orig, "round-trip mismatch for {file}");
    }
    {
        let raw = load_sample("shipping-picking-result-request.json");
        let orig: Value = serde_json::from_str(&raw).unwrap();
        let dto: PickingResultRequest = serde_json::from_str(&raw).unwrap();
        let back: Value = serde_json::to_value(&dto).unwrap();
        assert_eq!(back, orig);
    }

    // All refusal samples
    for file in [
        "refusal-below-minimum-order-value.json",
        "refusal-order-cut-off-reached.json",
        "refusal-order-request-invalid-delivery-note.json",
        "refusal-order-request-invalid.json",
        "refusal-outside-refund-window.json",
        "refusal-picking-result-invalid.json",
        "refusal-picking-result-unreadable.json",
        "refusal-request-unreadable.json",
        "refusal-unsupported-media-type.json",
    ] {
        let raw = load_sample(file);
        let orig: Value = serde_json::from_str(&raw).unwrap();
        let dto: RefusalPayload = serde_json::from_str(&raw).unwrap();
        let back: Value = serde_json::to_value(&dto).unwrap();
        assert_eq!(back, orig, "refusal round-trip mismatch for {file}");
    }
}

#[tokio::test]
async fn client_handles_golden_responses_payment_polling_and_refusal_taxonomy() {
    let pay_calls = Arc::new(AtomicUsize::new(0));
    let pay_calls_srv = pay_calls.clone();
    let seen_key = Arc::new(tokio::sync::Mutex::new(Vec::<String>::new()));
    let seen_key_srv = seen_key.clone();

    let placed_sample = load_sample("ordering-placed-order-response.json");
    let order_view_sample = load_sample("ordering-order-view-delivered.json");
    let picking_list_sample = load_sample("shipping-picking-list.json");
    let auth_sample = load_sample("billing-attempt-authorized.json");
    let refusal_invalid = load_sample("refusal-order-request-invalid.json");

    let app = Router::new()
        .route("/healthz", get(|| async { StatusCode::OK }))
        .route(
            "/ordering/orders",
            post({
                let placed = placed_sample.clone();
                let invalid = refusal_invalid.clone();
                move |headers: HeaderMap| {
                    let placed = placed.clone();
                    let invalid = invalid.clone();
                    async move {
                        if headers.get("authorization").is_none() {
                            return (
                                StatusCode::UNAUTHORIZED,
                                json!({"refusal": "not-authenticated"}).to_string(),
                            )
                                .into_response();
                        }
                        if headers.get("idempotency-key").and_then(|v| v.to_str().ok())
                            == Some("trigger-422")
                        {
                            return (StatusCode::UNPROCESSABLE_ENTITY, invalid).into_response();
                        }
                        (StatusCode::CREATED, placed).into_response()
                    }
                }
            })
            .get(|| async {
                (
                    StatusCode::NOT_FOUND,
                    json!({"refusal": "route-not-found"}).to_string(),
                )
            }),
        )
        .route(
            "/ordering/orders/{order_number}",
            get({
                let view = order_view_sample.clone();
                move || {
                    let view = view.clone();
                    async move { (StatusCode::OK, view) }
                }
            }),
        )
        .route(
            "/ordering/orders/{order_number}/cancellation",
            put(|| async {
                (
                    StatusCode::OK,
                    json!({
                        "order_number": "ORD-0001",
                        "cancellation_reason": "customer-request",
                        "charged_cents": 0
                    })
                    .to_string(),
                )
            }),
        )
        .route(
            "/ordering/orders/{order_number}/line-refunds",
            post(|| async {
                (
                    StatusCode::CREATED,
                    json!({
                        "reference": "REF-1",
                        "amount_cents": 450,
                        "cause": "line-refund",
                        "product_code": "PEAR-CONF",
                        "reason": "damaged",
                        "stage": "granted"
                    })
                    .to_string(),
                )
            }),
        )
        .route(
            "/ordering/products",
            post(|| async {
                (
                    StatusCode::CREATED,
                    json!({"product_code": "PEAR-CONF"}).to_string(),
                )
            }),
        )
        .route(
            "/ordering/products/{code}/price",
            put(|| async {
                (
                    StatusCode::OK,
                    json!({"product_code": "PEAR-CONF"}).to_string(),
                )
            }),
        )
        .route(
            "/ordering/products/{code}/offer-status",
            put(|| async {
                (
                    StatusCode::OK,
                    json!({"product_code": "PEAR-CONF"}).to_string(),
                )
            }),
        )
        .route(
            "/billing/payments/{order_number}/attempts",
            post(move |headers: HeaderMap| {
                let calls = pay_calls_srv.clone();
                let keys = seen_key_srv.clone();
                let auth_ok = auth_sample.clone();
                async move {
                    let key = headers
                        .get("idempotency-key")
                        .and_then(|v| v.to_str().ok())
                        .unwrap_or("")
                        .to_owned();
                    keys.lock().await.push(key);
                    match calls.fetch_add(1, Ordering::SeqCst) {
                        0 => (
                            StatusCode::NOT_FOUND,
                            json!({"refusal": "payment-pending"}).to_string(),
                        )
                            .into_response(),
                        1 => (
                            StatusCode::ACCEPTED,
                            json!({
                                "order_number": "ORD-0001",
                                "attempt_status": "processing"
                            })
                            .to_string(),
                        )
                            .into_response(),
                        _ => (StatusCode::CREATED, auth_ok).into_response(),
                    }
                }
            }),
        )
        .route(
            "/shipping/picking-list",
            get({
                let list = picking_list_sample.clone();
                move || {
                    let list = list.clone();
                    async move { (StatusCode::OK, list) }
                }
            }),
        )
        .route(
            "/shipping/shipments/{order_number}/picking-result",
            put(|| async {
                (
                    StatusCode::OK,
                    json!({"order_number": "ORD-0001", "shipment_stage": "picked"}).to_string(),
                )
            }),
        )
        .route(
            "/shipping/shipments/{order_number}/dispatch",
            put(|| async {
                (
                    StatusCode::OK,
                    json!({
                        "order_number": "ORD-0001",
                        "carrier_id": "CAR-1",
                        "tracking_number": "TRK-100",
                        "handed_over_at": "2026-06-11T08:00:00Z"
                    })
                    .to_string(),
                )
            }),
        )
        .route(
            "/shipping/shipments/{order_number}/delivery-outcome",
            put(|| async {
                (
                    StatusCode::OK,
                    json!({"order_number": "ORD-0001", "shipment_stage": "delivered"}).to_string(),
                )
            }),
        );

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let base = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });

    let endpoints = GatewayEndpoints {
        ordering: base.clone(),
        billing: base.clone(),
        shipping: base,
    };

    // Unauthenticated call maps to ApiError::Unauthenticated
    let req_dto: PlaceOrderRequest =
        serde_json::from_str(&load_sample("ordering-place-order-request.json")).unwrap();
    let unauth_client = ShopApiClient::new(endpoints.clone(), None).unwrap();
    let err = unauth_client.place_order(&req_dto, None).await.unwrap_err();
    assert!(matches!(err, ApiError::Unauthenticated(_)));

    // Authenticated client exercises UC-001..UC-013 + 202/404 polling + 422 details + collection fallback
    let client = ShopApiClient::new(endpoints, Some("fake-jwt".to_owned())).unwrap();
    assert_eq!(client.check_health("ordering").await.unwrap(), 200);

    let placed = client
        .place_order(&req_dto, Some("idem-place-1".to_owned()))
        .await
        .unwrap();
    assert_eq!(placed.status, 201);
    assert_eq!(placed.idempotency_key.as_deref(), Some("idem-place-1"));

    let err422 = client
        .place_order(&req_dto, Some("trigger-422".to_owned()))
        .await
        .unwrap_err();
    match err422 {
        ApiError::Refusal(r) => {
            assert_eq!(r.status, 422);
            assert_eq!(r.code(), "order-request-invalid");
            assert!(!r.detail_pairs().is_empty());
        }
        other => panic!("expected Refusal, got {other:?}"),
    }

    // Pay with wait: retries 404 payment-pending and 202 processing using identical Idempotency-Key
    let pay = client
        .pay_for_order(
            "ORD-0001",
            &PaymentAttemptRequest {
                payment_method: "card-1".to_owned(),
            },
            Some("pay-key-fixed".to_owned()),
            true,
            Duration::from_millis(10),
            5,
        )
        .await
        .unwrap();
    assert_eq!(pay.status, 201);
    assert_eq!(pay.data.attempt_status, "authorized");
    assert_eq!(pay_calls.load(Ordering::SeqCst), 3);
    assert_eq!(
        *seen_key.lock().await,
        vec!["pay-key-fixed", "pay-key-fixed", "pay-key-fixed"]
    );

    assert_eq!(client.track_order("ORD-0001").await.unwrap().status, 200);
    assert_eq!(
        client.cancel_order("ORD-0001", None).await.unwrap().status,
        200
    );
    assert_eq!(
        client
            .request_line_refund(
                "ORD-0001",
                &LineRefundRequest {
                    product_code: "PEAR-CONF".to_owned(),
                    reason: "damaged".to_owned(),
                },
                None,
            )
            .await
            .unwrap()
            .status,
        201
    );
    assert_eq!(
        client
            .add_product(
                &AddProductRequest {
                    code: "PEAR-CONF".to_owned(),
                    name: "Conference Pear".to_owned(),
                    selling_method: "weighed".to_owned(),
                    price_cents: 450,
                },
                None,
            )
            .await
            .unwrap()
            .status,
        201
    );
    assert_eq!(
        client
            .set_product_price("PEAR-CONF", &ProductPriceRequest { price_cents: 500 }, None,)
            .await
            .unwrap()
            .status,
        200
    );
    assert_eq!(
        client
            .change_offer_status(
                "PEAR-CONF",
                &OfferStatusRequest {
                    offer_status: "withdrawn".to_owned(),
                },
                None,
            )
            .await
            .unwrap()
            .status,
        200
    );
    assert_eq!(client.view_picking_list().await.unwrap().status, 200);
    let pick_req: PickingResultRequest =
        serde_json::from_str(&load_sample("shipping-picking-result-request.json")).unwrap();
    assert_eq!(
        client
            .pick_shipment("ORD-0001", &pick_req, None)
            .await
            .unwrap()
            .status,
        200
    );
    assert_eq!(
        client
            .dispatch_shipment(
                "ORD-0001",
                &DispatchRequest {
                    tracking_number: "TRK-100".to_owned(),
                    handed_over_at: "2026-06-11T08:00:00Z".to_owned(),
                },
            )
            .await
            .unwrap()
            .status,
        200
    );
    assert_eq!(
        client
            .report_delivery_outcome(
                "ORD-0001",
                &DeliveryOutcomeRequest {
                    outcome: "delivered".to_owned(),
                    delivered_at: Some("2026-06-11T14:00:00Z".to_owned()),
                    failure_reason: None,
                },
            )
            .await
            .unwrap()
            .status,
        200
    );

    // Optional Hito 3 collection read-query returns NotYetSupported on 404 route-not-found
    let list_outcome = client.list_orders().await.unwrap();
    assert!(matches!(
        list_outcome,
        CollectionQueryOutcome::NotYetSupported { .. }
    ));
}
