//! Notifications wire event decoders (9 incoming topics) matching `contracts/events/*.schema.json`.
//! @implements NTF-R001, NTF-R002, NTF-R003, NTF-R004, NTF-R005, NTF-R006, NTF-R007, NTF-R008, NTF-R009, ADR-0006

use notifications_application::ports::IncomingEvent;
use notifications_domain::recipient::{FinalizedLineSummary, FinalizedQuantity};
use serde::Deserialize;
use shop_envelope::{EnvelopeError, decode_envelope};

pub const SUBSCRIBED_TOPICS: &[&str] = &[
    "ordering.order-placed",
    "billing.payment-declined",
    "ordering.order-confirmed",
    "ordering.order-cancelled",
    "ordering.order-total-finalized",
    "shipping.shipment-dispatched",
    "shipping.shipment-delivered",
    "ordering.order-undelivered",
    "billing.payment-refunded",
];

#[derive(Debug, Deserialize)]
#[serde(untagged)]
enum WireQuantity {
    Grams { grams: i64 },
    Pieces { pieces: i64 },
}

#[derive(Debug, Deserialize)]
struct OrderPlacedInData {
    customer_email: String,
    estimated_total_cents: i64,
    maximum_total_cents: i64,
    order_cut_off: String,
}

#[derive(Debug, Deserialize)]
struct PaymentDeclinedInData {
    decline_reason: String,
}

#[derive(Debug, Deserialize)]
struct OrderConfirmedInData {}

#[derive(Debug, Deserialize)]
struct OrderCancelledInData {
    cancellation_reason: String,
}

#[derive(Debug, Deserialize)]
struct FinalizedLineInWire {
    product_code: String,
    picked_quantity: WireQuantity,
    final_amount_cents: i64,
}

#[derive(Debug, Deserialize)]
struct OrderTotalFinalizedInData {
    lines: Vec<FinalizedLineInWire>,
    final_total_cents: i64,
}

#[derive(Debug, Deserialize)]
struct ShipmentDispatchedInData {
    carrier_id: String,
    tracking_number: String,
}

#[derive(Debug, Deserialize)]
struct ShipmentDeliveredInData {
    delivered_at: String,
}

#[derive(Debug, Deserialize)]
struct UndeliveredRefundIn {
    amount_cents: i64,
}

#[derive(Debug, Deserialize)]
struct OrderUndeliveredInData {
    failure_reason: String,
    refund: Option<UndeliveredRefundIn>,
}

#[derive(Debug, Deserialize)]
struct PaymentRefundedInData {
    amount_cents: i64,
}

/// Decodes a raw NATS JetStream payload for one of Notifications' 9 subscribed topics.
pub fn decode_incoming(topic: &str, raw: &[u8]) -> Result<IncomingEvent, String> {
    match topic {
        "ordering.order-placed" => {
            let env = decode_envelope::<OrderPlacedInData>(raw, "order-placed").map_err(err_msg)?;
            let order_cut_off = clock::parse_rfc3339_utc(&env.data.order_cut_off)
                .ok_or_else(|| format!("invalid order_cut_off: {}", env.data.order_cut_off))?;
            if env.data.customer_email.trim().is_empty() {
                return Err("customer_email blank".to_owned());
            }
            Ok(IncomingEvent::OrderPlaced {
                event_id: env.event_id,
                order_number: env.order_number,
                customer_email: env.data.customer_email,
                estimated_total_cents: env.data.estimated_total_cents,
                maximum_total_cents: env.data.maximum_total_cents,
                order_cut_off,
                occurred_at: env.occurred_at,
            })
        }
        "billing.payment-declined" => {
            let env = decode_envelope::<PaymentDeclinedInData>(raw, "payment-declined")
                .map_err(err_msg)?;
            Ok(IncomingEvent::PaymentDeclined {
                event_id: env.event_id,
                order_number: env.order_number,
                decline_reason: env.data.decline_reason,
                occurred_at: env.occurred_at,
            })
        }
        "ordering.order-confirmed" => {
            let env =
                decode_envelope::<OrderConfirmedInData>(raw, "order-confirmed").map_err(err_msg)?;
            Ok(IncomingEvent::OrderConfirmed {
                event_id: env.event_id,
                order_number: env.order_number,
                occurred_at: env.occurred_at,
            })
        }
        "ordering.order-cancelled" => {
            let env =
                decode_envelope::<OrderCancelledInData>(raw, "order-cancelled").map_err(err_msg)?;
            Ok(IncomingEvent::OrderCancelled {
                event_id: env.event_id,
                order_number: env.order_number,
                cancellation_reason: env.data.cancellation_reason,
                occurred_at: env.occurred_at,
            })
        }
        "ordering.order-total-finalized" => {
            let env = decode_envelope::<OrderTotalFinalizedInData>(raw, "order-total-finalized")
                .map_err(err_msg)?;
            let mut lines = Vec::with_capacity(env.data.lines.len());
            for l in env.data.lines {
                let picked_quantity = match l.picked_quantity {
                    WireQuantity::Grams { grams } if grams >= 0 => FinalizedQuantity::Grams(grams),
                    WireQuantity::Pieces { pieces } if pieces >= 0 => {
                        FinalizedQuantity::Pieces(pieces)
                    }
                    _ => return Err("negative picked_quantity".to_owned()),
                };
                lines.push(FinalizedLineSummary {
                    product_code: l.product_code,
                    picked_quantity,
                    final_amount_cents: l.final_amount_cents,
                });
            }
            Ok(IncomingEvent::OrderTotalFinalized {
                event_id: env.event_id,
                order_number: env.order_number,
                lines,
                final_total_cents: env.data.final_total_cents,
                occurred_at: env.occurred_at,
            })
        }
        "shipping.shipment-dispatched" => {
            let env = decode_envelope::<ShipmentDispatchedInData>(raw, "shipment-dispatched")
                .map_err(err_msg)?;
            Ok(IncomingEvent::ShipmentDispatched {
                event_id: env.event_id,
                order_number: env.order_number,
                carrier_id: env.data.carrier_id,
                tracking_number: env.data.tracking_number,
                occurred_at: env.occurred_at,
            })
        }
        "shipping.shipment-delivered" => {
            let env = decode_envelope::<ShipmentDeliveredInData>(raw, "shipment-delivered")
                .map_err(err_msg)?;
            let delivered_at = clock::parse_rfc3339_utc(&env.data.delivered_at)
                .ok_or_else(|| format!("invalid delivered_at: {}", env.data.delivered_at))?;
            Ok(IncomingEvent::ShipmentDelivered {
                event_id: env.event_id,
                order_number: env.order_number,
                delivered_at,
                occurred_at: env.occurred_at,
            })
        }
        "ordering.order-undelivered" => {
            let env = decode_envelope::<OrderUndeliveredInData>(raw, "order-undelivered")
                .map_err(err_msg)?;
            Ok(IncomingEvent::OrderUndelivered {
                event_id: env.event_id,
                order_number: env.order_number,
                failure_reason: env.data.failure_reason,
                refund_amount_cents: env.data.refund.map(|r| r.amount_cents),
                occurred_at: env.occurred_at,
            })
        }
        "billing.payment-refunded" => {
            let env = decode_envelope::<PaymentRefundedInData>(raw, "payment-refunded")
                .map_err(err_msg)?;
            Ok(IncomingEvent::PaymentRefunded {
                event_id: env.event_id,
                order_number: env.order_number,
                amount_cents: env.data.amount_cents,
                occurred_at: env.occurred_at,
            })
        }
        other => Err(format!("unexpected notifications topic: {other}")),
    }
}

fn err_msg(e: EnvelopeError) -> String {
    e.to_string()
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    fn samples_dir() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../contracts/samples/events")
    }

    #[test]
    fn decodes_all_nine_incoming_notification_event_samples() {
        for topic in SUBSCRIBED_TOPICS {
            let raw = std::fs::read(samples_dir().join(format!("{topic}.json"))).unwrap();
            let decoded = decode_incoming(topic, &raw)
                .unwrap_or_else(|e| panic!("failed decoding {topic}: {e}"));
            assert!(!decoded.event_id().is_empty());
        }
        // Notifications must stay backwards-compatible when ordering.order-confirmed carries optional delivery_note
        let raw_note =
            std::fs::read(samples_dir().join("ordering.order-confirmed-with-note.json")).unwrap();
        let decoded_note = decode_incoming("ordering.order-confirmed", &raw_note)
            .expect("decode order-confirmed with optional delivery_note");
        assert!(!decoded_note.event_id().is_empty());
    }
}
