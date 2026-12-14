//! Ordering Axum HTTP router enforcing unified refusal priority (`contracts/http/ordering.openapi.yaml`).
//! @implements UC-001, UC-003, UC-009, UC-010, UC-011, UC-012, UC-013, UC-014, UC-015, UC-016, BR-GEN-001, BR-GEN-002, BR-GEN-003, BR-GEN-004, ADR-0008

use std::sync::Arc;

use axum::Router;
use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode, Uri};
use axum::response::Response;
use axum::routing::{get, post, put};
use clock::Clock;
use ordering_application::ports::{OrderingStore, PlaceOrderInput};
use ordering_application::use_cases::OrderingService;

use crate::dto::{
    AddProductRequest, CancellationResponse, CatalogueProductsResponse, CustomerOrdersResponse,
    LineRefundRequest, OfferStatusRequest, OfferedCatalogueResponse, OrderViewResponse,
    PlaceOrderRequest, PlacedOrderResponse, ProductConfirmationResponse, ProductPriceRequest,
    RefundResponse,
};
use crate::refusals::{
    map_cancel_failure, map_catalogue_failure, map_catalogue_products_failure,
    map_customer_orders_failure, map_line_refund_failure, map_offered_catalogue_failure,
    map_place_failure, map_track_failure,
};

pub fn router<S, C>(service: Arc<OrderingService<S, C>>) -> Router
where
    S: OrderingStore + 'static,
    C: Clock + 'static,
{
    Router::new()
        .route("/ordering/catalogue", get(browse_offered_catalogue::<S, C>))
        .route(
            "/ordering/orders",
            get(list_customer_orders::<S, C>).post(place_order::<S, C>),
        )
        .route("/ordering/orders/{order_number}", get(track_order::<S, C>))
        .route(
            "/ordering/orders/{order_number}/cancellation",
            put(cancel_order::<S, C>),
        )
        .route(
            "/ordering/orders/{order_number}/line-refunds",
            post(request_line_refund::<S, C>),
        )
        .route(
            "/ordering/products",
            get(list_catalogue_products::<S, C>).post(add_product::<S, C>),
        )
        .route(
            "/ordering/products/{code}/price",
            put(set_product_price::<S, C>),
        )
        .route(
            "/ordering/products/{code}/offer-status",
            put(change_offer_status::<S, C>),
        )
        .with_state(service)
}

async fn browse_offered_catalogue<S, C>(
    State(service): State<Arc<OrderingService<S, C>>>,
    headers: HeaderMap,
    uri: Uri,
) -> Response
where
    S: OrderingStore + 'static,
    C: Clock + 'static,
{
    if httpkit::non_blank_header(&headers, "x-customer-id").is_none() {
        return httpkit::refusal(StatusCode::UNAUTHORIZED, "requester-not-identified");
    }
    let params = match httpkit::parse_query_params(uri.query()) {
        Ok(p) => p,
        Err(resp) => return resp,
    };
    match service
        .browse_offered_catalogue(
            params.get("q").map(String::as_str),
            params.get("selling_method").map(String::as_str),
            params.get("sort").map(String::as_str),
            params.get("limit").map(String::as_str),
            params.get("cursor").map(String::as_str),
        )
        .await
    {
        Ok(page) => {
            let dto = OfferedCatalogueResponse::from(page);
            let val = serde_json::to_value(dto).expect("serialize offered catalogue");
            httpkit::json_value(StatusCode::OK, &val)
        }
        Err(err) => map_offered_catalogue_failure(err),
    }
}

async fn list_catalogue_products<S, C>(
    State(service): State<Arc<OrderingService<S, C>>>,
    headers: HeaderMap,
    uri: Uri,
) -> Response
where
    S: OrderingStore + 'static,
    C: Clock + 'static,
{
    if httpkit::non_blank_header(&headers, "x-merchandiser-id").is_none() {
        return httpkit::refusal(StatusCode::UNAUTHORIZED, "requester-not-identified");
    }
    let params = match httpkit::parse_query_params(uri.query()) {
        Ok(p) => p,
        Err(resp) => return resp,
    };
    match service
        .list_catalogue_products(
            params.get("q").map(String::as_str),
            params.get("offer_status").map(String::as_str),
            params.get("selling_method").map(String::as_str),
            params.get("sort").map(String::as_str),
            params.get("limit").map(String::as_str),
            params.get("cursor").map(String::as_str),
        )
        .await
    {
        Ok(page) => {
            let dto = CatalogueProductsResponse::from(page);
            let val = serde_json::to_value(dto).expect("serialize catalogue products");
            httpkit::json_value(StatusCode::OK, &val)
        }
        Err(err) => map_catalogue_products_failure(err),
    }
}

async fn list_customer_orders<S, C>(
    State(service): State<Arc<OrderingService<S, C>>>,
    headers: HeaderMap,
    uri: Uri,
) -> Response
where
    S: OrderingStore + 'static,
    C: Clock + 'static,
{
    let Some(customer_id) = httpkit::non_blank_header(&headers, "x-customer-id") else {
        return httpkit::refusal(StatusCode::UNAUTHORIZED, "requester-not-identified");
    };
    let params = match httpkit::parse_query_params(uri.query()) {
        Ok(p) => p,
        Err(resp) => return resp,
    };
    match service
        .list_customer_orders(
            &customer_id,
            params.get("q").map(String::as_str),
            params.get("stage").map(String::as_str),
            params.get("sort").map(String::as_str),
            params.get("limit").map(String::as_str),
            params.get("cursor").map(String::as_str),
        )
        .await
    {
        Ok(page) => {
            let dto = CustomerOrdersResponse::from(page);
            let val = serde_json::to_value(dto).expect("serialize customer orders");
            httpkit::json_value(StatusCode::OK, &val)
        }
        Err(err) => map_customer_orders_failure(err),
    }
}

async fn place_order<S, C>(
    State(service): State<Arc<OrderingService<S, C>>>,
    headers: HeaderMap,
    body: Bytes,
) -> Response
where
    S: OrderingStore + 'static,
    C: Clock + 'static,
{
    let (Some(customer_id), Some(customer_email)) = (
        httpkit::non_blank_header(&headers, "x-customer-id"),
        httpkit::non_blank_header(&headers, "x-customer-email"),
    ) else {
        return httpkit::refusal(StatusCode::UNAUTHORIZED, "requester-not-identified");
    };
    let Some(request_id) = httpkit::non_blank_header(&headers, "idempotency-key") else {
        return httpkit::refusal(StatusCode::BAD_REQUEST, "request-identifier-blank");
    };
    let req: PlaceOrderRequest = match httpkit::parse_json_body(&headers, &body) {
        Ok(r) => r,
        Err(resp) => return resp,
    };
    let Some(delivery_date) = req.parse_delivery_date() else {
        return httpkit::refusal(StatusCode::BAD_REQUEST, "request-unreadable");
    };
    let lines = req.to_domain_lines();

    let input = PlaceOrderInput {
        customer_id,
        customer_email,
        request_id,
        delivery_date,
        delivery_address: req.delivery_address.into(),
        delivery_note: req.delivery_note,
        lines,
    };
    match service.place_order(input).await {
        Ok(order) => {
            let dto = PlacedOrderResponse::from(&order);
            let val = serde_json::to_value(dto).expect("serialize placed order");
            httpkit::json_value(StatusCode::CREATED, &val)
        }
        Err(err) => map_place_failure(err),
    }
}

async fn track_order<S, C>(
    State(service): State<Arc<OrderingService<S, C>>>,
    Path(order_number): Path<String>,
    headers: HeaderMap,
) -> Response
where
    S: OrderingStore + 'static,
    C: Clock + 'static,
{
    let Some(customer_id) = httpkit::non_blank_header(&headers, "x-customer-id") else {
        return httpkit::refusal(StatusCode::UNAUTHORIZED, "requester-not-identified");
    };
    match service.track_order(&customer_id, &order_number).await {
        Ok(tracked) => {
            let dto = OrderViewResponse::from_order(&tracked.order, tracked.now);
            let val = serde_json::to_value(dto).expect("serialize order view");
            httpkit::json_value(StatusCode::OK, &val)
        }
        Err(err) => map_track_failure(err),
    }
}

async fn cancel_order<S, C>(
    State(service): State<Arc<OrderingService<S, C>>>,
    Path(order_number): Path<String>,
    headers: HeaderMap,
) -> Response
where
    S: OrderingStore + 'static,
    C: Clock + 'static,
{
    let Some(customer_id) = httpkit::non_blank_header(&headers, "x-customer-id") else {
        return httpkit::refusal(StatusCode::UNAUTHORIZED, "requester-not-identified");
    };
    let Some(request_id) = httpkit::non_blank_header(&headers, "idempotency-key") else {
        return httpkit::refusal(StatusCode::BAD_REQUEST, "request-identifier-blank");
    };
    match service
        .cancel_order(&customer_id, &request_id, &order_number)
        .await
    {
        Ok((onum, reason)) => {
            let dto = CancellationResponse::new(onum, reason);
            let val = serde_json::to_value(dto).expect("serialize cancellation");
            httpkit::json_value(StatusCode::OK, &val)
        }
        Err(err) => map_cancel_failure(err),
    }
}

async fn request_line_refund<S, C>(
    State(service): State<Arc<OrderingService<S, C>>>,
    Path(order_number): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> Response
where
    S: OrderingStore + 'static,
    C: Clock + 'static,
{
    let Some(customer_id) = httpkit::non_blank_header(&headers, "x-customer-id") else {
        return httpkit::refusal(StatusCode::UNAUTHORIZED, "requester-not-identified");
    };
    let Some(request_id) = httpkit::non_blank_header(&headers, "idempotency-key") else {
        return httpkit::refusal(StatusCode::BAD_REQUEST, "request-identifier-blank");
    };
    let req: LineRefundRequest = match httpkit::parse_json_body(&headers, &body) {
        Ok(r) => r,
        Err(resp) => return resp,
    };
    match service
        .request_line_refund(
            &customer_id,
            &request_id,
            &order_number,
            &req.product_code,
            &req.reason,
        )
        .await
    {
        Ok(refund) => {
            let dto = RefundResponse::from(&refund);
            let val = serde_json::to_value(dto).expect("serialize refund");
            httpkit::json_value(StatusCode::CREATED, &val)
        }
        Err(err) => map_line_refund_failure(err),
    }
}

async fn add_product<S, C>(
    State(service): State<Arc<OrderingService<S, C>>>,
    headers: HeaderMap,
    body: Bytes,
) -> Response
where
    S: OrderingStore + 'static,
    C: Clock + 'static,
{
    let Some(merchandiser_id) = httpkit::non_blank_header(&headers, "x-merchandiser-id") else {
        return httpkit::refusal(StatusCode::UNAUTHORIZED, "requester-not-identified");
    };
    let Some(request_id) = httpkit::non_blank_header(&headers, "idempotency-key") else {
        return httpkit::refusal(StatusCode::BAD_REQUEST, "request-identifier-blank");
    };
    let req: AddProductRequest = match httpkit::parse_json_body(&headers, &body) {
        Ok(r) => r,
        Err(resp) => return resp,
    };
    match service
        .add_product(
            &merchandiser_id,
            &request_id,
            &req.code,
            &req.name,
            &req.selling_method,
            req.price_cents,
        )
        .await
    {
        Ok(product_code) => {
            let dto = ProductConfirmationResponse { product_code };
            let val = serde_json::to_value(dto).expect("serialize product confirmation");
            httpkit::json_value(StatusCode::CREATED, &val)
        }
        Err(err) => map_catalogue_failure(err),
    }
}

async fn set_product_price<S, C>(
    State(service): State<Arc<OrderingService<S, C>>>,
    Path(code): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> Response
where
    S: OrderingStore + 'static,
    C: Clock + 'static,
{
    let Some(merchandiser_id) = httpkit::non_blank_header(&headers, "x-merchandiser-id") else {
        return httpkit::refusal(StatusCode::UNAUTHORIZED, "requester-not-identified");
    };
    let Some(request_id) = httpkit::non_blank_header(&headers, "idempotency-key") else {
        return httpkit::refusal(StatusCode::BAD_REQUEST, "request-identifier-blank");
    };
    let req: ProductPriceRequest = match httpkit::parse_json_body(&headers, &body) {
        Ok(r) => r,
        Err(resp) => return resp,
    };
    match service
        .set_product_price(&merchandiser_id, &request_id, &code, req.price_cents)
        .await
    {
        Ok(product_code) => {
            let dto = ProductConfirmationResponse { product_code };
            let val = serde_json::to_value(dto).expect("serialize product confirmation");
            httpkit::json_value(StatusCode::OK, &val)
        }
        Err(err) => map_catalogue_failure(err),
    }
}

async fn change_offer_status<S, C>(
    State(service): State<Arc<OrderingService<S, C>>>,
    Path(code): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> Response
where
    S: OrderingStore + 'static,
    C: Clock + 'static,
{
    let Some(merchandiser_id) = httpkit::non_blank_header(&headers, "x-merchandiser-id") else {
        return httpkit::refusal(StatusCode::UNAUTHORIZED, "requester-not-identified");
    };
    let Some(request_id) = httpkit::non_blank_header(&headers, "idempotency-key") else {
        return httpkit::refusal(StatusCode::BAD_REQUEST, "request-identifier-blank");
    };
    let req: OfferStatusRequest = match httpkit::parse_json_body(&headers, &body) {
        Ok(r) => r,
        Err(resp) => return resp,
    };
    match service
        .change_offer_status(&merchandiser_id, &request_id, &code, &req.offer_status)
        .await
    {
        Ok(product_code) => {
            let dto = ProductConfirmationResponse { product_code };
            let val = serde_json::to_value(dto).expect("serialize product confirmation");
            httpkit::json_value(StatusCode::OK, &val)
        }
        Err(err) => map_catalogue_failure(err),
    }
}
