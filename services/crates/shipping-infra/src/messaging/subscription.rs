//! Shipping NATS JetStream worker wiring (`shipping-worker`).
//! @implements SHP-R001, SHP-R002, ADR-0006

use std::sync::Arc;

use clock::Clock;
use natskit::HandlingOutcome;
use shipping_application::ports::ShippingStore;
use shipping_application::use_cases::ShippingService;

use crate::messaging::events_dto::decode_incoming;

pub const CONSUMER_NAME: &str = "shipping-worker";

pub async fn handle_raw_message<S, C>(
    service: &Arc<ShippingService<S, C>>,
    topic: &str,
    payload: &[u8],
) -> HandlingOutcome
where
    S: ShippingStore,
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
