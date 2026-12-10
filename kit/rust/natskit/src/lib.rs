//! Project-agnostic NATS JetStream publisher and single-message ordered pull worker.

use std::future::Future;
use std::time::Duration;

use async_nats::header::{HeaderMap, NATS_MESSAGE_ID};
use async_nats::jetstream;
use async_nats::jetstream::consumer::pull::Config as PullConfig;
use async_nats::jetstream::stream::{Config as StreamConfig, RetentionPolicy, StorageType};
use futures::StreamExt;
use thiserror::Error;

/// Handling outcome returned by an event consumer handler.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HandlingOutcome {
    /// Event processed cleanly (or already handled); acknowledge message.
    Ack,
    /// Transient dependency outage; leave unacknowledged for redelivery.
    Retry(String),
    /// Malformed or permanently unacceptable message; copy to rejected subject and acknowledge.
    Reject(String),
}

#[derive(Debug, Error)]
pub enum BusError {
    #[error("nats connection error: {0}")]
    Connect(String),
    #[error("jetstream operation error: {0}")]
    JetStream(String),
}

/// Connects to NATS and returns both core client and JetStream context.
pub async fn connect(nats_url: &str) -> Result<(async_nats::Client, jetstream::Context), BusError> {
    let client = async_nats::connect(nats_url)
        .await
        .map_err(|e| BusError::Connect(e.to_string()))?;
    let js = jetstream::new(client.clone());
    Ok((client, js))
}

/// Ensures a JetStream stream exists for the given name and subject patterns (idempotent).
pub async fn ensure_stream(
    js: &jetstream::Context,
    name: &str,
    subjects: Vec<String>,
) -> Result<jetstream::stream::Stream, BusError> {
    let config = StreamConfig {
        name: name.to_owned(),
        subjects,
        retention: RetentionPolicy::Limits,
        storage: StorageType::File,
        duplicate_window: Duration::from_secs(120),
        ..Default::default()
    };
    js.get_or_create_stream(config)
        .await
        .map_err(|e| BusError::JetStream(e.to_string()))
}

/// Publishes a JSON payload with `Nats-Msg-Id` deduplication header and waits for JetStream ack.
pub async fn publish_with_msg_id(
    js: &jetstream::Context,
    subject: &str,
    msg_id: &str,
    payload: &[u8],
) -> Result<(), BusError> {
    let mut headers = HeaderMap::new();
    headers.insert(NATS_MESSAGE_ID, msg_id);
    let ack = js
        .publish_with_headers(subject.to_owned(), headers, payload.to_vec().into())
        .await
        .map_err(|e| BusError::JetStream(e.to_string()))?;
    ack.await.map_err(|e| BusError::JetStream(e.to_string()))?;
    Ok(())
}

/// Formats the dead-letter rejection subject (`rejected.<consumer>.<topic>`).
pub fn rejected_subject(consumer_name: &str, topic: &str) -> String {
    format!("rejected.{consumer_name}.{topic}")
}

/// Ensures a single-message ordered durable pull consumer (`max_ack_pending = 1`) exists.
pub async fn ensure_ordered_consumer(
    js: &jetstream::Context,
    stream_name: &str,
    consumer_name: &str,
    filter_subjects: Vec<String>,
    ack_wait: Duration,
) -> Result<jetstream::consumer::PullConsumer, BusError> {
    let stream = js
        .get_stream(stream_name)
        .await
        .map_err(|e| BusError::JetStream(e.to_string()))?;

    let cfg = PullConfig {
        durable_name: Some(consumer_name.to_owned()),
        filter_subjects,
        max_ack_pending: 1,
        ack_wait,
        ..Default::default()
    };

    stream
        .get_or_create_consumer(consumer_name, cfg)
        .await
        .map_err(|e| BusError::JetStream(e.to_string()))
}

/// Disposition applied to the original JetStream message after attempting dead-letter publication.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RejectAckDisposition {
    AckOriginal,
    NakOriginal,
}

/// Decides whether to ACK or NAK the original message based on dead-letter publish acknowledgment.
pub fn decide_reject_disposition(dlq_publish_acked: bool) -> RejectAckDisposition {
    if dlq_publish_acked {
        RejectAckDisposition::AckOriginal
    } else {
        RejectAckDisposition::NakOriginal
    }
}

/// Runs a single-message ordered pull loop until `shutdown` signals, routing malformed messages
/// to `rejected.<consumer>.<topic>` and redelivering transient failures.
/// Returns `Err` if the consumer stream terminates unexpectedly while shutdown was NOT requested.
pub async fn run_pull_worker<F, Fut>(
    js: jetstream::Context,
    consumer: jetstream::consumer::PullConsumer,
    consumer_name: String,
    mut shutdown: tokio::sync::watch::Receiver<bool>,
    mut handle: F,
) -> Result<(), BusError>
where
    F: FnMut(String, Vec<u8>) -> Fut,
    Fut: Future<Output = HandlingOutcome>,
{
    let mut messages = consumer
        .messages()
        .await
        .map_err(|e| BusError::JetStream(e.to_string()))?;

    loop {
        tokio::select! {
            _ = shutdown.changed() => {
                if *shutdown.borrow() {
                    return Ok(());
                }
            }
            maybe_msg = messages.next() => {
                let Some(msg_res) = maybe_msg else {
                    if *shutdown.borrow() {
                        return Ok(());
                    }
                    return Err(BusError::JetStream(format!(
                        "pull consumer '{consumer_name}' message stream ended unexpectedly"
                    )));
                };
                let msg = match msg_res {
                    Ok(m) => m,
                    Err(err) => {
                        tracing::warn!(consumer = %consumer_name, error = %err, "pull receive error");
                        tokio::time::sleep(Duration::from_millis(200)).await;
                        continue;
                    }
                };
                let subject = msg.subject.to_string();
                let payload = msg.payload.to_vec();
                match handle(subject.clone(), payload.clone()).await {
                    HandlingOutcome::Ack => {
                        if let Err(err) = msg.ack().await {
                            tracing::warn!(consumer = %consumer_name, subject = %subject, error = %err, "failed to ack message");
                        }
                    }
                    HandlingOutcome::Retry(reason) => {
                        tracing::warn!(consumer = %consumer_name, subject = %subject, reason = %reason, "transient handling failure; scheduling redelivery");
                        let _ = msg.ack_with(jetstream::AckKind::Nak(Some(Duration::from_millis(250)))).await;
                    }
                    HandlingOutcome::Reject(reason) => {
                        let rej_subj = rejected_subject(&consumer_name, &subject);
                        tracing::error!(consumer = %consumer_name, subject = %subject, rejected = %rej_subj, reason = %reason, "permanently rejecting malformed message");
                        let mut headers = HeaderMap::new();
                        headers.insert("x-rejection-reason", reason.as_str());
                        headers.insert("x-original-subject", subject.as_str());
                        let dlq_acked = match js.publish_with_headers(rej_subj.clone(), headers, payload.into()).await {
                            Ok(ack_fut) => match ack_fut.await {
                                Ok(_) => true,
                                Err(err) => {
                                    tracing::error!(consumer = %consumer_name, rejected = %rej_subj, error = %err, "dead-letter publish ack failed; will NAK original");
                                    false
                                }
                            },
                            Err(err) => {
                                tracing::error!(consumer = %consumer_name, rejected = %rej_subj, error = %err, "dead-letter publish failed; will NAK original");
                                false
                            }
                        };
                        match decide_reject_disposition(dlq_acked) {
                            RejectAckDisposition::AckOriginal => {
                                if let Err(err) = msg.ack().await {
                                    tracing::warn!(consumer = %consumer_name, subject = %subject, error = %err, "failed to ack rejected message");
                                }
                            }
                            RejectAckDisposition::NakOriginal => {
                                let _ = msg.ack_with(jetstream::AckKind::Nak(Some(Duration::from_millis(250)))).await;
                            }
                        }
                    }
                }
            }
        }
    }
}

/// Returns `(num_pending + num_ack_pending)` for a durable consumer (0 means fully caught up).
pub async fn consumer_lag(
    js: &jetstream::Context,
    stream_name: &str,
    consumer_name: &str,
) -> Result<u64, BusError> {
    let stream = js
        .get_stream(stream_name)
        .await
        .map_err(|e| BusError::JetStream(e.to_string()))?;
    let mut consumer: jetstream::consumer::PullConsumer = stream
        .get_consumer(consumer_name)
        .await
        .map_err(|e| BusError::JetStream(e.to_string()))?;
    let info = consumer
        .info()
        .await
        .map_err(|e| BusError::JetStream(e.to_string()))?;
    Ok(info.num_pending + info.num_ack_pending as u64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_rejected_subject_consistently() {
        assert_eq!(
            rejected_subject("worker-alpha", "alpha.item-created"),
            "rejected.worker-alpha.alpha.item-created"
        );
    }

    #[test]
    fn reject_acks_original_only_when_dlq_publish_acknowledged() {
        assert_eq!(
            decide_reject_disposition(true),
            RejectAckDisposition::AckOriginal
        );
        assert_eq!(
            decide_reject_disposition(false),
            RejectAckDisposition::NakOriginal
        );
    }
}
