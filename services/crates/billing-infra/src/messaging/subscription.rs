//! Billing NATS JetStream worker wiring (`billing-worker`).
//! @implements BIL-R001, BIL-R002, BIL-R003, BIL-R004, ADR-0006

use std::sync::Arc;

use billing_application::ports::{BillingStore, PaymentProviderPort};
use billing_application::use_cases::BillingService;
use clock::Clock;
use natskit::HandlingOutcome;

use crate::messaging::events_dto::decode_incoming;

pub const CONSUMER_NAME: &str = "billing-worker";

pub async fn handle_raw_message<S, P, C>(
    service: &Arc<BillingService<S, P, C>>,
    topic: &str,
    payload: &[u8],
) -> HandlingOutcome
where
    S: BillingStore,
    P: PaymentProviderPort,
    C: Clock,
{
    let incoming = match decode_incoming(topic, payload) {
        Ok(ev) => ev,
        Err(reason) => return HandlingOutcome::Reject(reason),
    };
    match service.handle_event(incoming).await {
        Ok(()) => HandlingOutcome::Ack,
        Err(err) => HandlingOutcome::Retry(err.to_string()),
    }
}
