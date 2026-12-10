//! Notifications NATS JetStream worker wiring (`notifications-worker`).
//! @implements NTF-R001, NTF-R002, NTF-R003, NTF-R004, NTF-R005, NTF-R006, NTF-R007, NTF-R008, NTF-R009, ADR-0006

use std::sync::Arc;

use clock::Clock;
use mailkit::MailSender;
use natskit::HandlingOutcome;
use notifications_application::ports::NotificationsStore;
use notifications_application::use_cases::NotificationsService;

use crate::messaging::events_dto::decode_incoming;

pub const CONSUMER_NAME: &str = "notifications-worker";

pub async fn handle_raw_message<S, M, C>(
    service: &Arc<NotificationsService<S, M, C>>,
    topic: &str,
    payload: &[u8],
) -> HandlingOutcome
where
    S: NotificationsStore,
    M: MailSender,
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
