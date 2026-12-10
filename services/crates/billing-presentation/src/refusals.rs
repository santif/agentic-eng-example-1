//! Billing HTTP refusal mappers matching `contracts/refusals.yaml`.
//! @implements UC-002

use axum::http::StatusCode;
use axum::response::Response;
use billing_application::use_cases::PayFailureRefusal;
use billing_domain::payment::AttemptRefusal;
use serde_json::json;
use workflow::Failure;

pub fn map_pay_failure(err: Failure<PayFailureRefusal>) -> Response {
    match err {
        Failure::Unavailable(_) => {
            httpkit::refusal(StatusCode::SERVICE_UNAVAILABLE, "billing-unavailable")
        }
        Failure::Refusal(PayFailureRefusal::RequestConflict) => {
            httpkit::refusal(StatusCode::CONFLICT, "request-identifier-conflict")
        }
        Failure::Refusal(PayFailureRefusal::Failed(r)) => match r {
            AttemptRefusal::PaymentMethodBlank => {
                httpkit::refusal(StatusCode::UNPROCESSABLE_ENTITY, "payment-method-blank")
            }
            AttemptRefusal::PaymentPending => {
                httpkit::refusal(StatusCode::NOT_FOUND, "payment-pending")
            }
            AttemptRefusal::PaymentClosedToAttempts(stage) => httpkit::refusal_with_fields(
                StatusCode::CONFLICT,
                "payment-closed-to-attempts",
                vec![("payment_stage".to_owned(), json!(stage))],
            ),
            AttemptRefusal::EarlierAttemptAwaitingReply => {
                httpkit::refusal(StatusCode::CONFLICT, "earlier-attempt-awaiting-reply")
            }
            AttemptRefusal::OrderCutOffReached(cut_off) => httpkit::refusal_with_fields(
                StatusCode::CONFLICT,
                "order-cut-off-reached",
                vec![(
                    "order_cut_off".to_owned(),
                    json!(clock::format_rfc3339_utc(cut_off)),
                )],
            ),
        },
    }
}
