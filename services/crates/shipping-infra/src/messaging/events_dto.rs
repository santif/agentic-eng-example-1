//! Shipping wire event encoders (5 outgoing) and decoders (2 incoming) matching `contracts/events/*.schema.json`.
//! @implements SHP-R001, SHP-R002, FR-GEN-007, ADR-0006

use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use shipping_application::ports::IncomingEvent;
use shipping_domain::shipment::{
    DeliveryAddress, Quantity, SellingMethod, ShipmentLine, ShippingEvent,
};
use shop_envelope::{EnvelopeError, decode_envelope, encode_envelope};

pub const SUBSCRIBED_TOPICS: &[&str] = &["ordering.order-confirmed", "ordering.order-cancelled"];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EncodedOutboxEvent {
    pub id: String,
    pub topic: &'static str,
    pub key: String,
    pub payload: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
enum WireQuantity {
    Grams { grams: i32 },
    Pieces { pieces: i32 },
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PickedLineWire {
    product_code: String,
    picked_quantity: WireQuantity,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ShipmentPickedData {
    lines: Vec<PickedLineWire>,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct EmptyData {}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ShipmentDispatchedData {
    carrier_id: String,
    tracking_number: String,
    handed_over_at: String,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ShipmentDeliveredData {
    delivered_at: String,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct DeliveryFailedData {
    failure_reason: String,
}

/// Encodes a `ShippingEvent` into its wire envelope matching `contracts/events/shipping.*.schema.json`.
pub fn encode_outgoing(
    event: &ShippingEvent,
    event_id: String,
) -> Result<EncodedOutboxEvent, String> {
    match event {
        ShippingEvent::ShipmentPicked {
            order_number,
            lines,
            occurred_at,
        } => {
            let data = ShipmentPickedData {
                lines: lines
                    .iter()
                    .map(|(code, qty)| PickedLineWire {
                        product_code: code.clone(),
                        picked_quantity: match qty {
                            Quantity::Grams(g) => WireQuantity::Grams { grams: *g },
                            Quantity::Pieces(p) => WireQuantity::Pieces { pieces: *p },
                        },
                    })
                    .collect(),
            };
            let payload = encode_envelope(
                &event_id,
                "shipment-picked",
                order_number,
                *occurred_at,
                data,
            )
            .map_err(|e| e.to_string())?;
            Ok(EncodedOutboxEvent {
                id: event_id,
                topic: "shipping.shipment-picked",
                key: order_number.clone(),
                payload,
            })
        }
        ShippingEvent::ShipmentUnfulfillable {
            order_number,
            occurred_at,
        } => {
            let payload = encode_envelope(
                &event_id,
                "shipment-unfulfillable",
                order_number,
                *occurred_at,
                EmptyData {},
            )
            .map_err(|e| e.to_string())?;
            Ok(EncodedOutboxEvent {
                id: event_id,
                topic: "shipping.shipment-unfulfillable",
                key: order_number.clone(),
                payload,
            })
        }
        ShippingEvent::ShipmentDispatched {
            order_number,
            carrier_id,
            tracking_number,
            handed_over_at,
            occurred_at,
        } => {
            let data = ShipmentDispatchedData {
                carrier_id: carrier_id.clone(),
                tracking_number: tracking_number.clone(),
                handed_over_at: clock::format_rfc3339_utc(*handed_over_at),
            };
            let payload = encode_envelope(
                &event_id,
                "shipment-dispatched",
                order_number,
                *occurred_at,
                data,
            )
            .map_err(|e| e.to_string())?;
            Ok(EncodedOutboxEvent {
                id: event_id,
                topic: "shipping.shipment-dispatched",
                key: order_number.clone(),
                payload,
            })
        }
        ShippingEvent::ShipmentDelivered {
            order_number,
            delivered_at,
            occurred_at,
        } => {
            let data = ShipmentDeliveredData {
                delivered_at: clock::format_rfc3339_utc(*delivered_at),
            };
            let payload = encode_envelope(
                &event_id,
                "shipment-delivered",
                order_number,
                *occurred_at,
                data,
            )
            .map_err(|e| e.to_string())?;
            Ok(EncodedOutboxEvent {
                id: event_id,
                topic: "shipping.shipment-delivered",
                key: order_number.clone(),
                payload,
            })
        }
        ShippingEvent::DeliveryFailed {
            order_number,
            failure_reason,
            occurred_at,
        } => {
            let data = DeliveryFailedData {
                failure_reason: failure_reason.as_str().to_owned(),
            };
            let payload = encode_envelope(
                &event_id,
                "delivery-failed",
                order_number,
                *occurred_at,
                data,
            )
            .map_err(|e| e.to_string())?;
            Ok(EncodedOutboxEvent {
                id: event_id,
                topic: "shipping.delivery-failed",
                key: order_number.clone(),
                payload,
            })
        }
    }
}

// --- Incoming Ordering event DTOs ---

#[derive(Debug, Deserialize)]
struct WireAddress {
    recipient_name: String,
    street_and_number: String,
    city: String,
    postcode: String,
}

#[derive(Debug, Deserialize)]
struct ConfirmedLineInWire {
    product_code: String,
    product_name: String,
    selling_method: String,
    requested_quantity: WireQuantity,
}

#[derive(Debug, Deserialize)]
struct OrderConfirmedInData {
    delivery_date: String,
    order_cut_off: String,
    delivery_address: WireAddress,
    #[serde(default)]
    delivery_note: Option<String>,
    lines: Vec<ConfirmedLineInWire>,
}

#[derive(Debug, Deserialize)]
struct OrderCancelledInData {
    #[allow(dead_code)]
    cancellation_reason: String,
}

/// Decodes a raw NATS JetStream payload for one of Shipping's 2 subscribed topics.
pub fn decode_incoming(topic: &str, raw: &[u8]) -> Result<IncomingEvent, String> {
    match topic {
        "ordering.order-confirmed" => {
            let env =
                decode_envelope::<OrderConfirmedInData>(raw, "order-confirmed").map_err(err_msg)?;
            let delivery_date = NaiveDate::parse_from_str(&env.data.delivery_date, "%Y-%m-%d")
                .map_err(|e| format!("invalid delivery_date: {e}"))?;
            let order_cut_off = clock::parse_rfc3339_utc(&env.data.order_cut_off)
                .ok_or_else(|| format!("invalid order_cut_off: {}", env.data.order_cut_off))?;

            let mut lines = Vec::with_capacity(env.data.lines.len());
            for l in env.data.lines {
                let selling_method = match l.selling_method.as_str() {
                    "weighed" => SellingMethod::Weighed,
                    "unit" => SellingMethod::Unit,
                    other => return Err(format!("unknown selling_method: {other}")),
                };
                let requested_quantity = match (selling_method, l.requested_quantity) {
                    (SellingMethod::Weighed, WireQuantity::Grams { grams }) if grams >= 1 => {
                        Quantity::Grams(grams)
                    }
                    (SellingMethod::Unit, WireQuantity::Pieces { pieces }) if pieces >= 1 => {
                        Quantity::Pieces(pieces)
                    }
                    _ => return Err(format!("quantity mismatch on line {}", l.product_code)),
                };
                lines.push(ShipmentLine {
                    product_code: l.product_code,
                    product_name: l.product_name,
                    selling_method,
                    requested_quantity,
                    picked_quantity: None,
                });
            }

            Ok(IncomingEvent::OrderConfirmed {
                event_id: env.event_id,
                order_number: env.order_number,
                delivery_date,
                order_cut_off,
                delivery_address: DeliveryAddress {
                    recipient_name: env.data.delivery_address.recipient_name,
                    street_and_number: env.data.delivery_address.street_and_number,
                    city: env.data.delivery_address.city,
                    postcode: env.data.delivery_address.postcode,
                },
                delivery_note: env.data.delivery_note,
                lines,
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
        other => Err(format!("unexpected shipping topic: {other}")),
    }
}

fn err_msg(e: EnvelopeError) -> String {
    e.to_string()
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use serde_json::Value;
    use shipping_domain::shipment::FailureReason;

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
    fn roundtrips_all_five_outgoing_shipping_event_samples_losslessly() {
        let ts = |s: &str| clock::parse_rfc3339_utc(s).unwrap();

        let cases = vec![
            (
                "shipping.shipment-picked.json",
                "evt-0005",
                ShippingEvent::ShipmentPicked {
                    order_number: "O-1001".to_owned(),
                    lines: vec![
                        ("PEAR-CONF".to_owned(), Quantity::Grams(540)),
                        ("APPL-GALA".to_owned(), Quantity::Grams(0)),
                        ("OIL-OLIV-1L".to_owned(), Quantity::Pieces(2)),
                    ],
                    occurred_at: ts("2026-03-04T07:40:00Z"),
                },
            ),
            (
                "shipping.shipment-unfulfillable.json",
                "evt-0400",
                ShippingEvent::ShipmentUnfulfillable {
                    order_number: "O-1005".to_owned(),
                    occurred_at: ts("2026-03-04T07:40:00Z"),
                },
            ),
            (
                "shipping.shipment-dispatched.json",
                "evt-0008",
                ShippingEvent::ShipmentDispatched {
                    order_number: "O-1001".to_owned(),
                    carrier_id: "C-1".to_owned(),
                    tracking_number: "TRACK-22".to_owned(),
                    handed_over_at: ts("2026-03-04T08:30:00Z"),
                    occurred_at: ts("2026-03-04T08:30:00Z"),
                },
            ),
            (
                "shipping.shipment-delivered.json",
                "evt-0009",
                ShippingEvent::ShipmentDelivered {
                    order_number: "O-1001".to_owned(),
                    delivered_at: ts("2026-03-04T11:20:00Z"),
                    occurred_at: ts("2026-03-04T11:20:00Z"),
                },
            ),
            (
                "shipping.delivery-failed.json",
                "evt-0201",
                ShippingEvent::DeliveryFailed {
                    order_number: "O-1003".to_owned(),
                    failure_reason: FailureReason::ParcelLost,
                    occurred_at: ts("2026-03-04T11:20:00Z"),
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
    fn decodes_both_incoming_ordering_samples() {
        for topic in SUBSCRIBED_TOPICS {
            let (raw, _) = read_json(&format!("{topic}.json"));
            let decoded = decode_incoming(topic, raw.as_bytes())
                .unwrap_or_else(|e| panic!("failed decoding {topic}: {e}"));
            assert!(!decoded.event_id().is_empty());
            if let IncomingEvent::OrderConfirmed { delivery_note, .. } = decoded {
                assert_eq!(delivery_note, None);
            }
        }
        let (raw_note, _) = read_json("ordering.order-confirmed-with-note.json");
        let decoded_note = decode_incoming("ordering.order-confirmed", raw_note.as_bytes())
            .expect("decode order-confirmed with note");
        match decoded_note {
            IncomingEvent::OrderConfirmed { delivery_note, .. } => {
                assert_eq!(delivery_note.as_deref(), Some("Leave by the back gate"));
            }
            other => panic!("expected OrderConfirmed, got {other:?}"),
        }
    }
}
