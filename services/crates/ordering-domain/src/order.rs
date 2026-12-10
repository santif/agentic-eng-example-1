//! Ordering order aggregate, stage-typed state machine, and pure decision functions.
//! @implements BR-ORD-002, BR-ORD-003, BR-ORD-004, BR-ORD-008, BR-ORD-013, BR-ORD-017, BR-ORD-018, BR-ORD-019, BR-ORD-020, BR-ORD-021, BR-ORD-027, BR-GEN-002, UC-001, UC-003, UC-009, UC-010, ORD-R001, ORD-R002, ORD-R003, ORD-R004, ORD-R005, ORD-R006, ORD-R007, ORD-R008, ORD-R009

use std::collections::{HashMap, HashSet};

use chrono::{DateTime, Duration, NaiveDate, Utc};

use crate::pricing;
use crate::types::{
    CancellationReason, DeliveryAddress, FailureReason, HistoryEntry, OfferStatus,
    PaymentDisplayStatus, PaymentFacts, PickedQuantity, Product, RefundCause, RefundReason,
    RefundRecord, RefundStage, RequestedQuantity, SellingMethod, blank_address_fields,
    is_valid_requested_pieces, is_valid_requested_weight,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OrderLineInput {
    pub product_code: String,
    pub requested_quantity: RequestedQuantity,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OrderLine {
    pub product_code: String,
    pub product_name: String,
    pub selling_method: SellingMethod,
    pub requested_quantity: RequestedQuantity,
    pub agreed_price_cents: i64,
    pub estimated_amount_cents: i64,
    pub picked_quantity: Option<PickedQuantity>,
    pub final_amount_cents: Option<i64>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OrderStage {
    AwaitingPayment,
    Confirmed {
        confirmed_at: DateTime<Utc>,
    },
    Finalized {
        confirmed_at: DateTime<Utc>,
        final_merchandise_total_cents: i64,
        final_total_cents: i64,
    },
    Dispatched {
        confirmed_at: DateTime<Utc>,
        final_merchandise_total_cents: i64,
        final_total_cents: i64,
        carrier_id: String,
        tracking_number: String,
        handed_over_at: DateTime<Utc>,
    },
    Delivered {
        confirmed_at: DateTime<Utc>,
        final_merchandise_total_cents: i64,
        final_total_cents: i64,
        carrier_id: String,
        tracking_number: String,
        handed_over_at: DateTime<Utc>,
        delivered_at: DateTime<Utc>,
    },
    Undelivered {
        confirmed_at: DateTime<Utc>,
        final_merchandise_total_cents: i64,
        final_total_cents: i64,
        carrier_id: String,
        tracking_number: String,
        handed_over_at: DateTime<Utc>,
        failure_reason: FailureReason,
    },
    Cancelled {
        reason: CancellationReason,
        cancelled_at: DateTime<Utc>,
    },
}

impl OrderStage {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::AwaitingPayment => "awaiting-payment",
            Self::Confirmed { .. } => "confirmed",
            Self::Finalized { .. } => "finalized",
            Self::Dispatched { .. } => "dispatched",
            Self::Delivered { .. } => "delivered",
            Self::Undelivered { .. } => "undelivered",
            Self::Cancelled { .. } => "cancelled",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Order {
    pub order_number: String,
    pub version: i32,
    pub customer_id: String,
    pub placed_at: DateTime<Utc>,
    pub delivery_date: NaiveDate,
    pub delivery_address: DeliveryAddress,
    pub delivery_note: Option<String>,
    pub order_cut_off: DateTime<Utc>,
    pub lines: Vec<OrderLine>,
    pub delivery_fee_cents: i64,
    pub estimated_merchandise_total_cents: i64,
    pub estimated_total_cents: i64,
    pub maximum_merchandise_total_cents: i64,
    pub maximum_total_cents: i64,
    pub stage: OrderStage,
    pub payment: PaymentFacts,
    pub refunds: Vec<RefundRecord>,
    pub history: Vec<HistoryEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlacementViolation {
    NoOrderLine,
    ProductRepeated(String),
    ProductNotOnOffer(String),
    WeightOutOfBounds(String),
    PieceCountOutOfBounds(String),
    MeasureMismatch {
        product_code: String,
        selling_method: SellingMethod,
    },
    AddressFieldBlank(&'static str),
    DeliveryNoteInvalid,
    OrderCutOffReached(DateTime<Utc>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlacementRefusal {
    OrderRequestInvalid(Vec<PlacementViolation>),
    BelowMinimumOrderValue {
        estimated_merchandise_total_cents: i64,
        minimum_cents: i64,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CancelRefusal {
    OrderNotFound,
    OrderStageTooLate(&'static str),
    OrderCutOffReached(DateTime<Utc>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LineRefundRefusal {
    RefundReasonUnknown,
    OrderNotFound,
    OrderNotDelivered(&'static str),
    OutsideRefundWindow {
        from: DateTime<Utc>,
        to: DateTime<Utc>,
    },
    ProductNotOnOrder,
    NothingCharged,
    LineAlreadyRefunded,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OrderingEvent {
    OrderPlaced {
        order: Order,
        customer_email: String,
    },
    OrderConfirmed {
        order: Order,
    },
    OrderCancelled {
        order_number: String,
        reason: CancellationReason,
        occurred_at: DateTime<Utc>,
    },
    OrderTotalFinalized {
        order: Order,
        occurred_at: DateTime<Utc>,
    },
    OrderUndelivered {
        order_number: String,
        failure_reason: FailureReason,
        delivery_refund: Option<(String, i64)>,
        occurred_at: DateTime<Utc>,
    },
    RefundGranted {
        order_number: String,
        refund: RefundRecord,
        occurred_at: DateTime<Utc>,
    },
}

impl Order {
    pub fn can_be_cancelled(&self, now: DateTime<Utc>) -> bool {
        matches!(
            self.stage,
            OrderStage::AwaitingPayment | OrderStage::Confirmed { .. }
        ) && now < self.order_cut_off
    }

    pub fn refunded_cents(&self) -> i64 {
        self.refunds
            .iter()
            .filter(|r| matches!(r.stage, RefundStage::Paid(_)))
            .map(|r| r.amount_cents)
            .sum()
    }

    /// Returns the maximum `occurred_at` across all recorded history entries (FR-GEN-012/013).
    pub fn latest_event_at(&self) -> Option<DateTime<Utc>> {
        self.history.iter().map(|h| h.occurred_at).max()
    }
}

/// Validates optional delivery note form (BR-ORD-027):
/// 1..=200 Unicode code points (scalar values), neither beginning nor ending with U+0020,
/// and containing no Unicode control characters (U+0000..=U+001F, U+007F, U+0080..=U+009F).
/// Does NOT use trim(), so non-U+0020 non-control characters like U+00A0 stay allowed identically across layers.
pub fn is_valid_delivery_note(value: &str) -> bool {
    let char_count = value.chars().count();
    if !(1..=200).contains(&char_count) {
        return false;
    }
    if value.starts_with(' ') || value.ends_with(' ') {
        return false;
    }
    value.chars().all(|c| !c.is_control())
}

/// UC-001 Place an order: accumulates all validation violations first, then enforces BR-ORD-013.
#[allow(clippy::too_many_arguments)]
pub fn place(
    order_number: String,
    customer_id: String,
    customer_email: String,
    delivery_date: NaiveDate,
    delivery_address: DeliveryAddress,
    delivery_note: Option<String>,
    line_inputs: &[OrderLineInput],
    catalogue: &HashMap<String, Product>,
    now: DateTime<Utc>,
) -> Result<(Order, OrderingEvent), PlacementRefusal> {
    let cut_off = pricing::order_cut_off(delivery_date);
    let mut violations = Vec::new();
    if now >= cut_off {
        violations.push(PlacementViolation::OrderCutOffReached(cut_off));
    }
    for field in blank_address_fields(&delivery_address) {
        violations.push(PlacementViolation::AddressFieldBlank(field));
    }
    if let Some(ref note) = delivery_note
        && !is_valid_delivery_note(note)
    {
        violations.push(PlacementViolation::DeliveryNoteInvalid);
    }

    let mut resolved: Vec<(&Product, RequestedQuantity)> = Vec::new();
    if line_inputs.is_empty() {
        violations.push(PlacementViolation::NoOrderLine);
    } else {
        let mut seen = HashSet::new();
        for line in line_inputs {
            if !seen.insert(line.product_code.as_str()) {
                violations.push(PlacementViolation::ProductRepeated(
                    line.product_code.clone(),
                ));
                continue;
            }
            match catalogue.get(&line.product_code) {
                None => violations.push(PlacementViolation::ProductNotOnOffer(
                    line.product_code.clone(),
                )),
                Some(prod) if prod.offer_status == OfferStatus::Withdrawn => {
                    violations.push(PlacementViolation::ProductNotOnOffer(
                        line.product_code.clone(),
                    ));
                }
                Some(prod) => match (prod.selling_method, line.requested_quantity) {
                    (SellingMethod::Weighed, RequestedQuantity::Grams(g)) => {
                        if is_valid_requested_weight(g) {
                            resolved.push((prod, line.requested_quantity));
                        } else {
                            violations.push(PlacementViolation::WeightOutOfBounds(
                                line.product_code.clone(),
                            ));
                        }
                    }
                    (SellingMethod::Unit, RequestedQuantity::Pieces(p)) => {
                        if is_valid_requested_pieces(p) {
                            resolved.push((prod, line.requested_quantity));
                        } else {
                            violations.push(PlacementViolation::PieceCountOutOfBounds(
                                line.product_code.clone(),
                            ));
                        }
                    }
                    (method, _) => violations.push(PlacementViolation::MeasureMismatch {
                        product_code: line.product_code.clone(),
                        selling_method: method,
                    }),
                },
            }
        }
    }

    if !violations.is_empty() {
        return Err(PlacementRefusal::OrderRequestInvalid(violations));
    }

    let exact_est: Vec<i128> = resolved
        .iter()
        .map(|(prod, qty)| pricing::exact_requested_millicents(prod.price_cents, *qty))
        .collect();
    let (est_merch_total, est_line_amounts) = pricing::allocate_line_amounts(&exact_est);

    if est_merch_total < pricing::MINIMUM_ORDER_VALUE_CENTS {
        return Err(PlacementRefusal::BelowMinimumOrderValue {
            estimated_merchandise_total_cents: est_merch_total,
            minimum_cents: pricing::MINIMUM_ORDER_VALUE_CENTS,
        });
    }

    let fee = pricing::delivery_fee_cents(est_merch_total);
    let est_total = est_merch_total + fee;
    let exact_max_sum: i128 = resolved
        .iter()
        .map(|(prod, qty)| pricing::exact_maximum_millicents(prod.price_cents, *qty))
        .sum();
    let max_merch_total = pricing::round_half_up_cents(exact_max_sum);
    let max_total = max_merch_total + fee;

    let lines = resolved
        .into_iter()
        .zip(est_line_amounts)
        .map(|((prod, qty), est_amt)| OrderLine {
            product_code: prod.code.clone(),
            product_name: prod.name.clone(),
            selling_method: prod.selling_method,
            requested_quantity: qty,
            agreed_price_cents: prod.price_cents,
            estimated_amount_cents: est_amt,
            picked_quantity: None,
            final_amount_cents: None,
        })
        .collect();

    let order = Order {
        order_number,
        version: 1,
        customer_id,
        placed_at: now,
        delivery_date,
        delivery_address,
        delivery_note,
        order_cut_off: cut_off,
        lines,
        delivery_fee_cents: fee,
        estimated_merchandise_total_cents: est_merch_total,
        estimated_total_cents: est_total,
        maximum_merchandise_total_cents: max_merch_total,
        maximum_total_cents: max_total,
        stage: OrderStage::AwaitingPayment,
        payment: PaymentFacts {
            status: PaymentDisplayStatus::Open,
            latest_decline_reason: None,
            authorized_cents: None,
            captured_cents: None,
            released_cents: None,
        },
        refunds: Vec::new(),
        history: vec![HistoryEntry {
            event: "Order Placed".to_owned(),
            occurred_at: now,
        }],
    };
    let event = OrderingEvent::OrderPlaced {
        order: order.clone(),
        customer_email,
    };
    Ok((order, event))
}

/// UC-003 Cancel an order (stage checked before cut-off so `order-stage-too-late` is reachable).
pub fn cancel(
    order_opt: Option<&Order>,
    customer_id: &str,
    now: DateTime<Utc>,
) -> Result<(Order, CancellationReason, Option<OrderingEvent>), CancelRefusal> {
    let order = order_opt.ok_or(CancelRefusal::OrderNotFound)?;
    if order.customer_id != customer_id {
        return Err(CancelRefusal::OrderNotFound);
    }
    match &order.stage {
        OrderStage::Cancelled { reason, .. } => Ok((order.clone(), *reason, None)),
        OrderStage::Finalized { .. }
        | OrderStage::Dispatched { .. }
        | OrderStage::Delivered { .. }
        | OrderStage::Undelivered { .. } => {
            Err(CancelRefusal::OrderStageTooLate(order.stage.as_str()))
        }
        OrderStage::AwaitingPayment => {
            if now >= order.order_cut_off {
                return Err(CancelRefusal::OrderCutOffReached(order.order_cut_off));
            }
            let mut updated = order.clone();
            updated.version += 1;
            updated.stage = OrderStage::Cancelled {
                reason: CancellationReason::CustomerRequest,
                cancelled_at: now,
            };
            updated.payment.status = PaymentDisplayStatus::ClosedAtZero;
            append_history(&mut updated.history, "Order Cancelled", now);
            let evt = OrderingEvent::OrderCancelled {
                order_number: updated.order_number.clone(),
                reason: CancellationReason::CustomerRequest,
                occurred_at: now,
            };
            Ok((updated, CancellationReason::CustomerRequest, Some(evt)))
        }
        OrderStage::Confirmed { .. } => {
            if now >= order.order_cut_off {
                return Err(CancelRefusal::OrderCutOffReached(order.order_cut_off));
            }
            let mut updated = order.clone();
            updated.version += 1;
            updated.stage = OrderStage::Cancelled {
                reason: CancellationReason::CustomerRequest,
                cancelled_at: now,
            };
            append_history(&mut updated.history, "Order Cancelled", now);
            let evt = OrderingEvent::OrderCancelled {
                order_number: updated.order_number.clone(),
                reason: CancellationReason::CustomerRequest,
                occurred_at: now,
            };
            Ok((updated, CancellationReason::CustomerRequest, Some(evt)))
        }
    }
}

/// UC-009 Request a line refund (BR-ORD-021).
pub fn request_line_refund(
    order_opt: Option<&Order>,
    customer_id: &str,
    product_code: &str,
    reason_raw: &str,
    refund_reference: String,
    now: DateTime<Utc>,
) -> Result<(Order, RefundRecord, OrderingEvent), LineRefundRefusal> {
    let reason = RefundReason::parse(reason_raw).ok_or(LineRefundRefusal::RefundReasonUnknown)?;
    let order = order_opt.ok_or(LineRefundRefusal::OrderNotFound)?;
    if order.customer_id != customer_id {
        return Err(LineRefundRefusal::OrderNotFound);
    }
    let delivered_at = match order.stage {
        OrderStage::Delivered { delivered_at, .. } => delivered_at,
        _ => return Err(LineRefundRefusal::OrderNotDelivered(order.stage.as_str())),
    };
    let window_end = delivered_at + Duration::hours(48);
    if now < delivered_at || now > window_end {
        return Err(LineRefundRefusal::OutsideRefundWindow {
            from: delivered_at,
            to: window_end,
        });
    }
    let line = order
        .lines
        .iter()
        .find(|l| l.product_code == product_code)
        .ok_or(LineRefundRefusal::ProductNotOnOrder)?;
    let final_amt = line.final_amount_cents.unwrap_or(0);
    if final_amt < 1 {
        return Err(LineRefundRefusal::NothingCharged);
    }
    let already = order.refunds.iter().any(|r| match &r.cause {
        RefundCause::LineRefund {
            product_code: pc, ..
        } => pc == product_code,
        RefundCause::DeliveryRefund => false,
    });
    if already {
        return Err(LineRefundRefusal::LineAlreadyRefunded);
    }

    let refund = RefundRecord {
        reference: refund_reference,
        amount_cents: final_amt,
        cause: RefundCause::LineRefund {
            product_code: product_code.to_owned(),
            reason,
        },
        granted_at: now,
        stage: RefundStage::Granted,
    };
    let mut updated = order.clone();
    updated.version += 1;
    updated.refunds.push(refund.clone());
    append_history(&mut updated.history, "Refund Granted", now);
    let evt = OrderingEvent::RefundGranted {
        order_number: updated.order_number.clone(),
        refund: refund.clone(),
        occurred_at: now,
    };
    Ok((updated, refund, evt))
}

/// ORD-R001 Confirm order on Payment Authorized.
pub fn confirm(
    order: &Order,
    authorized_cents: i64,
    occurred_at: DateTime<Utc>,
) -> (Order, Vec<OrderingEvent>) {
    let mut updated = order.clone();
    updated.version += 1;
    append_history(&mut updated.history, "Payment Authorized", occurred_at);
    match order.stage {
        OrderStage::AwaitingPayment => {
            updated.stage = OrderStage::Confirmed {
                confirmed_at: occurred_at,
            };
            updated.payment.status = PaymentDisplayStatus::Authorized;
            updated.payment.authorized_cents = Some(authorized_cents);
            append_history(&mut updated.history, "Order Confirmed", occurred_at);
            let evt = OrderingEvent::OrderConfirmed {
                order: updated.clone(),
            };
            (updated, vec![evt])
        }
        OrderStage::Cancelled { .. } => {
            if matches!(
                updated.payment.status,
                PaymentDisplayStatus::Open | PaymentDisplayStatus::ClosedAtZero
            ) {
                updated.payment.status = PaymentDisplayStatus::Authorized;
            }
            updated.payment.authorized_cents = Some(authorized_cents);
            (updated, Vec::new())
        }
        _ => (updated, Vec::new()),
    }
}

/// ORD-R002 Cancel lapsed-payment order on Payment Lapsed.
pub fn cancel_lapsed(order: &Order, occurred_at: DateTime<Utc>) -> (Order, Vec<OrderingEvent>) {
    let mut updated = order.clone();
    updated.version += 1;
    append_history(&mut updated.history, "Payment Lapsed", occurred_at);
    match order.stage {
        OrderStage::AwaitingPayment => {
            updated.stage = OrderStage::Cancelled {
                reason: CancellationReason::PaymentLapsed,
                cancelled_at: occurred_at,
            };
            updated.payment.status = PaymentDisplayStatus::ClosedAtZero;
            append_history(&mut updated.history, "Order Cancelled", occurred_at);
            let evt = OrderingEvent::OrderCancelled {
                order_number: updated.order_number.clone(),
                reason: CancellationReason::PaymentLapsed,
                occurred_at,
            };
            (updated, vec![evt])
        }
        OrderStage::Cancelled { .. } => {
            if updated.payment.status == PaymentDisplayStatus::Open {
                updated.payment.status = PaymentDisplayStatus::ClosedAtZero;
            }
            (updated, Vec::new())
        }
        _ => (updated, Vec::new()),
    }
}

/// ORD-R003 Cancel unfulfillable order on Shipment Unfulfillable.
pub fn cancel_unfulfillable(
    order: &Order,
    occurred_at: DateTime<Utc>,
) -> (Order, Vec<OrderingEvent>) {
    let mut updated = order.clone();
    updated.version += 1;
    append_history(&mut updated.history, "Shipment Unfulfillable", occurred_at);
    if matches!(order.stage, OrderStage::Confirmed { .. }) {
        updated.stage = OrderStage::Cancelled {
            reason: CancellationReason::ShipmentUnfulfillable,
            cancelled_at: occurred_at,
        };
        append_history(&mut updated.history, "Order Cancelled", occurred_at);
        let evt = OrderingEvent::OrderCancelled {
            order_number: updated.order_number.clone(),
            reason: CancellationReason::ShipmentUnfulfillable,
            occurred_at,
        };
        (updated, vec![evt])
    } else {
        (updated, Vec::new())
    }
}

/// ORD-R004 Finalize order total on Shipment Picked.
pub fn finalize_total(
    order: &Order,
    picked_by_code: &HashMap<String, PickedQuantity>,
    occurred_at: DateTime<Utc>,
) -> (Order, Vec<OrderingEvent>) {
    let mut updated = order.clone();
    updated.version += 1;
    append_history(&mut updated.history, "Shipment Picked", occurred_at);
    let OrderStage::Confirmed { confirmed_at } = order.stage else {
        return (updated, Vec::new());
    };

    let exact_final: Vec<i128> = updated
        .lines
        .iter()
        .map(|line| {
            let picked = picked_by_code
                .get(&line.product_code)
                .copied()
                .unwrap_or_else(|| zero_picked_for(line.selling_method));
            pricing::exact_picked_millicents(line.agreed_price_cents, picked)
        })
        .collect();
    let (final_merch_total, final_line_amounts) = pricing::allocate_line_amounts(&exact_final);
    let final_total = final_merch_total + updated.delivery_fee_cents;

    for (line, amt) in updated.lines.iter_mut().zip(final_line_amounts) {
        let picked = picked_by_code
            .get(&line.product_code)
            .copied()
            .unwrap_or_else(|| zero_picked_for(line.selling_method));
        line.picked_quantity = Some(picked);
        line.final_amount_cents = Some(amt);
    }

    updated.stage = OrderStage::Finalized {
        confirmed_at,
        final_merchandise_total_cents: final_merch_total,
        final_total_cents: final_total,
    };
    append_history(&mut updated.history, "Order Total Finalized", occurred_at);
    let evt = OrderingEvent::OrderTotalFinalized {
        order: updated.clone(),
        occurred_at,
    };
    (updated, vec![evt])
}

fn zero_picked_for(method: SellingMethod) -> PickedQuantity {
    match method {
        SellingMethod::Weighed => PickedQuantity::Grams(0),
        SellingMethod::Unit => PickedQuantity::Pieces(0),
    }
}

/// ORD-R005 Record dispatch on Shipment Dispatched.
pub fn record_dispatch(
    order: &Order,
    carrier_id: String,
    tracking_number: String,
    handed_over_at: DateTime<Utc>,
    occurred_at: DateTime<Utc>,
) -> Order {
    let mut updated = order.clone();
    updated.version += 1;
    append_history(&mut updated.history, "Shipment Dispatched", occurred_at);
    if let OrderStage::Finalized {
        confirmed_at,
        final_merchandise_total_cents,
        final_total_cents,
    } = order.stage
    {
        updated.stage = OrderStage::Dispatched {
            confirmed_at,
            final_merchandise_total_cents,
            final_total_cents,
            carrier_id,
            tracking_number,
            handed_over_at,
        };
    }
    updated
}

/// ORD-R006 Record delivery on Shipment Delivered.
pub fn record_delivery(
    order: &Order,
    delivered_at: DateTime<Utc>,
    occurred_at: DateTime<Utc>,
) -> Order {
    let mut updated = order.clone();
    updated.version += 1;
    append_history(&mut updated.history, "Shipment Delivered", occurred_at);
    if let OrderStage::Dispatched {
        confirmed_at,
        final_merchandise_total_cents,
        final_total_cents,
        ref carrier_id,
        ref tracking_number,
        handed_over_at,
    } = order.stage
    {
        updated.stage = OrderStage::Delivered {
            confirmed_at,
            final_merchandise_total_cents,
            final_total_cents,
            carrier_id: carrier_id.clone(),
            tracking_number: tracking_number.clone(),
            handed_over_at,
            delivered_at,
        };
    }
    updated
}

/// ORD-R007 Record delivery failure on Delivery Failed (BR-ORD-020).
pub fn record_delivery_failure<F>(
    order: &Order,
    failure_reason: FailureReason,
    next_refund_reference: F,
    occurred_at: DateTime<Utc>,
) -> (Order, Vec<OrderingEvent>)
where
    F: FnOnce() -> String,
{
    let mut updated = order.clone();
    updated.version += 1;
    append_history(&mut updated.history, "Delivery Failed", occurred_at);
    let OrderStage::Dispatched {
        confirmed_at,
        final_merchandise_total_cents,
        final_total_cents,
        ref carrier_id,
        ref tracking_number,
        handed_over_at,
    } = order.stage
    else {
        return (updated, Vec::new());
    };

    updated.stage = OrderStage::Undelivered {
        confirmed_at,
        final_merchandise_total_cents,
        final_total_cents,
        carrier_id: carrier_id.clone(),
        tracking_number: tracking_number.clone(),
        handed_over_at,
        failure_reason,
    };
    append_history(&mut updated.history, "Order Undelivered", occurred_at);

    let grant_delivery_refund = matches!(
        failure_reason,
        FailureReason::ParcelLost | FailureReason::ParcelDamaged
    ) && final_total_cents >= 1;

    if grant_delivery_refund {
        let ref_id = next_refund_reference();
        let refund = RefundRecord {
            reference: ref_id.clone(),
            amount_cents: final_total_cents,
            cause: RefundCause::DeliveryRefund,
            granted_at: occurred_at,
            stage: RefundStage::Granted,
        };
        updated.refunds.push(refund.clone());
        append_history(&mut updated.history, "Refund Granted", occurred_at);
        let evts = vec![
            OrderingEvent::OrderUndelivered {
                order_number: updated.order_number.clone(),
                failure_reason,
                delivery_refund: Some((ref_id, final_total_cents)),
                occurred_at,
            },
            OrderingEvent::RefundGranted {
                order_number: updated.order_number.clone(),
                refund,
                occurred_at,
            },
        ];
        (updated, evts)
    } else {
        let evts = vec![OrderingEvent::OrderUndelivered {
            order_number: updated.order_number.clone(),
            failure_reason,
            delivery_refund: None,
            occurred_at,
        }];
        (updated, evts)
    }
}

/// ORD-R008 Record billing facts.
pub fn record_payment_declined(order: &Order, reason: String, occurred_at: DateTime<Utc>) -> Order {
    let mut updated = order.clone();
    updated.version += 1;
    updated.payment.latest_decline_reason = Some(reason);
    append_history(&mut updated.history, "Payment Declined", occurred_at);
    updated
}

pub fn record_payment_captured(
    order: &Order,
    captured_cents: i64,
    released_cents: i64,
    occurred_at: DateTime<Utc>,
) -> Order {
    let mut updated = order.clone();
    updated.version += 1;
    updated.payment.status = PaymentDisplayStatus::Captured;
    updated.payment.captured_cents = Some(captured_cents);
    updated.payment.released_cents = Some(released_cents);
    append_history(&mut updated.history, "Payment Captured", occurred_at);
    updated
}

pub fn record_payment_voided(
    order: &Order,
    released_cents: i64,
    occurred_at: DateTime<Utc>,
) -> Order {
    let mut updated = order.clone();
    updated.version += 1;
    updated.payment.status = PaymentDisplayStatus::Voided;
    updated.payment.released_cents = Some(released_cents);
    append_history(&mut updated.history, "Payment Voided", occurred_at);
    updated
}

/// ORD-R009 Record refund payout (Payment Refunded).
pub fn record_refund_paid(
    order: &Order,
    refund_reference: &str,
    occurred_at: DateTime<Utc>,
) -> Order {
    let mut updated = order.clone();
    updated.version += 1;
    for r in &mut updated.refunds {
        if r.reference == refund_reference && matches!(r.stage, RefundStage::Granted) {
            r.stage = RefundStage::Paid(occurred_at);
        }
    }
    append_history(&mut updated.history, "Payment Refunded", occurred_at);
    updated
}

fn append_history(history: &mut Vec<HistoryEntry>, event: &str, occurred_at: DateTime<Utc>) {
    history.push(HistoryEntry {
        event: event.to_owned(),
        occurred_at,
    });
    history.sort_by_key(|h| h.occurred_at);
}

pub fn format_order_number(seq: i64) -> String {
    format!("O-{seq}")
}

pub fn format_refund_reference(seq: i64) -> String {
    format!("REF-{seq}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ts(s: &str) -> DateTime<Utc> {
        clock::parse_rfc3339_utc(s).unwrap()
    }

    fn d(s: &str) -> NaiveDate {
        NaiveDate::parse_from_str(s, "%Y-%m-%d").unwrap()
    }

    fn cat() -> HashMap<String, Product> {
        HashMap::from([
            (
                "PEAR-CONF".to_owned(),
                Product {
                    code: "PEAR-CONF".to_owned(),
                    version: 1,
                    name: "Conference pears".to_owned(),
                    selling_method: SellingMethod::Weighed,
                    price_cents: 201,
                    offer_status: OfferStatus::OnOffer,
                },
            ),
            (
                "APPL-GALA".to_owned(),
                Product {
                    code: "APPL-GALA".to_owned(),
                    version: 1,
                    name: "Gala apples".to_owned(),
                    selling_method: SellingMethod::Weighed,
                    price_cents: 201,
                    offer_status: OfferStatus::OnOffer,
                },
            ),
            (
                "OIL-OLIV-1L".to_owned(),
                Product {
                    code: "OIL-OLIV-1L".to_owned(),
                    version: 1,
                    name: "Olive oil, 1 litre".to_owned(),
                    selling_method: SellingMethod::Unit,
                    price_cents: 890,
                    offer_status: OfferStatus::OnOffer,
                },
            ),
        ])
    }

    fn addr() -> DeliveryAddress {
        DeliveryAddress {
            recipient_name: "Ada Lovelace".to_owned(),
            street_and_number: "12 High St".to_owned(),
            city: "London".to_owned(),
            postcode: "SW1A 1AA".to_owned(),
        }
    }

    #[test]
    fn worked_example_lifecycle_chronological_history_and_boundaries() {
        let lines = vec![
            OrderLineInput {
                product_code: "PEAR-CONF".to_owned(),
                requested_quantity: RequestedQuantity::Grams(500),
            },
            OrderLineInput {
                product_code: "APPL-GALA".to_owned(),
                requested_quantity: RequestedQuantity::Grams(500),
            },
            OrderLineInput {
                product_code: "OIL-OLIV-1L".to_owned(),
                requested_quantity: RequestedQuantity::Pieces(2),
            },
        ];

        // Blank postcode refused
        let mut bad_addr = addr();
        bad_addr.postcode = "   ".to_owned();
        assert_eq!(
            place(
                "O-1".to_owned(),
                "CUST-1".to_owned(),
                "ada@example.com".to_owned(),
                d("2026-03-04"),
                bad_addr,
                None,
                &lines,
                &cat(),
                ts("2026-03-02T10:15:00Z"),
            ),
            Err(PlacementRefusal::OrderRequestInvalid(vec![
                PlacementViolation::AddressFieldBlank("postcode")
            ]))
        );

        let (ord, _) = place(
            "O-1001".to_owned(),
            "CUST-1".to_owned(),
            "ada@example.com".to_owned(),
            d("2026-03-04"),
            addr(),
            None,
            &lines,
            &cat(),
            ts("2026-03-02T10:15:00Z"),
        )
        .unwrap();
        assert_eq!(ord.estimated_total_cents, 2471);
        assert_eq!(ord.maximum_total_cents, 2491);

        // Cancel on awaiting-payment at exact cut-off refused
        assert_eq!(
            cancel(Some(&ord), "CUST-1", ts("2026-03-03T20:00:00Z")),
            Err(CancelRefusal::OrderCutOffReached(ts(
                "2026-03-03T20:00:00Z"
            )))
        );

        // Out-of-order confirm after cancel sets payment status to Authorized & sorts history
        let (cancelled, _, _) = cancel(Some(&ord), "CUST-1", ts("2026-03-02T10:18:00Z")).unwrap();
        let (after_auth, evts) = confirm(&cancelled, 2491, ts("2026-03-02T10:16:00Z"));
        assert!(evts.is_empty());
        assert_eq!(after_auth.payment.status, PaymentDisplayStatus::Authorized);
        assert_eq!(
            after_auth.latest_event_at(),
            Some(ts("2026-03-02T10:18:00Z"))
        );
        assert_eq!(
            after_auth
                .history
                .iter()
                .map(|h| h.event.as_str())
                .collect::<Vec<_>>(),
            vec!["Order Placed", "Payment Authorized", "Order Cancelled"]
        );

        // Happy path finalization + delivery + exact 48h refund boundary
        let (conf, _) = confirm(&ord, 2491, ts("2026-03-02T10:17:00Z"));
        let picked = HashMap::from([
            ("PEAR-CONF".to_owned(), PickedQuantity::Grams(540)),
            ("APPL-GALA".to_owned(), PickedQuantity::Grams(0)),
            ("OIL-OLIV-1L".to_owned(), PickedQuantity::Pieces(2)),
        ]);
        let (fin, _) = finalize_total(&conf, &picked, ts("2026-03-04T07:40:00Z"));
        let disp = record_dispatch(
            &fin,
            "C-1".to_owned(),
            "TRACK-22".to_owned(),
            ts("2026-03-04T08:30:00Z"),
            ts("2026-03-04T08:30:00Z"),
        );
        let del = record_delivery(
            &disp,
            ts("2026-03-04T11:20:00Z"),
            ts("2026-03-04T11:20:00Z"),
        );

        // Exact 48h boundary allowed; +1s refused
        assert!(
            request_line_refund(
                Some(&del),
                "CUST-1",
                "PEAR-CONF",
                "poor-quality",
                "REF-1".to_owned(),
                ts("2026-03-06T11:20:00Z"),
            )
            .is_ok()
        );
        assert!(matches!(
            request_line_refund(
                Some(&del),
                "CUST-1",
                "PEAR-CONF",
                "poor-quality",
                "REF-1".to_owned(),
                ts("2026-03-06T11:20:01Z"),
            ),
            Err(LineRefundRefusal::OutsideRefundWindow { .. })
        ));
    }
}
