//! Shipping Axum HTTP router enforcing unified refusal priority (`contracts/http/shipping.openapi.yaml`).
//! @implements UC-005, UC-006, UC-007, UC-008, UC-017, BR-GEN-001, BR-GEN-003, BR-GEN-004, ADR-0008

use std::sync::Arc;

use axum::Router;
use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode, Uri};
use axum::response::Response;
use axum::routing::{get, put};
use clock::Clock;
use shipping_application::ports::ShippingStore;
use shipping_application::use_cases::ShippingService;

use crate::dto::{
    CarrierShipmentsResponse, DeliveryConfirmationResponse, DeliveryOutcomeRequest,
    DispatchConfirmationResponse, DispatchRequest, PickingConfirmationResponse,
    PickingListResponse, PickingResultRequest,
};
use crate::refusals::{
    map_carrier_shipments_failure, map_delivery_outcome_failure, map_dispatch_failure,
    map_pick_failure, map_unavailable,
};

pub fn router<S, C>(service: Arc<ShippingService<S, C>>) -> Router
where
    S: ShippingStore + 'static,
    C: Clock + 'static,
{
    Router::new()
        .route("/shipping/picking-list", get(view_picking_list::<S, C>))
        .route("/shipping/shipments", get(list_carrier_shipments::<S, C>))
        .route(
            "/shipping/shipments/{order_number}/picking-result",
            put(pick_shipment::<S, C>),
        )
        .route(
            "/shipping/shipments/{order_number}/dispatch",
            put(dispatch_shipment::<S, C>),
        )
        .route(
            "/shipping/shipments/{order_number}/delivery-outcome",
            put(report_delivery_outcome::<S, C>),
        )
        .with_state(service)
}

async fn list_carrier_shipments<S, C>(
    State(service): State<Arc<ShippingService<S, C>>>,
    headers: HeaderMap,
    uri: Uri,
) -> Response
where
    S: ShippingStore + 'static,
    C: Clock + 'static,
{
    let Some(carrier_id) = httpkit::non_blank_header(&headers, "x-carrier-id") else {
        return httpkit::refusal(StatusCode::UNAUTHORIZED, "requester-not-identified");
    };
    let params = match httpkit::parse_query_params(uri.query()) {
        Ok(p) => p,
        Err(resp) => return resp,
    };
    match service
        .list_carrier_shipments(
            &carrier_id,
            params.get("q").map(String::as_str),
            params.get("stage").map(String::as_str),
            params.get("delivery_date").map(String::as_str),
            params.get("sort").map(String::as_str),
            params.get("limit").map(String::as_str),
            params.get("cursor").map(String::as_str),
        )
        .await
    {
        Ok(page) => {
            let dto = CarrierShipmentsResponse::from(page);
            let val = serde_json::to_value(dto).expect("serialize carrier shipments");
            httpkit::json_value(StatusCode::OK, &val)
        }
        Err(err) => map_carrier_shipments_failure(err),
    }
}

async fn view_picking_list<S, C>(
    State(service): State<Arc<ShippingService<S, C>>>,
    headers: HeaderMap,
) -> Response
where
    S: ShippingStore + 'static,
    C: Clock + 'static,
{
    if httpkit::non_blank_header(&headers, "x-picker-id").is_none() {
        return httpkit::refusal(StatusCode::UNAUTHORIZED, "requester-not-identified");
    }
    match service.view_picking_list().await {
        Ok(shipments) => {
            let dto = PickingListResponse::from_shipments(&shipments);
            let val = serde_json::to_value(dto).expect("serialize picking list");
            httpkit::json_value(StatusCode::OK, &val)
        }
        Err(_) => map_unavailable(),
    }
}

async fn pick_shipment<S, C>(
    State(service): State<Arc<ShippingService<S, C>>>,
    Path(order_number): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> Response
where
    S: ShippingStore + 'static,
    C: Clock + 'static,
{
    let Some(picker_id) = httpkit::non_blank_header(&headers, "x-picker-id") else {
        return httpkit::refusal(StatusCode::UNAUTHORIZED, "requester-not-identified");
    };
    let Some(request_id) = httpkit::non_blank_header(&headers, "idempotency-key") else {
        return httpkit::refusal(StatusCode::BAD_REQUEST, "request-identifier-blank");
    };
    let req: PickingResultRequest = match httpkit::parse_json_body(&headers, &body) {
        Ok(r) => r,
        Err(resp) => return resp,
    };
    let lines = req.to_domain_lines();
    match service
        .pick_shipment(&picker_id, &request_id, &order_number, &lines)
        .await
    {
        Ok(shipment_stage) => {
            let dto = PickingConfirmationResponse {
                order_number,
                shipment_stage,
            };
            let val = serde_json::to_value(dto).expect("serialize picking confirmation");
            httpkit::json_value(StatusCode::OK, &val)
        }
        Err(err) => map_pick_failure(err),
    }
}

async fn dispatch_shipment<S, C>(
    State(service): State<Arc<ShippingService<S, C>>>,
    Path(order_number): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> Response
where
    S: ShippingStore + 'static,
    C: Clock + 'static,
{
    let Some(carrier_id) = httpkit::non_blank_header(&headers, "x-carrier-id") else {
        return httpkit::refusal(StatusCode::UNAUTHORIZED, "requester-not-identified");
    };
    let req: DispatchRequest = match httpkit::parse_json_body(&headers, &body) {
        Ok(r) => r,
        Err(resp) => return resp,
    };
    let Some(handed_over_at) = clock::parse_rfc3339_utc(&req.handed_over_at) else {
        return httpkit::refusal(StatusCode::BAD_REQUEST, "request-unreadable");
    };

    match service
        .dispatch_shipment(
            &carrier_id,
            &order_number,
            &req.tracking_number,
            handed_over_at,
        )
        .await
    {
        Ok(conf) => {
            let dto = DispatchConfirmationResponse::from(conf);
            let val = serde_json::to_value(dto).expect("serialize dispatch confirmation");
            httpkit::json_value(StatusCode::OK, &val)
        }
        Err(err) => map_dispatch_failure(err),
    }
}

async fn report_delivery_outcome<S, C>(
    State(service): State<Arc<ShippingService<S, C>>>,
    Path(order_number): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> Response
where
    S: ShippingStore + 'static,
    C: Clock + 'static,
{
    let Some(carrier_id) = httpkit::non_blank_header(&headers, "x-carrier-id") else {
        return httpkit::refusal(StatusCode::UNAUTHORIZED, "requester-not-identified");
    };
    let req: DeliveryOutcomeRequest = match httpkit::parse_json_body(&headers, &body) {
        Ok(r) => r,
        Err(resp) => return resp,
    };
    let delivered_at = match &req.delivered_at {
        None => None,
        Some(raw) => match clock::parse_rfc3339_utc(raw) {
            Some(dt) => Some(dt),
            None => return httpkit::refusal(StatusCode::BAD_REQUEST, "request-unreadable"),
        },
    };

    match service
        .report_delivery_outcome(
            &carrier_id,
            &order_number,
            &req.outcome,
            delivered_at,
            req.failure_reason.as_deref(),
        )
        .await
    {
        Ok(shipment_stage) => {
            let dto = DeliveryConfirmationResponse {
                order_number,
                shipment_stage,
            };
            let val = serde_json::to_value(dto).expect("serialize delivery confirmation");
            httpkit::json_value(StatusCode::OK, &val)
        }
        Err(err) => map_delivery_outcome_failure(err),
    }
}
