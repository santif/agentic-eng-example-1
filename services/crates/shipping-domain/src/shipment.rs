//! Shipping aggregate, stage-typed state machine, and pure decision functions.
//! @implements BR-SHP-001, BR-SHP-002, BR-SHP-003, BR-SHP-004, BR-SHP-005, BR-SHP-006, BR-SHP-007, BR-SHP-008, BR-SHP-009, BR-SHP-010, BR-SHP-011, BR-SHP-012, BR-SHP-013, BR-SHP-014, BR-SHP-015, UC-005, UC-006, UC-007, UC-008, SHP-R001, SHP-R002, ADR-0009

use std::collections::{HashMap, HashSet};

use chrono::{DateTime, NaiveDate, Utc};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SellingMethod {
    Weighed,
    Unit,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Quantity {
    Grams(i32),
    Pieces(i32),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeliveryAddress {
    pub recipient_name: String,
    pub street_and_number: String,
    pub city: String,
    pub postcode: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShipmentLine {
    pub product_code: String,
    pub product_name: String,
    pub selling_method: SellingMethod,
    pub requested_quantity: Quantity,
    pub picked_quantity: Option<Quantity>,
}

impl ShipmentLine {
    /// Computes the +10% weight tolerance upper bound (BR-SHP-003, ADR-0009).
    pub fn upper_weight_limit_grams(&self) -> Option<i32> {
        match (self.selling_method, self.requested_quantity) {
            (SellingMethod::Weighed, Quantity::Grams(g)) => Some(g + g / 10),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FailureReason {
    RecipientAbsent,
    ParcelDamaged,
    ParcelLost,
}

impl FailureReason {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "recipient-absent" => Some(Self::RecipientAbsent),
            "parcel-damaged" => Some(Self::ParcelDamaged),
            "parcel-lost" => Some(Self::ParcelLost),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::RecipientAbsent => "recipient-absent",
            Self::ParcelDamaged => "parcel-damaged",
            Self::ParcelLost => "parcel-lost",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeliveryOutcomeInput {
    Delivered(DateTime<Utc>),
    Failed(FailureReason),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShipmentStage {
    AwaitingPicking,
    Picked {
        picked_at: DateTime<Utc>,
    },
    Unfulfillable {
        picked_at: DateTime<Utc>,
    },
    Dispatched {
        picked_at: DateTime<Utc>,
        carrier_id: String,
        tracking_number: String,
        handed_over_at: DateTime<Utc>,
        dispatch_recorded_at: DateTime<Utc>,
    },
    Delivered {
        picked_at: DateTime<Utc>,
        carrier_id: String,
        tracking_number: String,
        handed_over_at: DateTime<Utc>,
        dispatch_recorded_at: DateTime<Utc>,
        delivered_at: DateTime<Utc>,
    },
    DeliveryFailed {
        picked_at: DateTime<Utc>,
        carrier_id: String,
        tracking_number: String,
        handed_over_at: DateTime<Utc>,
        dispatch_recorded_at: DateTime<Utc>,
        failure_reason: FailureReason,
    },
    Cancelled {
        cancelled_at: DateTime<Utc>,
        prior_picked_at: Option<DateTime<Utc>>,
    },
}

impl ShipmentStage {
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::AwaitingPicking => "awaiting-picking",
            Self::Picked { .. } => "picked",
            Self::Unfulfillable { .. } => "unfulfillable",
            Self::Dispatched { .. } => "dispatched",
            Self::Delivered { .. } => "delivered",
            Self::DeliveryFailed { .. } => "delivery-failed",
            Self::Cancelled { .. } => "cancelled",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shipment {
    pub order_number: String,
    pub version: i32,
    pub delivery_date: NaiveDate,
    pub order_cut_off: DateTime<Utc>,
    pub delivery_address: DeliveryAddress,
    pub delivery_note: Option<String>,
    pub lines: Vec<ShipmentLine>,
    pub stage: ShipmentStage,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PickLineInput {
    pub product_code: String,
    pub picked_quantity: Quantity,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PickingProblem {
    ProductCodeBlank { line_position: usize },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PickingViolation {
    LineNotCovered(String),
    LineRepeated(String),
    LineNotOnShipment(String),
    WeightOutOfBounds {
        product_code: String,
        upper_weight_limit_grams: i32,
    },
    WeightRequired {
        product_code: String,
        upper_weight_limit_grams: i32,
    },
    PieceCountOutOfBounds {
        product_code: String,
        requested_pieces: i32,
    },
    PieceCountRequired {
        product_code: String,
        requested_pieces: i32,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PickRefusal {
    PickingResultUnreadable(Vec<PickingProblem>),
    ShipmentNotFound,
    PickingConflict,
    ShipmentNotAwaitingPicking(&'static str),
    OrderCutOffNotReached(DateTime<Utc>),
    PickingResultInvalid(Vec<PickingViolation>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DispatchRefusal {
    TrackingNumberMalformed,
    ShipmentNotFound,
    DispatchConflict,
    ShipmentCancelled,
    ShipmentNotPicked(&'static str),
    HandoverTimestampOutOfBounds {
        earliest: DateTime<Utc>,
        latest: DateTime<Utc>,
    },
    TrackingNumberTaken,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeliveryOutcomeRefusal {
    DeliveryOutcomeUnknown,
    DeliveryTimestampMissing,
    FailureReasonUnknown,
    ShipmentNotFound,
    NotTheDispatchingCarrier,
    DeliveryOutcomeConflict,
    ShipmentNotDispatched(&'static str),
    DeliveryTimestampOutOfBounds {
        earliest: DateTime<Utc>,
        latest: DateTime<Utc>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EscalationKind {
    CancelledAfterHandover,
    CollectedAfterCancellation,
}

impl EscalationKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::CancelledAfterHandover => "cancelled-after-handover",
            Self::CollectedAfterCancellation => "collected-after-cancellation",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShippingEscalation {
    pub kind: EscalationKind,
    pub order_number: String,
    pub carrier_id: String,
    pub tracking_number: String,
    pub handed_over_at: DateTime<Utc>,
    pub recorded_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShippingEvent {
    ShipmentPicked {
        order_number: String,
        lines: Vec<(String, Quantity)>,
        occurred_at: DateTime<Utc>,
    },
    ShipmentUnfulfillable {
        order_number: String,
        occurred_at: DateTime<Utc>,
    },
    ShipmentDispatched {
        order_number: String,
        carrier_id: String,
        tracking_number: String,
        handed_over_at: DateTime<Utc>,
        occurred_at: DateTime<Utc>,
    },
    ShipmentDelivered {
        order_number: String,
        delivered_at: DateTime<Utc>,
        occurred_at: DateTime<Utc>,
    },
    DeliveryFailed {
        order_number: String,
        failure_reason: FailureReason,
        occurred_at: DateTime<Utc>,
    },
}

/// Validates tracking number form (BR-SHP-009):
/// 1..=64 Unicode code points (scalar values), neither beginning nor ending with U+0020,
/// and containing no Unicode control characters (U+0000..=U+001F, U+007F, U+0080..=U+009F).
/// Does NOT use trim(), so non-U+0020 non-control characters like U+00A0 stay allowed identically across layers.
pub fn is_valid_tracking_number(value: &str) -> bool {
    let char_count = value.chars().count();
    if !(1..=64).contains(&char_count) {
        return false;
    }
    if value.starts_with(' ') || value.ends_with(' ') {
        return false;
    }
    value.chars().all(|c| !c.is_control())
}

/// SHP-R001 Create shipment on Order Confirmed if absent, preserving existing shipment (BR-SHP-001).
#[allow(clippy::too_many_arguments)]
pub fn on_order_confirmed(
    existing: Option<&Shipment>,
    order_number: String,
    delivery_date: NaiveDate,
    order_cut_off: DateTime<Utc>,
    delivery_address: DeliveryAddress,
    delivery_note: Option<String>,
    lines: Vec<ShipmentLine>,
) -> (Shipment, bool) {
    if let Some(ship) = existing {
        (ship.clone(), false)
    } else {
        (
            create_shipment(
                order_number,
                delivery_date,
                order_cut_off,
                delivery_address,
                delivery_note,
                lines,
            ),
            true,
        )
    }
}

/// SHP-R001 Create shipment on Order Confirmed (BR-SHP-001).
pub fn create_shipment(
    order_number: String,
    delivery_date: NaiveDate,
    order_cut_off: DateTime<Utc>,
    delivery_address: DeliveryAddress,
    delivery_note: Option<String>,
    lines: Vec<ShipmentLine>,
) -> Shipment {
    Shipment {
        order_number,
        version: 1,
        delivery_date,
        order_cut_off,
        delivery_address,
        delivery_note,
        lines,
        stage: ShipmentStage::AwaitingPicking,
    }
}

/// UC-005 View picking list: awaiting-picking shipments at/after cut-off ordered by earliest `delivery_date`.
pub fn picking_list(shipments: &[Shipment], now: DateTime<Utc>) -> Vec<Shipment> {
    let mut eligible: Vec<Shipment> = shipments
        .iter()
        .filter(|s| s.stage == ShipmentStage::AwaitingPicking && now >= s.order_cut_off)
        .cloned()
        .collect();
    eligible.sort_by(|a, b| {
        a.delivery_date
            .cmp(&b.delivery_date)
            .then_with(|| a.order_number.cmp(&b.order_number))
    });
    eligible
}

/// Checks for blank `product_code` entries before idempotence (400 picking-result-unreadable).
pub fn check_picking_readability(lines: &[PickLineInput]) -> Result<(), Vec<PickingProblem>> {
    let problems: Vec<PickingProblem> = lines
        .iter()
        .enumerate()
        .filter_map(|(idx, l)| {
            if l.product_code.trim().is_empty() {
                Some(PickingProblem::ProductCodeBlank {
                    line_position: idx + 1,
                })
            } else {
                None
            }
        })
        .collect();
    if problems.is_empty() {
        Ok(())
    } else {
        Err(problems)
    }
}

/// UC-006 Pick a shipment (BR-SHP-002..BR-SHP-007).
pub fn pick(
    shipment_opt: Option<&Shipment>,
    inputs: &[PickLineInput],
    now: DateTime<Utc>,
) -> Result<(Shipment, Option<ShippingEvent>), PickRefusal> {
    if let Err(problems) = check_picking_readability(inputs) {
        return Err(PickRefusal::PickingResultUnreadable(problems));
    }
    let ship = shipment_opt.ok_or(PickRefusal::ShipmentNotFound)?;

    match ship.stage {
        ShipmentStage::Picked { .. } | ShipmentStage::Unfulfillable { .. } => {
            if matches_recorded_picking(ship, inputs) {
                Ok((ship.clone(), None))
            } else {
                Err(PickRefusal::PickingConflict)
            }
        }
        ShipmentStage::AwaitingPicking => {
            if now < ship.order_cut_off {
                return Err(PickRefusal::OrderCutOffNotReached(ship.order_cut_off));
            }
            let by_code: HashMap<&str, &ShipmentLine> = ship
                .lines
                .iter()
                .map(|l| (l.product_code.as_str(), l))
                .collect();
            let mut seen = HashSet::new();
            let mut violations = Vec::new();
            let mut picked_map: HashMap<&str, Quantity> = HashMap::new();

            for inp in inputs {
                if !seen.insert(inp.product_code.as_str()) {
                    violations.push(PickingViolation::LineRepeated(inp.product_code.clone()));
                    continue;
                }
                let Some(&sline) = by_code.get(inp.product_code.as_str()) else {
                    violations.push(PickingViolation::LineNotOnShipment(
                        inp.product_code.clone(),
                    ));
                    continue;
                };
                match (
                    sline.selling_method,
                    sline.requested_quantity,
                    inp.picked_quantity,
                ) {
                    (SellingMethod::Weighed, Quantity::Grams(req_g), Quantity::Grams(picked_g)) => {
                        let upper = req_g + req_g / 10;
                        if picked_g >= 0 && picked_g <= upper {
                            picked_map.insert(inp.product_code.as_str(), Quantity::Grams(picked_g));
                        } else {
                            violations.push(PickingViolation::WeightOutOfBounds {
                                product_code: inp.product_code.clone(),
                                upper_weight_limit_grams: upper,
                            });
                        }
                    }
                    (SellingMethod::Weighed, Quantity::Grams(req_g), Quantity::Pieces(_)) => {
                        let upper = req_g + req_g / 10;
                        violations.push(PickingViolation::WeightRequired {
                            product_code: inp.product_code.clone(),
                            upper_weight_limit_grams: upper,
                        });
                    }
                    (SellingMethod::Unit, Quantity::Pieces(req_p), Quantity::Pieces(picked_p)) => {
                        if picked_p >= 0 && picked_p <= req_p {
                            picked_map
                                .insert(inp.product_code.as_str(), Quantity::Pieces(picked_p));
                        } else {
                            violations.push(PickingViolation::PieceCountOutOfBounds {
                                product_code: inp.product_code.clone(),
                                requested_pieces: req_p,
                            });
                        }
                    }
                    (SellingMethod::Unit, Quantity::Pieces(req_p), Quantity::Grams(_)) => {
                        violations.push(PickingViolation::PieceCountRequired {
                            product_code: inp.product_code.clone(),
                            requested_pieces: req_p,
                        });
                    }
                    _ => {}
                }
            }

            for sline in &ship.lines {
                if !seen.contains(sline.product_code.as_str()) {
                    violations.push(PickingViolation::LineNotCovered(sline.product_code.clone()));
                }
            }

            if !violations.is_empty() {
                return Err(PickRefusal::PickingResultInvalid(violations));
            }

            let mut updated = ship.clone();
            updated.version += 1;
            let mut any_nonzero = false;
            let mut event_lines = Vec::with_capacity(updated.lines.len());
            for line in &mut updated.lines {
                let qty = *picked_map
                    .get(line.product_code.as_str())
                    .expect("validated complete coverage");
                line.picked_quantity = Some(qty);
                match qty {
                    Quantity::Grams(g) if g > 0 => any_nonzero = true,
                    Quantity::Pieces(p) if p > 0 => any_nonzero = true,
                    _ => {}
                }
                event_lines.push((line.product_code.clone(), qty));
            }

            if any_nonzero {
                updated.stage = ShipmentStage::Picked { picked_at: now };
                let evt = ShippingEvent::ShipmentPicked {
                    order_number: updated.order_number.clone(),
                    lines: event_lines,
                    occurred_at: now,
                };
                Ok((updated, Some(evt)))
            } else {
                updated.stage = ShipmentStage::Unfulfillable { picked_at: now };
                let evt = ShippingEvent::ShipmentUnfulfillable {
                    order_number: updated.order_number.clone(),
                    occurred_at: now,
                };
                Ok((updated, Some(evt)))
            }
        }
        ref other => Err(PickRefusal::ShipmentNotAwaitingPicking(other.as_str())),
    }
}

fn matches_recorded_picking(ship: &Shipment, inputs: &[PickLineInput]) -> bool {
    if inputs.len() != ship.lines.len() {
        return false;
    }
    let map: HashMap<&str, Quantity> = inputs
        .iter()
        .map(|i| (i.product_code.as_str(), i.picked_quantity))
        .collect();
    if map.len() != ship.lines.len() {
        return false;
    }
    ship.lines.iter().all(|l| {
        l.picked_quantity.is_some()
            && map.get(l.product_code.as_str()) == l.picked_quantity.as_ref()
    })
}

/// Failure output of UC-007 dispatch, carrying an optional escalation (UC-007 3d).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DispatchError {
    pub refusal: DispatchRefusal,
    pub escalation: Option<Box<ShippingEscalation>>,
}

impl DispatchError {
    fn refusal(refusal: DispatchRefusal) -> Self {
        Self {
            refusal,
            escalation: None,
        }
    }
}

/// UC-007 Dispatch a shipment (BR-SHP-008..010, BR-SHP-015, UC-007 3d escalation).
pub fn dispatch(
    shipment_opt: Option<&Shipment>,
    carrier_id: &str,
    tracking_number: &str,
    handed_over_at: DateTime<Utc>,
    tracking_number_taken_by_other: bool,
    now: DateTime<Utc>,
) -> Result<(Shipment, Option<ShippingEvent>), DispatchError> {
    if !is_valid_tracking_number(tracking_number) {
        return Err(DispatchError::refusal(
            DispatchRefusal::TrackingNumberMalformed,
        ));
    }
    let ship =
        shipment_opt.ok_or_else(|| DispatchError::refusal(DispatchRefusal::ShipmentNotFound))?;

    match &ship.stage {
        ShipmentStage::Dispatched {
            carrier_id: cur_c,
            tracking_number: cur_t,
            handed_over_at: cur_h,
            ..
        }
        | ShipmentStage::Delivered {
            carrier_id: cur_c,
            tracking_number: cur_t,
            handed_over_at: cur_h,
            ..
        }
        | ShipmentStage::DeliveryFailed {
            carrier_id: cur_c,
            tracking_number: cur_t,
            handed_over_at: cur_h,
            ..
        } => {
            if cur_c == carrier_id && cur_t == tracking_number && *cur_h == handed_over_at {
                Ok((ship.clone(), None))
            } else {
                Err(DispatchError::refusal(DispatchRefusal::DispatchConflict))
            }
        }
        ShipmentStage::Cancelled {
            prior_picked_at, ..
        } => {
            // UC-007 3d: escalate only if previously picked, handover timestamp is within [picked_at, now],
            // and the tracking number is not already taken by another shipment (matching Gleam reference).
            let escalation = prior_picked_at.and_then(|picked_at| {
                if handed_over_at >= picked_at
                    && handed_over_at <= now
                    && !tracking_number_taken_by_other
                {
                    Some(Box::new(ShippingEscalation {
                        kind: EscalationKind::CollectedAfterCancellation,
                        order_number: ship.order_number.clone(),
                        carrier_id: carrier_id.to_owned(),
                        tracking_number: tracking_number.to_owned(),
                        handed_over_at,
                        recorded_at: now,
                    }))
                } else {
                    None
                }
            });
            Err(DispatchError {
                refusal: DispatchRefusal::ShipmentCancelled,
                escalation,
            })
        }
        ShipmentStage::Picked { picked_at } => {
            if handed_over_at < *picked_at || handed_over_at > now {
                return Err(DispatchError::refusal(
                    DispatchRefusal::HandoverTimestampOutOfBounds {
                        earliest: *picked_at,
                        latest: now,
                    },
                ));
            }
            if tracking_number_taken_by_other {
                return Err(DispatchError::refusal(DispatchRefusal::TrackingNumberTaken));
            }
            let mut updated = ship.clone();
            updated.version += 1;
            updated.stage = ShipmentStage::Dispatched {
                picked_at: *picked_at,
                carrier_id: carrier_id.to_owned(),
                tracking_number: tracking_number.to_owned(),
                handed_over_at,
                dispatch_recorded_at: now,
            };
            let evt = ShippingEvent::ShipmentDispatched {
                order_number: updated.order_number.clone(),
                carrier_id: carrier_id.to_owned(),
                tracking_number: tracking_number.to_owned(),
                handed_over_at,
                occurred_at: now,
            };
            Ok((updated, Some(evt)))
        }
        other => Err(DispatchError::refusal(DispatchRefusal::ShipmentNotPicked(
            other.as_str(),
        ))),
    }
}

/// Parses UC-008 delivery outcome request fields cleanly.
pub fn parse_delivery_outcome(
    outcome_raw: &str,
    delivered_at: Option<DateTime<Utc>>,
    failure_reason_raw: Option<&str>,
) -> Result<DeliveryOutcomeInput, DeliveryOutcomeRefusal> {
    match outcome_raw {
        "delivered" => match delivered_at {
            Some(dt) => Ok(DeliveryOutcomeInput::Delivered(dt)),
            None => Err(DeliveryOutcomeRefusal::DeliveryTimestampMissing),
        },
        "failed" => match failure_reason_raw.and_then(FailureReason::parse) {
            Some(reason) => Ok(DeliveryOutcomeInput::Failed(reason)),
            None => Err(DeliveryOutcomeRefusal::FailureReasonUnknown),
        },
        _ => Err(DeliveryOutcomeRefusal::DeliveryOutcomeUnknown),
    }
}

/// UC-008 Report a delivery outcome (BR-SHP-011, BR-SHP-013, BR-SHP-014).
pub fn report_delivery_outcome(
    shipment_opt: Option<&Shipment>,
    carrier_id: &str,
    outcome: DeliveryOutcomeInput,
    now: DateTime<Utc>,
) -> Result<(Shipment, Option<ShippingEvent>), DeliveryOutcomeRefusal> {
    let ship = shipment_opt.ok_or(DeliveryOutcomeRefusal::ShipmentNotFound)?;

    match &ship.stage {
        ShipmentStage::Delivered {
            carrier_id: disp_c,
            delivered_at: cur_del,
            ..
        } => {
            if disp_c != carrier_id {
                return Err(DeliveryOutcomeRefusal::NotTheDispatchingCarrier);
            }
            match outcome {
                DeliveryOutcomeInput::Delivered(dt) if dt == *cur_del => Ok((ship.clone(), None)),
                _ => Err(DeliveryOutcomeRefusal::DeliveryOutcomeConflict),
            }
        }
        ShipmentStage::DeliveryFailed {
            carrier_id: disp_c,
            failure_reason: cur_r,
            ..
        } => {
            if disp_c != carrier_id {
                return Err(DeliveryOutcomeRefusal::NotTheDispatchingCarrier);
            }
            match outcome {
                DeliveryOutcomeInput::Failed(r) if r == *cur_r => Ok((ship.clone(), None)),
                _ => Err(DeliveryOutcomeRefusal::DeliveryOutcomeConflict),
            }
        }
        ShipmentStage::Dispatched {
            picked_at,
            carrier_id: disp_c,
            tracking_number,
            handed_over_at,
            dispatch_recorded_at,
        } => {
            if disp_c != carrier_id {
                return Err(DeliveryOutcomeRefusal::NotTheDispatchingCarrier);
            }
            match outcome {
                DeliveryOutcomeInput::Delivered(delivered_at) => {
                    if delivered_at < *handed_over_at || delivered_at > now {
                        return Err(DeliveryOutcomeRefusal::DeliveryTimestampOutOfBounds {
                            earliest: *handed_over_at,
                            latest: now,
                        });
                    }
                    let mut updated = ship.clone();
                    updated.version += 1;
                    updated.stage = ShipmentStage::Delivered {
                        picked_at: *picked_at,
                        carrier_id: disp_c.clone(),
                        tracking_number: tracking_number.clone(),
                        handed_over_at: *handed_over_at,
                        dispatch_recorded_at: *dispatch_recorded_at,
                        delivered_at,
                    };
                    let evt = ShippingEvent::ShipmentDelivered {
                        order_number: updated.order_number.clone(),
                        delivered_at,
                        occurred_at: now,
                    };
                    Ok((updated, Some(evt)))
                }
                DeliveryOutcomeInput::Failed(failure_reason) => {
                    let mut updated = ship.clone();
                    updated.version += 1;
                    updated.stage = ShipmentStage::DeliveryFailed {
                        picked_at: *picked_at,
                        carrier_id: disp_c.clone(),
                        tracking_number: tracking_number.clone(),
                        handed_over_at: *handed_over_at,
                        dispatch_recorded_at: *dispatch_recorded_at,
                        failure_reason,
                    };
                    let evt = ShippingEvent::DeliveryFailed {
                        order_number: updated.order_number.clone(),
                        failure_reason,
                        occurred_at: now,
                    };
                    Ok((updated, Some(evt)))
                }
            }
        }
        other => Err(DeliveryOutcomeRefusal::ShipmentNotDispatched(
            other.as_str(),
        )),
    }
}

/// SHP-R002 Cancel shipment on Order Cancelled (BR-SHP-012).
pub fn cancel_shipment(
    ship: &Shipment,
    now: DateTime<Utc>,
) -> (Shipment, Option<ShippingEscalation>) {
    match &ship.stage {
        ShipmentStage::AwaitingPicking => {
            let mut updated = ship.clone();
            updated.version += 1;
            updated.stage = ShipmentStage::Cancelled {
                cancelled_at: now,
                prior_picked_at: None,
            };
            (updated, None)
        }
        ShipmentStage::Picked { picked_at } => {
            let mut updated = ship.clone();
            updated.version += 1;
            updated.stage = ShipmentStage::Cancelled {
                cancelled_at: now,
                prior_picked_at: Some(*picked_at),
            };
            (updated, None)
        }
        ShipmentStage::Unfulfillable { .. } | ShipmentStage::Cancelled { .. } => {
            (ship.clone(), None)
        }
        ShipmentStage::Dispatched {
            carrier_id,
            tracking_number,
            handed_over_at,
            ..
        }
        | ShipmentStage::Delivered {
            carrier_id,
            tracking_number,
            handed_over_at,
            ..
        }
        | ShipmentStage::DeliveryFailed {
            carrier_id,
            tracking_number,
            handed_over_at,
            ..
        } => {
            let esc = ShippingEscalation {
                kind: EscalationKind::CancelledAfterHandover,
                order_number: ship.order_number.clone(),
                carrier_id: carrier_id.clone(),
                tracking_number: tracking_number.clone(),
                handed_over_at: *handed_over_at,
                recorded_at: now,
            };
            (ship.clone(), Some(esc))
        }
    }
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

    #[test]
    fn tracking_number_picking_list_order_and_timestamp_bounds() {
        assert!(is_valid_tracking_number("TRACK-22"));
        assert!(is_valid_tracking_number(&"A".repeat(64)));
        assert!(!is_valid_tracking_number(&"A".repeat(65)));
        assert!(!is_valid_tracking_number(" TRACK"));
        assert!(!is_valid_tracking_number("TRACK\n1"));

        let s1 = create_shipment(
            "O-1".to_owned(),
            d("2026-03-05"),
            ts("2026-03-04T20:00:00Z"),
            DeliveryAddress {
                recipient_name: "Ada".to_owned(),
                street_and_number: "12 High St".to_owned(),
                city: "London".to_owned(),
                postcode: "SW1A 1AA".to_owned(),
            },
            None,
            vec![ShipmentLine {
                product_code: "PEAR-CONF".to_owned(),
                product_name: "Pears".to_owned(),
                selling_method: SellingMethod::Weighed,
                requested_quantity: Quantity::Grams(500),
                picked_quantity: None,
            }],
        );
        let s2 = create_shipment(
            "O-2".to_owned(),
            d("2026-03-04"),
            ts("2026-03-03T20:00:00Z"),
            s1.delivery_address.clone(),
            None,
            s1.lines.clone(),
        );
        let ordered = picking_list(&[s1, s2.clone()], ts("2026-03-05T07:00:00Z"));
        assert_eq!(
            ordered
                .iter()
                .map(|s| s.order_number.as_str())
                .collect::<Vec<_>>(),
            vec!["O-2", "O-1"]
        );

        let (picked, _) = pick(
            Some(&s2),
            &[PickLineInput {
                product_code: "PEAR-CONF".to_owned(),
                picked_quantity: Quantity::Grams(550),
            }],
            ts("2026-03-04T07:40:00Z"),
        )
        .unwrap();
        // Handover before picked_at refused
        assert!(matches!(
            dispatch(
                Some(&picked),
                "C-1",
                "TRACK-22",
                ts("2026-03-04T07:39:00Z"),
                false,
                ts("2026-03-04T08:30:00Z"),
            ),
            Err(DispatchError {
                refusal: DispatchRefusal::HandoverTimestampOutOfBounds { .. },
                escalation: None,
            })
        ));
        assert_eq!(
            parse_delivery_outcome("delivered", None, None),
            Err(DeliveryOutcomeRefusal::DeliveryTimestampMissing)
        );
    }
}
