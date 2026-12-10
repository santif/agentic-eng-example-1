//! Billing wire event encoders (6 outgoing) and decoders (4 incoming) matching `contracts/events/*.schema.json`.
//! @implements BIL-R001, BIL-R002, BIL-R003, BIL-R004, FR-GEN-007, ADR-0006

use billing_application::ports::IncomingEvent;
use billing_domain::payment::BillingEvent;
use serde::{Deserialize, Serialize};
use shop_envelope::{EnvelopeError, decode_envelope, encode_envelope};

pub const SUBSCRIBED_TOPICS: &[&str] = &[
    "ordering.order-placed",
    "ordering.order-cancelled",
    "ordering.order-total-finalized",
    "ordering.refund-granted",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EncodedOutboxEvent {
    pub id: String,
    pub topic: &'static str,
    pub key: String,
    pub payload: String,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PaymentAuthorizedData {
    authorized_amount_cents: i64,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PaymentDeclinedData {
    decline_reason: String,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct EmptyData {}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PaymentCapturedData {
    captured_amount_cents: i64,
    released_amount_cents: i64,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PaymentVoidedData {
    released_amount_cents: i64,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PaymentRefundedData {
    refund_reference: String,
    amount_cents: i64,
    cumulative_refunded_cents: i64,
}

/// Encodes a `BillingEvent` into its wire envelope matching `contracts/events/billing.*.schema.json`.
pub fn encode_outgoing(
    event: &BillingEvent,
    event_id: String,
) -> Result<EncodedOutboxEvent, String> {
    match event {
        BillingEvent::PaymentAuthorized {
            order_number,
            authorized_amount_cents,
            occurred_at,
        } => {
            let payload = encode_envelope(
                &event_id,
                "payment-authorized",
                order_number,
                *occurred_at,
                PaymentAuthorizedData {
                    authorized_amount_cents: *authorized_amount_cents,
                },
            )
            .map_err(|e| e.to_string())?;
            Ok(EncodedOutboxEvent {
                id: event_id,
                topic: "billing.payment-authorized",
                key: order_number.clone(),
                payload,
            })
        }
        BillingEvent::PaymentDeclined {
            order_number,
            decline_reason,
            occurred_at,
        } => {
            let payload = encode_envelope(
                &event_id,
                "payment-declined",
                order_number,
                *occurred_at,
                PaymentDeclinedData {
                    decline_reason: decline_reason.clone(),
                },
            )
            .map_err(|e| e.to_string())?;
            Ok(EncodedOutboxEvent {
                id: event_id,
                topic: "billing.payment-declined",
                key: order_number.clone(),
                payload,
            })
        }
        BillingEvent::PaymentLapsed {
            order_number,
            occurred_at,
        } => {
            let payload = encode_envelope(
                &event_id,
                "payment-lapsed",
                order_number,
                *occurred_at,
                EmptyData {},
            )
            .map_err(|e| e.to_string())?;
            Ok(EncodedOutboxEvent {
                id: event_id,
                topic: "billing.payment-lapsed",
                key: order_number.clone(),
                payload,
            })
        }
        BillingEvent::PaymentCaptured {
            order_number,
            captured_amount_cents,
            released_amount_cents,
            occurred_at,
        } => {
            let payload = encode_envelope(
                &event_id,
                "payment-captured",
                order_number,
                *occurred_at,
                PaymentCapturedData {
                    captured_amount_cents: *captured_amount_cents,
                    released_amount_cents: *released_amount_cents,
                },
            )
            .map_err(|e| e.to_string())?;
            Ok(EncodedOutboxEvent {
                id: event_id,
                topic: "billing.payment-captured",
                key: order_number.clone(),
                payload,
            })
        }
        BillingEvent::PaymentVoided {
            order_number,
            released_amount_cents,
            occurred_at,
        } => {
            let payload = encode_envelope(
                &event_id,
                "payment-voided",
                order_number,
                *occurred_at,
                PaymentVoidedData {
                    released_amount_cents: *released_amount_cents,
                },
            )
            .map_err(|e| e.to_string())?;
            Ok(EncodedOutboxEvent {
                id: event_id,
                topic: "billing.payment-voided",
                key: order_number.clone(),
                payload,
            })
        }
        BillingEvent::PaymentRefunded {
            order_number,
            refund_reference,
            amount_cents,
            cumulative_refunded_cents,
            occurred_at,
        } => {
            let payload = encode_envelope(
                &event_id,
                "payment-refunded",
                order_number,
                *occurred_at,
                PaymentRefundedData {
                    refund_reference: refund_reference.clone(),
                    amount_cents: *amount_cents,
                    cumulative_refunded_cents: *cumulative_refunded_cents,
                },
            )
            .map_err(|e| e.to_string())?;
            Ok(EncodedOutboxEvent {
                id: event_id,
                topic: "billing.payment-refunded",
                key: order_number.clone(),
                payload,
            })
        }
    }
}

// --- Incoming Ordering event DTOs (partial consumer view) ---

#[derive(Debug, Deserialize)]
struct OrderPlacedInData {
    customer_id: String,
    maximum_total_cents: i64,
    order_cut_off: String,
}

#[derive(Debug, Deserialize)]
struct OrderCancelledInData {
    #[allow(dead_code)]
    cancellation_reason: String,
}

#[derive(Debug, Deserialize)]
struct OrderTotalFinalizedInData {
    final_total_cents: i64,
}

#[derive(Debug, Deserialize)]
struct RefundGrantedInData {
    refund_reference: String,
    amount_cents: i64,
}

/// Decodes a raw NATS JetStream payload for one of Billing's 4 subscribed topics.
pub fn decode_incoming(topic: &str, raw: &[u8]) -> Result<IncomingEvent, String> {
    match topic {
        "ordering.order-placed" => {
            let env = decode_envelope::<OrderPlacedInData>(raw, "order-placed").map_err(err_msg)?;
            let order_cut_off = clock::parse_rfc3339_utc(&env.data.order_cut_off)
                .ok_or_else(|| format!("invalid order_cut_off: {}", env.data.order_cut_off))?;
            if env.data.customer_id.trim().is_empty() {
                return Err("customer_id blank".to_owned());
            }
            if env.data.maximum_total_cents < 0 {
                return Err("maximum_total_cents must be >= 0".to_owned());
            }
            Ok(IncomingEvent::OrderPlaced {
                event_id: env.event_id,
                order_number: env.order_number,
                customer_id: env.data.customer_id,
                maximum_total_cents: env.data.maximum_total_cents,
                order_cut_off,
            })
        }
        "ordering.order-cancelled" => {
            let env =
                decode_envelope::<OrderCancelledInData>(raw, "order-cancelled").map_err(err_msg)?;
            Ok(IncomingEvent::OrderCancelled {
                event_id: env.event_id,
                order_number: env.order_number,
            })
        }
        "ordering.order-total-finalized" => {
            let env = decode_envelope::<OrderTotalFinalizedInData>(raw, "order-total-finalized")
                .map_err(err_msg)?;
            if env.data.final_total_cents < 0 {
                return Err("final_total_cents must be >= 0".to_owned());
            }
            Ok(IncomingEvent::OrderTotalFinalized {
                event_id: env.event_id,
                order_number: env.order_number,
                final_total_cents: env.data.final_total_cents,
            })
        }
        "ordering.refund-granted" => {
            let env =
                decode_envelope::<RefundGrantedInData>(raw, "refund-granted").map_err(err_msg)?;
            if env.data.refund_reference.trim().is_empty() {
                return Err("refund_reference blank".to_owned());
            }
            if env.data.amount_cents < 1 {
                return Err("amount_cents must be >= 1".to_owned());
            }
            Ok(IncomingEvent::RefundGranted {
                event_id: env.event_id,
                order_number: env.order_number,
                refund_reference: env.data.refund_reference,
                amount_cents: env.data.amount_cents,
            })
        }
        other => Err(format!("unexpected billing topic: {other}")),
    }
}

fn err_msg(e: EnvelopeError) -> String {
    e.to_string()
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use serde_json::Value;

    use super::*;

    fn samples_dir() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../contracts/samples/events")
    }

    fn read_json(name: &str) -> (String, Value) {
        let text = std::fs::read_to_string(samples_dir().join(name)).expect("read sample");
        let val: Value = serde_json::from_str(&text).expect("parse sample json");
        (text, val)
    }

    #[test]
    fn roundtrips_all_six_outgoing_billing_event_samples_losslessly() {
        let ts = |s: &str| clock::parse_rfc3339_utc(s).unwrap();

        let cases = vec![
            (
                "billing.payment-authorized.json",
                "evt-0003",
                BillingEvent::PaymentAuthorized {
                    order_number: "O-1001".to_owned(),
                    authorized_amount_cents: 2491,
                    occurred_at: ts("2026-03-02T10:17:00Z"),
                },
            ),
            (
                "billing.payment-declined.json",
                "evt-0002",
                BillingEvent::PaymentDeclined {
                    order_number: "O-1001".to_owned(),
                    decline_reason: "insufficient funds".to_owned(),
                    occurred_at: ts("2026-03-02T10:17:00Z"),
                },
            ),
            (
                "billing.payment-lapsed.json",
                "evt-0300",
                BillingEvent::PaymentLapsed {
                    order_number: "O-1004".to_owned(),
                    occurred_at: ts("2026-03-03T20:00:00Z"),
                },
            ),
            (
                "billing.payment-captured.json",
                "evt-0007",
                BillingEvent::PaymentCaptured {
                    order_number: "O-1001".to_owned(),
                    captured_amount_cents: 2379,
                    released_amount_cents: 112,
                    occurred_at: ts("2026-03-04T07:40:02Z"),
                },
            ),
            (
                "billing.payment-voided.json",
                "evt-0101",
                BillingEvent::PaymentVoided {
                    order_number: "O-1002".to_owned(),
                    released_amount_cents: 2491,
                    occurred_at: ts("2026-03-03T19:00:01Z"),
                },
            ),
            (
                "billing.payment-refunded.json",
                "evt-0011",
                BillingEvent::PaymentRefunded {
                    order_number: "O-1001".to_owned(),
                    refund_reference: "REF-1".to_owned(),
                    amount_cents: 109,
                    cumulative_refunded_cents: 109,
                    occurred_at: ts("2026-03-05T09:00:01Z"),
                },
            ),
        ];

        for (file, evt_id, evt) in cases {
            let (_, expected) = read_json(file);
            let encoded = encode_outgoing(&evt, evt_id.to_owned()).unwrap();
            assert_eq!(
                serde_json::from_str::<Value>(&encoded.payload).unwrap(),
                expected,
                "mismatch on {file}"
            );
        }
    }

    #[test]
    fn decodes_all_four_incoming_ordering_samples() {
        for topic in SUBSCRIBED_TOPICS {
            let (raw, _) = read_json(&format!("{topic}.json"));
            let decoded = decode_incoming(topic, raw.as_bytes())
                .unwrap_or_else(|e| panic!("failed decoding {topic}: {e}"));
            assert!(!decoded.event_id().is_empty());
        }
    }
}
