//! Common event envelope codec matching `contracts/events/envelope.schema.json`.
//! @implements FR-GEN-005, FR-GEN-007, FR-GEN-011, ADR-0006, ADR-0011

use chrono::{DateTime, Utc};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Shared single JetStream stream holding all domain events in order (ADR-0006).
pub const EVENTS_STREAM: &str = "SHOP_EVENTS";

/// JetStream stream holding permanently rejected (dead-lettered) messages (`rejected.<consumer>.<topic>`).
pub const REJECTED_STREAM: &str = "SHOP_REJECTED";

/// All subjects routed into `SHOP_EVENTS`.
pub fn stream_subjects() -> Vec<String> {
    vec![
        "ordering.>".to_owned(),
        "billing.>".to_owned(),
        "shipping.>".to_owned(),
    ]
}

/// All subjects routed into `SHOP_REJECTED`.
pub fn rejected_subjects() -> Vec<String> {
    vec!["rejected.>".to_owned()]
}

/// Wire event envelope matching `contracts/events/envelope.schema.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EventEnvelope<T> {
    pub event_id: String,
    pub event_type: String,
    pub order_number: String,
    pub occurred_at: String,
    pub data: T,
}

/// Decoded envelope with parsed UTC `occurred_at`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodedEnvelope<T> {
    pub event_id: String,
    pub event_type: String,
    pub order_number: String,
    pub occurred_at: DateTime<Utc>,
    pub data: T,
}

#[derive(Debug, Error)]
pub enum EnvelopeError {
    #[error("invalid JSON: {0}")]
    Json(#[from] serde_json::Error),
    #[error("blank required field: {0}")]
    BlankField(&'static str),
    #[error("event_type mismatch: expected '{expected}', got '{actual}'")]
    TypeMismatch { expected: String, actual: String },
    #[error("invalid RFC 3339 UTC timestamp in occurred_at: '{0}'")]
    InvalidTimestamp(String),
}

/// Encodes an event envelope to canonical JSON string with RFC 3339 UTC `Z` timestamp.
pub fn encode_envelope<T: Serialize>(
    event_id: impl Into<String>,
    event_type: impl Into<String>,
    order_number: impl Into<String>,
    occurred_at: DateTime<Utc>,
    data: T,
) -> Result<String, serde_json::Error> {
    let env = EventEnvelope {
        event_id: event_id.into(),
        event_type: event_type.into(),
        order_number: order_number.into(),
        occurred_at: clock::format_rfc3339_utc(occurred_at),
        data,
    };
    serde_json::to_string(&env)
}

/// Decodes and validates a wire event envelope, enforcing expected `event_type` and strict UTC `Z` timestamp.
pub fn decode_envelope<T: DeserializeOwned>(
    raw: &[u8],
    expected_type: &str,
) -> Result<DecodedEnvelope<T>, EnvelopeError> {
    let env: EventEnvelope<T> = serde_json::from_slice(raw)?;
    if env.event_id.trim().is_empty() {
        return Err(EnvelopeError::BlankField("event_id"));
    }
    if env.order_number.trim().is_empty() {
        return Err(EnvelopeError::BlankField("order_number"));
    }
    if env.event_type != expected_type {
        return Err(EnvelopeError::TypeMismatch {
            expected: expected_type.to_owned(),
            actual: env.event_type,
        });
    }
    let occurred_at = clock::parse_rfc3339_utc(&env.occurred_at)
        .ok_or(EnvelopeError::InvalidTimestamp(env.occurred_at))?;
    Ok(DecodedEnvelope {
        event_id: env.event_id,
        event_type: env.event_type,
        order_number: env.order_number,
        occurred_at,
        data: env.data,
    })
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn roundtrips_envelope_and_rejects_non_utc_timestamps() {
        let ts = clock::parse_rfc3339_utc("2026-03-04T08:30:00Z").unwrap();
        let encoded = encode_envelope("evt-1", "payment-lapsed", "O-1001", ts, json!({})).unwrap();
        let decoded: DecodedEnvelope<serde_json::Value> =
            decode_envelope(encoded.as_bytes(), "payment-lapsed").unwrap();
        assert_eq!(decoded.event_id, "evt-1");
        assert_eq!(decoded.order_number, "O-1001");
        assert_eq!(decoded.occurred_at, ts);

        let bad_tz = br#"{"event_id":"e1","event_type":"payment-lapsed","order_number":"O-1","occurred_at":"2026-03-04T08:30:00+01:00","data":{}}"#;
        assert!(decode_envelope::<serde_json::Value>(bad_tz, "payment-lapsed").is_err());
    }
}
