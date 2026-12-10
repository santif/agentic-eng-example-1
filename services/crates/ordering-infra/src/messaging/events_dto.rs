//! Ordering wire event encoders (6 outgoing) and decoders (11 incoming) matching `contracts/events/*.schema.json`.
//! @implements ORD-R001, ORD-R002, ORD-R003, ORD-R004, ORD-R005, ORD-R006, ORD-R007, ORD-R008, ORD-R009, FR-GEN-007, ADR-0006

use chrono::DateTime;
use ordering_application::ports::IncomingEvent;
use ordering_domain::order::{Order, OrderingEvent};
use ordering_domain::types::{
    DeliveryAddress, FailureReason, PickedQuantity, RefundCause, RefundReason, RequestedQuantity,
};
use serde::{Deserialize, Serialize};
use shop_envelope::{EnvelopeError, decode_envelope, encode_envelope};

pub const SUBSCRIBED_TOPICS: &[&str] = &[
    "billing.payment-authorized",
    "billing.payment-declined",
    "billing.payment-lapsed",
    "billing.payment-captured",
    "billing.payment-voided",
    "billing.payment-refunded",
    "shipping.shipment-picked",
    "shipping.shipment-unfulfillable",
    "shipping.shipment-dispatched",
    "shipping.shipment-delivered",
    "shipping.delivery-failed",
];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
enum WireQuantity {
    Grams { grams: i64 },
    Pieces { pieces: i64 },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct WireAddress {
    recipient_name: String,
    street_and_number: String,
    city: String,
    postcode: String,
}

impl From<&DeliveryAddress> for WireAddress {
    fn from(a: &DeliveryAddress) -> Self {
        Self {
            recipient_name: a.recipient_name.clone(),
            street_and_number: a.street_and_number.clone(),
            city: a.city.clone(),
            postcode: a.postcode.clone(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct PlacedLineWire {
    product_code: String,
    product_name: String,
    selling_method: String,
    requested_quantity: WireQuantity,
    agreed_price_cents: i64,
    estimated_amount_cents: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct OrderPlacedData {
    customer_id: String,
    customer_email: String,
    delivery_date: String,
    order_cut_off: String,
    delivery_address: WireAddress,
    lines: Vec<PlacedLineWire>,
    delivery_fee_cents: i64,
    estimated_total_cents: i64,
    maximum_total_cents: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ConfirmedLineWire {
    product_code: String,
    product_name: String,
    selling_method: String,
    requested_quantity: WireQuantity,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct OrderConfirmedData {
    delivery_date: String,
    order_cut_off: String,
    delivery_address: WireAddress,
    #[serde(skip_serializing_if = "Option::is_none")]
    delivery_note: Option<String>,
    lines: Vec<ConfirmedLineWire>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct OrderCancelledData {
    cancellation_reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct FinalizedLineWire {
    product_code: String,
    picked_quantity: WireQuantity,
    final_amount_cents: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct OrderTotalFinalizedData {
    lines: Vec<FinalizedLineWire>,
    delivery_fee_cents: i64,
    final_merchandise_total_cents: i64,
    final_total_cents: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct UndeliveredRefundWire {
    reference: String,
    amount_cents: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct OrderUndeliveredData {
    failure_reason: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    refund: Option<UndeliveredRefundWire>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct RefundGrantedData {
    refund_reference: String,
    amount_cents: i64,
    cause: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    product_code: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    refund_reason: Option<String>,
}

/// Encoded outbox entry ready for `ordering.outbox`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EncodedOutboxEvent {
    pub id: String,
    pub topic: &'static str,
    pub key: String,
    pub payload: String,
}

/// Encodes an `OrderingEvent` into its wire envelope matching `contracts/events/ordering.*.schema.json`.
pub fn encode_outgoing(
    event: &OrderingEvent,
    event_id: String,
) -> Result<EncodedOutboxEvent, String> {
    match event {
        OrderingEvent::OrderPlaced {
            order,
            customer_email,
        } => {
            let data = OrderPlacedData {
                customer_id: order.customer_id.clone(),
                customer_email: customer_email.clone(),
                delivery_date: order.delivery_date.format("%Y-%m-%d").to_string(),
                order_cut_off: clock::format_rfc3339_utc(order.order_cut_off),
                delivery_address: WireAddress::from(&order.delivery_address),
                lines: order
                    .lines
                    .iter()
                    .map(|l| PlacedLineWire {
                        product_code: l.product_code.clone(),
                        product_name: l.product_name.clone(),
                        selling_method: l.selling_method.as_str().to_owned(),
                        requested_quantity: match l.requested_quantity {
                            RequestedQuantity::Grams(g) => WireQuantity::Grams {
                                grams: i64::from(g),
                            },
                            RequestedQuantity::Pieces(p) => WireQuantity::Pieces {
                                pieces: i64::from(p),
                            },
                        },
                        agreed_price_cents: l.agreed_price_cents,
                        estimated_amount_cents: l.estimated_amount_cents,
                    })
                    .collect(),
                delivery_fee_cents: order.delivery_fee_cents,
                estimated_total_cents: order.estimated_total_cents,
                maximum_total_cents: order.maximum_total_cents,
            };
            let payload = encode_envelope(
                &event_id,
                "order-placed",
                &order.order_number,
                order.placed_at,
                data,
            )
            .map_err(|e| e.to_string())?;
            Ok(EncodedOutboxEvent {
                id: event_id,
                topic: "ordering.order-placed",
                key: order.order_number.clone(),
                payload,
            })
        }
        OrderingEvent::OrderConfirmed { order } => {
            let occurred_at = confirmed_occurred_at(order);
            let data = OrderConfirmedData {
                delivery_date: order.delivery_date.format("%Y-%m-%d").to_string(),
                order_cut_off: clock::format_rfc3339_utc(order.order_cut_off),
                delivery_address: WireAddress::from(&order.delivery_address),
                delivery_note: order.delivery_note.clone(),
                lines: order
                    .lines
                    .iter()
                    .map(|l| ConfirmedLineWire {
                        product_code: l.product_code.clone(),
                        product_name: l.product_name.clone(),
                        selling_method: l.selling_method.as_str().to_owned(),
                        requested_quantity: match l.requested_quantity {
                            RequestedQuantity::Grams(g) => WireQuantity::Grams {
                                grams: i64::from(g),
                            },
                            RequestedQuantity::Pieces(p) => WireQuantity::Pieces {
                                pieces: i64::from(p),
                            },
                        },
                    })
                    .collect(),
            };
            let payload = encode_envelope(
                &event_id,
                "order-confirmed",
                &order.order_number,
                occurred_at,
                data,
            )
            .map_err(|e| e.to_string())?;
            Ok(EncodedOutboxEvent {
                id: event_id,
                topic: "ordering.order-confirmed",
                key: order.order_number.clone(),
                payload,
            })
        }
        OrderingEvent::OrderCancelled {
            order_number,
            reason,
            occurred_at,
        } => {
            let data = OrderCancelledData {
                cancellation_reason: reason.as_str().to_owned(),
            };
            let payload = encode_envelope(
                &event_id,
                "order-cancelled",
                order_number,
                *occurred_at,
                data,
            )
            .map_err(|e| e.to_string())?;
            Ok(EncodedOutboxEvent {
                id: event_id,
                topic: "ordering.order-cancelled",
                key: order_number.clone(),
                payload,
            })
        }
        OrderingEvent::OrderTotalFinalized { order, occurred_at } => {
            let (final_merchandise_total_cents, final_total_cents) = match order.stage {
                ordering_domain::order::OrderStage::Finalized {
                    final_merchandise_total_cents,
                    final_total_cents,
                    ..
                }
                | ordering_domain::order::OrderStage::Dispatched {
                    final_merchandise_total_cents,
                    final_total_cents,
                    ..
                }
                | ordering_domain::order::OrderStage::Delivered {
                    final_merchandise_total_cents,
                    final_total_cents,
                    ..
                }
                | ordering_domain::order::OrderStage::Undelivered {
                    final_merchandise_total_cents,
                    final_total_cents,
                    ..
                } => (final_merchandise_total_cents, final_total_cents),
                _ => (0, 0),
            };
            let data = OrderTotalFinalizedData {
                lines: order
                    .lines
                    .iter()
                    .map(|l| FinalizedLineWire {
                        product_code: l.product_code.clone(),
                        picked_quantity: match l.picked_quantity {
                            Some(PickedQuantity::Grams(g)) => WireQuantity::Grams { grams: g },
                            Some(PickedQuantity::Pieces(p)) => WireQuantity::Pieces { pieces: p },
                            None => match l.requested_quantity {
                                RequestedQuantity::Grams(_) => WireQuantity::Grams { grams: 0 },
                                RequestedQuantity::Pieces(_) => WireQuantity::Pieces { pieces: 0 },
                            },
                        },
                        final_amount_cents: l.final_amount_cents.unwrap_or(0),
                    })
                    .collect(),
                delivery_fee_cents: order.delivery_fee_cents,
                final_merchandise_total_cents,
                final_total_cents,
            };
            let payload = encode_envelope(
                &event_id,
                "order-total-finalized",
                &order.order_number,
                *occurred_at,
                data,
            )
            .map_err(|e| e.to_string())?;
            Ok(EncodedOutboxEvent {
                id: event_id,
                topic: "ordering.order-total-finalized",
                key: order.order_number.clone(),
                payload,
            })
        }
        OrderingEvent::OrderUndelivered {
            order_number,
            failure_reason,
            delivery_refund,
            occurred_at,
        } => {
            let data = OrderUndeliveredData {
                failure_reason: failure_reason.as_str().to_owned(),
                refund: delivery_refund.as_ref().map(|(reference, amount_cents)| {
                    UndeliveredRefundWire {
                        reference: reference.clone(),
                        amount_cents: *amount_cents,
                    }
                }),
            };
            let payload = encode_envelope(
                &event_id,
                "order-undelivered",
                order_number,
                *occurred_at,
                data,
            )
            .map_err(|e| e.to_string())?;
            Ok(EncodedOutboxEvent {
                id: event_id,
                topic: "ordering.order-undelivered",
                key: order_number.clone(),
                payload,
            })
        }
        OrderingEvent::RefundGranted {
            order_number,
            refund,
            occurred_at,
        } => {
            let (cause, product_code, refund_reason) = match &refund.cause {
                RefundCause::DeliveryRefund => ("delivery-refund".to_owned(), None, None),
                RefundCause::LineRefund {
                    product_code,
                    reason,
                } => (
                    "line-refund".to_owned(),
                    Some(product_code.clone()),
                    Some(refund_reason_str(*reason).to_owned()),
                ),
            };
            let data = RefundGrantedData {
                refund_reference: refund.reference.clone(),
                amount_cents: refund.amount_cents,
                cause,
                product_code,
                refund_reason,
            };
            let payload = encode_envelope(
                &event_id,
                "refund-granted",
                order_number,
                *occurred_at,
                data,
            )
            .map_err(|e| e.to_string())?;
            Ok(EncodedOutboxEvent {
                id: event_id,
                topic: "ordering.refund-granted",
                key: order_number.clone(),
                payload,
            })
        }
    }
}

fn confirmed_occurred_at(order: &Order) -> DateTime<chrono::Utc> {
    match order.stage {
        ordering_domain::order::OrderStage::Confirmed { confirmed_at } => confirmed_at,
        _ => order.placed_at,
    }
}

fn refund_reason_str(reason: RefundReason) -> &'static str {
    reason.as_str()
}

// --- Incoming event DTOs ---

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct PaymentAuthorizedInData {
    authorized_amount_cents: i64,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct PaymentDeclinedInData {
    decline_reason: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct EmptyData {}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct PaymentCapturedInData {
    captured_amount_cents: i64,
    released_amount_cents: i64,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct PaymentVoidedInData {
    released_amount_cents: i64,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct PaymentRefundedInData {
    refund_reference: String,
    #[allow(dead_code)]
    amount_cents: i64,
    #[allow(dead_code)]
    cumulative_refunded_cents: i64,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct PickedLineInWire {
    product_code: String,
    picked_quantity: WireQuantity,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ShipmentPickedInData {
    lines: Vec<PickedLineInWire>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ShipmentDispatchedInData {
    carrier_id: String,
    tracking_number: String,
    handed_over_at: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ShipmentDeliveredInData {
    delivered_at: String,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct DeliveryFailedInData {
    failure_reason: String,
}

/// Decodes a raw NATS JetStream payload for one of Ordering's 11 subscribed topics.
pub fn decode_incoming(topic: &str, raw: &[u8]) -> Result<IncomingEvent, String> {
    match topic {
        "billing.payment-authorized" => {
            let env = decode_envelope::<PaymentAuthorizedInData>(raw, "payment-authorized")
                .map_err(err_msg)?;
            if env.data.authorized_amount_cents < 0 {
                return Err("authorized_amount_cents must be >= 0".to_owned());
            }
            Ok(IncomingEvent::PaymentAuthorized {
                event_id: env.event_id,
                order_number: env.order_number,
                authorized_cents: env.data.authorized_amount_cents,
                occurred_at: env.occurred_at,
            })
        }
        "billing.payment-declined" => {
            let env = decode_envelope::<PaymentDeclinedInData>(raw, "payment-declined")
                .map_err(err_msg)?;
            if env.data.decline_reason.trim().is_empty() {
                return Err("decline_reason must not be blank".to_owned());
            }
            Ok(IncomingEvent::PaymentDeclined {
                event_id: env.event_id,
                order_number: env.order_number,
                reason: env.data.decline_reason,
                occurred_at: env.occurred_at,
            })
        }
        "billing.payment-lapsed" => {
            let env = decode_envelope::<EmptyData>(raw, "payment-lapsed").map_err(err_msg)?;
            Ok(IncomingEvent::PaymentLapsed {
                event_id: env.event_id,
                order_number: env.order_number,
                occurred_at: env.occurred_at,
            })
        }
        "billing.payment-captured" => {
            let env = decode_envelope::<PaymentCapturedInData>(raw, "payment-captured")
                .map_err(err_msg)?;
            if env.data.captured_amount_cents < 0 || env.data.released_amount_cents < 0 {
                return Err("captured/released amounts must be >= 0".to_owned());
            }
            Ok(IncomingEvent::PaymentCaptured {
                event_id: env.event_id,
                order_number: env.order_number,
                captured_cents: env.data.captured_amount_cents,
                released_cents: env.data.released_amount_cents,
                occurred_at: env.occurred_at,
            })
        }
        "billing.payment-voided" => {
            let env =
                decode_envelope::<PaymentVoidedInData>(raw, "payment-voided").map_err(err_msg)?;
            if env.data.released_amount_cents < 0 {
                return Err("released_amount_cents must be >= 0".to_owned());
            }
            Ok(IncomingEvent::PaymentVoided {
                event_id: env.event_id,
                order_number: env.order_number,
                released_cents: env.data.released_amount_cents,
                occurred_at: env.occurred_at,
            })
        }
        "billing.payment-refunded" => {
            let env = decode_envelope::<PaymentRefundedInData>(raw, "payment-refunded")
                .map_err(err_msg)?;
            if env.data.refund_reference.trim().is_empty() {
                return Err("refund_reference must not be blank".to_owned());
            }
            Ok(IncomingEvent::PaymentRefunded {
                event_id: env.event_id,
                order_number: env.order_number,
                refund_reference: env.data.refund_reference,
                occurred_at: env.occurred_at,
            })
        }
        "shipping.shipment-picked" => {
            let env =
                decode_envelope::<ShipmentPickedInData>(raw, "shipment-picked").map_err(err_msg)?;
            let mut lines = Vec::with_capacity(env.data.lines.len());
            for l in env.data.lines {
                if l.product_code.trim().is_empty() {
                    return Err("picked line product_code blank".to_owned());
                }
                let qty = match l.picked_quantity {
                    WireQuantity::Grams { grams } if grams >= 0 => PickedQuantity::Grams(grams),
                    WireQuantity::Pieces { pieces } if pieces >= 0 => {
                        PickedQuantity::Pieces(pieces)
                    }
                    _ => return Err("picked quantity must be >= 0".to_owned()),
                };
                lines.push((l.product_code, qty));
            }
            Ok(IncomingEvent::ShipmentPicked {
                event_id: env.event_id,
                order_number: env.order_number,
                lines,
                occurred_at: env.occurred_at,
            })
        }
        "shipping.shipment-unfulfillable" => {
            let env =
                decode_envelope::<EmptyData>(raw, "shipment-unfulfillable").map_err(err_msg)?;
            Ok(IncomingEvent::ShipmentUnfulfillable {
                event_id: env.event_id,
                order_number: env.order_number,
                occurred_at: env.occurred_at,
            })
        }
        "shipping.shipment-dispatched" => {
            let env = decode_envelope::<ShipmentDispatchedInData>(raw, "shipment-dispatched")
                .map_err(err_msg)?;
            let handed_over_at = clock::parse_rfc3339_utc(&env.data.handed_over_at)
                .ok_or_else(|| format!("invalid handed_over_at: {}", env.data.handed_over_at))?;
            Ok(IncomingEvent::ShipmentDispatched {
                event_id: env.event_id,
                order_number: env.order_number,
                carrier_id: env.data.carrier_id,
                tracking_number: env.data.tracking_number,
                handed_over_at,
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
        "shipping.delivery-failed" => {
            let env =
                decode_envelope::<DeliveryFailedInData>(raw, "delivery-failed").map_err(err_msg)?;
            let failure_reason = match env.data.failure_reason.as_str() {
                "recipient-absent" => FailureReason::RecipientAbsent,
                "parcel-damaged" => FailureReason::ParcelDamaged,
                "parcel-lost" => FailureReason::ParcelLost,
                other => return Err(format!("unknown failure_reason: {other}")),
            };
            Ok(IncomingEvent::DeliveryFailed {
                event_id: env.event_id,
                order_number: env.order_number,
                failure_reason,
                occurred_at: env.occurred_at,
            })
        }
        other => Err(format!("unexpected ordering topic: {other}")),
    }
}

fn err_msg(e: EnvelopeError) -> String {
    e.to_string()
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use chrono::NaiveDate;
    use ordering_domain::order::{Order, OrderLine, OrderStage};
    use ordering_domain::types::{
        CancellationReason, PaymentDisplayStatus, PaymentFacts, RefundRecord, RefundStage,
        SellingMethod,
    };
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
    fn roundtrips_all_six_outgoing_ordering_event_samples_losslessly() {
        let ts = |s: &str| clock::parse_rfc3339_utc(s).unwrap();
        let delivery_date = NaiveDate::parse_from_str("2026-03-04", "%Y-%m-%d").unwrap();
        let addr = DeliveryAddress {
            recipient_name: "Ada Lovelace".to_owned(),
            street_and_number: "12 High St".to_owned(),
            city: "London".to_owned(),
            postcode: "SW1A 1AA".to_owned(),
        };
        let lines = vec![
            OrderLine {
                product_code: "PEAR-CONF".to_owned(),
                product_name: "Conference pears".to_owned(),
                selling_method: SellingMethod::Weighed,
                requested_quantity: RequestedQuantity::Grams(500),
                agreed_price_cents: 201,
                estimated_amount_cents: 101,
                picked_quantity: Some(PickedQuantity::Grams(540)),
                final_amount_cents: Some(109),
            },
            OrderLine {
                product_code: "APPL-GALA".to_owned(),
                product_name: "Gala apples".to_owned(),
                selling_method: SellingMethod::Weighed,
                requested_quantity: RequestedQuantity::Grams(500),
                agreed_price_cents: 201,
                estimated_amount_cents: 100,
                picked_quantity: Some(PickedQuantity::Grams(0)),
                final_amount_cents: Some(0),
            },
            OrderLine {
                product_code: "OIL-OLIV-1L".to_owned(),
                product_name: "Olive oil, 1 litre".to_owned(),
                selling_method: SellingMethod::Unit,
                requested_quantity: RequestedQuantity::Pieces(2),
                agreed_price_cents: 890,
                estimated_amount_cents: 1780,
                picked_quantity: Some(PickedQuantity::Pieces(2)),
                final_amount_cents: Some(1780),
            },
        ];
        let base_order = Order {
            order_number: "O-1001".to_owned(),
            version: 1,
            stage: OrderStage::AwaitingPayment,
            customer_id: "CUST-1".to_owned(),
            placed_at: ts("2026-03-02T10:15:00Z"),
            delivery_date,
            delivery_address: addr,
            delivery_note: None,
            order_cut_off: ts("2026-03-03T20:00:00Z"),
            lines: lines.clone(),
            delivery_fee_cents: 490,
            estimated_merchandise_total_cents: 1981,
            estimated_total_cents: 2471,
            maximum_merchandise_total_cents: 2001,
            maximum_total_cents: 2491,
            payment: PaymentFacts {
                status: PaymentDisplayStatus::Open,
                latest_decline_reason: None,
                authorized_cents: None,
                captured_cents: None,
                released_cents: None,
            },
            refunds: Vec::new(),
            history: Vec::new(),
        };

        // 1. ordering.order-placed
        let (_, expected) = read_json("ordering.order-placed.json");
        let encoded = encode_outgoing(
            &OrderingEvent::OrderPlaced {
                order: base_order.clone(),
                customer_email: "ada@example.com".to_owned(),
            },
            "evt-0001".to_owned(),
        )
        .unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(&encoded.payload).unwrap(),
            expected
        );

        // 2. ordering.order-confirmed (without delivery_note)
        let (_, expected) = read_json("ordering.order-confirmed.json");
        let mut confirmed = base_order.clone();
        confirmed.stage = OrderStage::Confirmed {
            confirmed_at: ts("2026-03-02T10:17:01Z"),
        };
        let encoded = encode_outgoing(
            &OrderingEvent::OrderConfirmed {
                order: confirmed.clone(),
            },
            "evt-0004".to_owned(),
        )
        .unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(&encoded.payload).unwrap(),
            expected
        );

        // 2b. ordering.order-confirmed-with-note (with optional delivery_note)
        let (_, expected_note) = read_json("ordering.order-confirmed-with-note.json");
        let mut confirmed_note = confirmed;
        confirmed_note.delivery_note = Some("Leave by the back gate".to_owned());
        let encoded_note = encode_outgoing(
            &OrderingEvent::OrderConfirmed {
                order: confirmed_note,
            },
            "evt-0004-note".to_owned(),
        )
        .unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(&encoded_note.payload).unwrap(),
            expected_note
        );

        // 3. ordering.order-cancelled
        let (_, expected) = read_json("ordering.order-cancelled.json");
        let encoded = encode_outgoing(
            &OrderingEvent::OrderCancelled {
                order_number: "O-1002".to_owned(),
                reason: CancellationReason::CustomerRequest,
                occurred_at: ts("2026-03-03T19:00:00Z"),
            },
            "evt-0100".to_owned(),
        )
        .unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(&encoded.payload).unwrap(),
            expected
        );

        // 4. ordering.order-total-finalized
        let (_, expected) = read_json("ordering.order-total-finalized.json");
        let mut finalized = base_order.clone();
        finalized.stage = OrderStage::Finalized {
            confirmed_at: ts("2026-03-02T10:17:01Z"),
            final_merchandise_total_cents: 1889,
            final_total_cents: 2379,
        };
        let encoded = encode_outgoing(
            &OrderingEvent::OrderTotalFinalized {
                order: finalized,
                occurred_at: ts("2026-03-04T07:40:01Z"),
            },
            "evt-0006".to_owned(),
        )
        .unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(&encoded.payload).unwrap(),
            expected
        );

        // 5. ordering.order-undelivered
        let (_, expected) = read_json("ordering.order-undelivered.json");
        let encoded = encode_outgoing(
            &OrderingEvent::OrderUndelivered {
                order_number: "O-1003".to_owned(),
                failure_reason: FailureReason::ParcelLost,
                delivery_refund: Some(("REF-2".to_owned(), 2379)),
                occurred_at: ts("2026-03-04T11:20:01Z"),
            },
            "evt-0200".to_owned(),
        )
        .unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(&encoded.payload).unwrap(),
            expected
        );

        // 6. ordering.refund-granted
        let (_, expected) = read_json("ordering.refund-granted.json");
        let encoded = encode_outgoing(
            &OrderingEvent::RefundGranted {
                order_number: "O-1001".to_owned(),
                refund: RefundRecord {
                    reference: "REF-1".to_owned(),
                    amount_cents: 109,
                    cause: RefundCause::LineRefund {
                        product_code: "PEAR-CONF".to_owned(),
                        reason: RefundReason::PoorQuality,
                    },
                    granted_at: ts("2026-03-05T09:00:00Z"),
                    stage: RefundStage::Granted,
                },
                occurred_at: ts("2026-03-05T09:00:00Z"),
            },
            "evt-0010".to_owned(),
        )
        .unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(&encoded.payload).unwrap(),
            expected
        );
    }

    #[test]
    fn decodes_all_eleven_incoming_billing_and_shipping_event_samples() {
        for topic in SUBSCRIBED_TOPICS {
            let (raw, _) = read_json(&format!("{topic}.json"));
            let decoded = decode_incoming(topic, raw.as_bytes())
                .unwrap_or_else(|e| panic!("failed decoding {topic}: {e}"));
            assert!(!decoded.event_id().is_empty());
            assert!(!decoded.order_number().is_empty());
        }
    }
}
