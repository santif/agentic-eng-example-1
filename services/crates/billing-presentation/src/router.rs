//! Billing Axum HTTP router enforcing unified refusal priority (`contracts/http/billing.openapi.yaml`).
//! @implements UC-002, ADR-0008

use std::sync::Arc;

use axum::Router;
use axum::body::Bytes;
use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::Response;
use axum::routing::post;
use billing_application::ports::{BillingStore, PaymentProviderPort};
use billing_application::use_cases::BillingService;
use clock::Clock;

use crate::dto::{AttemptStatusResponse, PaymentAttemptRequest};
use crate::refusals::map_pay_failure;

pub fn router<S, P, C>(service: Arc<BillingService<S, P, C>>) -> Router
where
    S: BillingStore + 'static,
    P: PaymentProviderPort + 'static,
    C: Clock + 'static,
{
    Router::new()
        .route(
            "/billing/payments/{order_number}/attempts",
            post(pay_for_order::<S, P, C>),
        )
        .with_state(service)
}

async fn pay_for_order<S, P, C>(
    State(service): State<Arc<BillingService<S, P, C>>>,
    Path(order_number): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> Response
where
    S: BillingStore + 'static,
    P: PaymentProviderPort + 'static,
    C: Clock + 'static,
{
    let Some(customer_id) = httpkit::non_blank_header(&headers, "x-customer-id") else {
        return httpkit::refusal(StatusCode::UNAUTHORIZED, "requester-not-identified");
    };
    let Some(request_id) = httpkit::non_blank_header(&headers, "idempotency-key") else {
        return httpkit::refusal(StatusCode::BAD_REQUEST, "request-identifier-blank");
    };
    let req: PaymentAttemptRequest = match httpkit::parse_json_body(&headers, &body) {
        Ok(r) => r,
        Err(resp) => return resp,
    };

    match service
        .pay_for_order(
            &customer_id,
            &request_id,
            &order_number,
            &req.payment_method,
        )
        .await
    {
        Ok((status_code, summary)) => {
            let status = StatusCode::from_u16(status_code).unwrap_or(StatusCode::CREATED);
            let dto = AttemptStatusResponse::from(summary);
            let val = serde_json::to_value(dto).expect("serialize attempt summary");
            httpkit::json_value(status, &val)
        }
        Err(err) => map_pay_failure(err),
    }
}
