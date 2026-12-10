//! Ordering NATS JetStream worker wiring (`ordering-worker`).
//! @implements ORD-R001, ORD-R002, ORD-R003, ORD-R004, ORD-R005, ORD-R006, ORD-R007, ORD-R008, ORD-R009, ADR-0006

use std::sync::Arc;

use clock::Clock;
use natskit::HandlingOutcome;
use ordering_application::ports::OrderingStore;
use ordering_application::use_cases::OrderingService;

use crate::messaging::events_dto::decode_incoming;

pub const CONSUMER_NAME: &str = "ordering-worker";

pub async fn handle_raw_message<S, C>(
    service: &Arc<OrderingService<S, C>>,
    topic: &str,
    payload: &[u8],
) -> HandlingOutcome
where
    S: OrderingStore,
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
