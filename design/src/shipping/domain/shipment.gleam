//// Shipping aggregate, stage-typed state machine, and pure decision functions.
//// @implements BR-SHP-001, BR-SHP-002, BR-SHP-003, BR-SHP-004, BR-SHP-005, BR-SHP-006, BR-SHP-007, BR-SHP-008, BR-SHP-009, BR-SHP-010, BR-SHP-011, BR-SHP-012, BR-SHP-013, BR-SHP-014, BR-SHP-015, UC-005, UC-006, UC-007, UC-008, SHP-R001, SHP-R002, ADR-0009

import gleam/dict
import gleam/list
import gleam/option.{type Option, None, Some}
import gleam/order
import gleam/set.{type Set}
import gleam/string
import timekit/calendar.{type Date}
import timekit/timestamp.{type Timestamp}

pub type SellingMethod {
  Weighed
  Unit
}

pub type Quantity {
  Grams(Int)
  Pieces(Int)
}

pub type DeliveryAddress {
  DeliveryAddress(
    recipient_name: String,
    street_and_number: String,
    city: String,
    postcode: String,
  )
}

pub type ShipmentLine {
  ShipmentLine(
    product_code: String,
    product_name: String,
    selling_method: SellingMethod,
    requested_quantity: Quantity,
    picked_quantity: Option(Quantity),
  )
}

pub type FailureReason {
  RecipientAbsent
  ParcelDamaged
  ParcelLost
}

pub type DeliveryOutcomeInput {
  DeliveredInput(delivered_at: Timestamp)
  FailedInput(failure_reason: FailureReason)
}

pub type ShipmentStage {
  AwaitingPicking
  Picked(picked_at: Timestamp)
  Unfulfillable(picked_at: Timestamp)
  Dispatched(
    picked_at: Timestamp,
    carrier_id: String,
    tracking_number: String,
    handed_over_at: Timestamp,
    dispatch_recorded_at: Timestamp,
  )
  Delivered(
    picked_at: Timestamp,
    carrier_id: String,
    tracking_number: String,
    handed_over_at: Timestamp,
    dispatch_recorded_at: Timestamp,
    delivered_at: Timestamp,
  )
  DeliveryFailed(
    picked_at: Timestamp,
    carrier_id: String,
    tracking_number: String,
    handed_over_at: Timestamp,
    dispatch_recorded_at: Timestamp,
    failure_reason: FailureReason,
  )
  Cancelled(cancelled_at: Timestamp, prior_picked_at: Option(Timestamp))
}

pub type Shipment {
  Shipment(
    order_number: String,
    delivery_date: Date,
    order_cut_off: Timestamp,
    delivery_address: DeliveryAddress,
    delivery_note: Option(String),
    lines: List(ShipmentLine),
    stage: ShipmentStage,
  )
}

pub type PickLineInput {
  PickLineInput(product_code: String, picked_quantity: Quantity)
}

pub type PickingProblem {
  ProductCodeBlank(line_position: Int)
}

pub type PickingViolation {
  LineNotCovered(product_code: String)
  LineRepeated(product_code: String)
  LineNotOnShipment(product_code: String)
  WeightOutOfBounds(product_code: String, upper_weight_limit_grams: Int)
  WeightRequired(product_code: String, upper_weight_limit_grams: Int)
  PieceCountOutOfBounds(product_code: String, requested_pieces: Int)
  PieceCountRequired(product_code: String, requested_pieces: Int)
}

pub type PickRefusal {
  PickingResultUnreadable(problems: List(PickingProblem))
  PickShipmentNotFound
  PickingConflict
  ShipmentNotAwaitingPicking(stage: String)
  OrderCutOffNotReached(order_cut_off: Timestamp)
  PickingResultInvalid(violations: List(PickingViolation))
}

pub type DispatchRefusal {
  TrackingNumberMalformed
  DispatchShipmentNotFound
  DispatchConflict
  ShipmentCancelled
  ShipmentNotPicked(stage: String)
  HandoverTimestampOutOfBounds(earliest: Timestamp, latest: Timestamp)
  TrackingNumberTaken
}

pub type DeliveryOutcomeRefusal {
  DeliveryOutcomeUnknown
  DeliveryTimestampMissing
  FailureReasonUnknown
  DeliveryShipmentNotFound
  NotTheDispatchingCarrier
  DeliveryOutcomeConflict
  ShipmentNotDispatched(stage: String)
  DeliveryTimestampOutOfBounds(earliest: Timestamp, latest: Timestamp)
}

pub type EscalationKind {
  CancelledAfterHandover
  CollectedAfterCancellation
}

pub type ShippingEscalation {
  ShippingEscalation(
    kind: EscalationKind,
    order_number: String,
    carrier_id: String,
    tracking_number: String,
    handed_over_at: Timestamp,
    recorded_at: Timestamp,
  )
}

pub type ShippingEvent {
  ShipmentPickedEvent(
    order_number: String,
    lines: List(#(String, Quantity)),
    occurred_at: Timestamp,
  )
  ShipmentUnfulfillableEvent(order_number: String, occurred_at: Timestamp)
  ShipmentDispatchedEvent(
    order_number: String,
    carrier_id: String,
    tracking_number: String,
    handed_over_at: Timestamp,
    occurred_at: Timestamp,
  )
  ShipmentDeliveredEvent(
    order_number: String,
    delivered_at: Timestamp,
    occurred_at: Timestamp,
  )
  DeliveryFailedEvent(
    order_number: String,
    failure_reason: FailureReason,
    occurred_at: Timestamp,
  )
}

pub fn stage_name(stage: ShipmentStage) -> String {
  case stage {
    AwaitingPicking -> "awaiting-picking"
    Picked(..) -> "picked"
    Unfulfillable(..) -> "unfulfillable"
    Dispatched(..) -> "dispatched"
    Delivered(..) -> "delivered"
    DeliveryFailed(..) -> "delivery-failed"
    Cancelled(..) -> "cancelled"
  }
}

pub fn failure_reason_to_string(reason: FailureReason) -> String {
  case reason {
    RecipientAbsent -> "recipient-absent"
    ParcelDamaged -> "parcel-damaged"
    ParcelLost -> "parcel-lost"
  }
}

pub fn parse_failure_reason(raw: String) -> Result(FailureReason, Nil) {
  case raw {
    "recipient-absent" -> Ok(RecipientAbsent)
    "parcel-damaged" -> Ok(ParcelDamaged)
    "parcel-lost" -> Ok(ParcelLost)
    _ -> Error(Nil)
  }
}

/// Computes the 10% weight tolerance upper bound (BR-SHP-003, ADR-0009).
pub fn upper_weight_limit_grams(line: ShipmentLine) -> Option(Int) {
  case line.selling_method, line.requested_quantity {
    Weighed, Grams(g) -> Some(g + g / 10)
    _, _ -> None
  }
}

/// Returns True iff `n` is a Unicode `White_Space` code point (matching Rust's `char::is_whitespace()`).
fn is_unicode_whitespace(n: Int) -> Bool {
  case n {
    0x0009
    | 0x000A
    | 0x000B
    | 0x000C
    | 0x000D
    | 0x0020
    | 0x0085
    | 0x00A0
    | 0x1680
    | 0x2000
    | 0x2001
    | 0x2002
    | 0x2003
    | 0x2004
    | 0x2005
    | 0x2006
    | 0x2007
    | 0x2008
    | 0x2009
    | 0x200A
    | 0x2028
    | 0x2029
    | 0x202F
    | 0x205F
    | 0x3000 -> True
    _ -> False
  }
}

/// Returns True iff `n` is a Unicode control character (C0, DEL, or C1; matching Rust's `char::is_control()`).
fn is_unicode_control(n: Int) -> Bool {
  n < 0x0020 || n == 0x007F || { n >= 0x0080 && n <= 0x009F }
}

/// Validates tracking number form (BR-SHP-009):
/// 1..=64 Unicode code points (scalar values), no Unicode control characters
/// (U+0000..=U+001F, U+007F, U+0080..=U+009F), and visible characters (neither
/// Unicode White_Space nor control) at both first and last positions.
/// Uses explicit Unicode White_Space code points so Gleam matches Rust's `str::trim()` identically.
pub fn is_valid_tracking_number(value: String) -> Bool {
  let cps = string.to_utf_codepoints(value)
  let len = list.length(cps)
  case len >= 1 && len <= 64 {
    False -> False
    True -> {
      let first_ok = case list.first(cps) {
        Ok(cp) -> {
          let n = string.utf_codepoint_to_int(cp)
          !is_unicode_whitespace(n) && !is_unicode_control(n)
        }
        Error(Nil) -> False
      }
      let last_ok = case list.last(cps) {
        Ok(cp) -> {
          let n = string.utf_codepoint_to_int(cp)
          !is_unicode_whitespace(n) && !is_unicode_control(n)
        }
        Error(Nil) -> False
      }
      first_ok
      && last_ok
      && list.all(cps, fn(cp) {
        !is_unicode_control(string.utf_codepoint_to_int(cp))
      })
    }
  }
}

/// SHP-R001 Create shipment on Order Confirmed (BR-SHP-001).
pub fn create_shipment(
  order_number: String,
  delivery_date: Date,
  order_cut_off: Timestamp,
  delivery_address: DeliveryAddress,
  delivery_note: Option(String),
  lines: List(ShipmentLine),
) -> Shipment {
  Shipment(
    order_number:,
    delivery_date:,
    order_cut_off:,
    delivery_address:,
    delivery_note:,
    lines:,
    stage: AwaitingPicking,
  )
}

/// UC-005 View the picking list: eligible shipments awaiting picking with `now >= order_cut_off`,
/// sorted by earliest delivery date (then order number).
pub fn picking_list(
  shipments: List(Shipment),
  now: Timestamp,
) -> List(Shipment) {
  shipments
  |> list.filter(fn(s) {
    case s.stage {
      AwaitingPicking -> timestamp.is_at_or_after(now, s.order_cut_off)
      _ -> False
    }
  })
  |> list.sort(fn(a, b) {
    case calendar.compare(a.delivery_date, b.delivery_date) {
      order.Eq -> string.compare(a.order_number, b.order_number)
      other -> other
    }
  })
}

/// Validates structural readability of picking lines (blank product_code -> 400 picking-result-unreadable).
pub fn check_picking_readability(
  lines: List(PickLineInput),
) -> Result(Nil, List(PickingProblem)) {
  let problems =
    lines
    |> list.index_map(fn(line, idx) { #(idx + 1, line) })
    |> list.filter_map(fn(pair) {
      let #(pos, line) = pair
      case string.is_empty(string.trim(line.product_code)) {
        True -> Ok(ProductCodeBlank(pos))
        False -> Error(Nil)
      }
    })
  case problems {
    [] -> Ok(Nil)
    _ -> Error(problems)
  }
}

/// UC-006 Pick a shipment (BR-SHP-002 .. BR-SHP-007).
pub fn pick(
  shipment_opt: Option(Shipment),
  submitted: List(PickLineInput),
  now: Timestamp,
) -> Result(#(Shipment, Option(ShippingEvent)), PickRefusal) {
  case check_picking_readability(submitted) {
    Error(problems) -> Error(PickingResultUnreadable(problems))
    Ok(Nil) ->
      case shipment_opt {
        None -> Error(PickShipmentNotFound)
        Some(shipment) ->
          case shipment.stage {
            // Extension 2a: already picked/unfulfillable -> identical replay or picking-conflict
            Picked(..) | Unfulfillable(..) ->
              case matches_recorded_picking(shipment, submitted) {
                True -> Ok(#(shipment, None))
                False -> Error(PickingConflict)
              }
            AwaitingPicking ->
              case timestamp.is_at_or_after(now, shipment.order_cut_off) {
                False -> Error(OrderCutOffNotReached(shipment.order_cut_off))
                True ->
                  case validate_picking_lines(shipment, submitted) {
                    Error(violations) -> Error(PickingResultInvalid(violations))
                    Ok(picked_map) -> {
                      let updated_lines =
                        list.map(shipment.lines, fn(l) {
                          let pq =
                            dict.get(picked_map, l.product_code)
                            |> option.from_result
                          ShipmentLine(..l, picked_quantity: pq)
                        })
                      let any_positive =
                        list.any(updated_lines, fn(l) {
                          case l.picked_quantity {
                            Some(Grams(g)) -> g > 0
                            Some(Pieces(p)) -> p > 0
                            None -> False
                          }
                        })
                      case any_positive {
                        True -> {
                          let updated =
                            Shipment(
                              ..shipment,
                              lines: updated_lines,
                              stage: Picked(picked_at: now),
                            )
                          let evt_lines =
                            list.filter_map(updated_lines, fn(l) {
                              case l.picked_quantity {
                                Some(q) -> Ok(#(l.product_code, q))
                                None -> Error(Nil)
                              }
                            })
                          Ok(#(
                            updated,
                            Some(ShipmentPickedEvent(
                              shipment.order_number,
                              evt_lines,
                              now,
                            )),
                          ))
                        }
                        False -> {
                          let updated =
                            Shipment(
                              ..shipment,
                              lines: updated_lines,
                              stage: Unfulfillable(picked_at: now),
                            )
                          Ok(#(
                            updated,
                            Some(ShipmentUnfulfillableEvent(
                              shipment.order_number,
                              now,
                            )),
                          ))
                        }
                      }
                    }
                  }
              }
            other -> Error(ShipmentNotAwaitingPicking(stage_name(other)))
          }
      }
  }
}

fn matches_recorded_picking(
  shipment: Shipment,
  submitted: List(PickLineInput),
) -> Bool {
  case list.length(shipment.lines) == list.length(submitted) {
    False -> False
    True -> {
      let submitted_map =
        submitted
        |> list.map(fn(l) { #(l.product_code, l.picked_quantity) })
        |> dict.from_list
      case dict.size(submitted_map) == list.length(shipment.lines) {
        False -> False
        True ->
          list.all(shipment.lines, fn(l) {
            case dict.get(submitted_map, l.product_code), l.picked_quantity {
              Ok(q1), Some(q2) -> q1 == q2
              _, _ -> False
            }
          })
      }
    }
  }
}

fn validate_picking_lines(
  shipment: Shipment,
  submitted: List(PickLineInput),
) -> Result(dict.Dict(String, Quantity), List(PickingViolation)) {
  let expected_by_code =
    shipment.lines
    |> list.map(fn(l) { #(l.product_code, l) })
    |> dict.from_list

  let #(seen, violations_rev, valid_map) =
    list.fold(submitted, #(set.new(), [], dict.new()), fn(acc, input) {
      let #(seen_codes, errs, ok_map) = acc
      case set.contains(seen_codes, input.product_code) {
        True -> #(
          seen_codes,
          [LineRepeated(input.product_code), ..errs],
          ok_map,
        )
        False -> {
          let next_seen = set.insert(seen_codes, input.product_code)
          case dict.get(expected_by_code, input.product_code) {
            Error(Nil) -> #(
              next_seen,
              [LineNotOnShipment(input.product_code), ..errs],
              ok_map,
            )
            Ok(line) ->
              case
                line.selling_method,
                line.requested_quantity,
                input.picked_quantity
              {
                Weighed, Grams(req_g), Grams(picked_g) -> {
                  let upper = req_g + req_g / 10
                  case picked_g >= 0 && picked_g <= upper {
                    True -> #(
                      next_seen,
                      errs,
                      dict.insert(ok_map, line.product_code, Grams(picked_g)),
                    )
                    False -> #(
                      next_seen,
                      [WeightOutOfBounds(line.product_code, upper), ..errs],
                      ok_map,
                    )
                  }
                }
                Weighed, Grams(req_g), Pieces(_) -> {
                  let upper = req_g + req_g / 10
                  #(
                    next_seen,
                    [WeightRequired(line.product_code, upper), ..errs],
                    ok_map,
                  )
                }
                Unit, Pieces(req_p), Pieces(picked_p) ->
                  case picked_p >= 0 && picked_p <= req_p {
                    True -> #(
                      next_seen,
                      errs,
                      dict.insert(ok_map, line.product_code, Pieces(picked_p)),
                    )
                    False -> #(
                      next_seen,
                      [PieceCountOutOfBounds(line.product_code, req_p), ..errs],
                      ok_map,
                    )
                  }
                Unit, Pieces(req_p), Grams(_) -> #(
                  next_seen,
                  [PieceCountRequired(line.product_code, req_p), ..errs],
                  ok_map,
                )
                _, _, _ -> #(
                  next_seen,
                  [LineNotOnShipment(input.product_code), ..errs],
                  ok_map,
                )
              }
          }
        }
      }
    })

  let missing_violations =
    shipment.lines
    |> list.filter_map(fn(l) {
      case set.contains(seen, l.product_code) {
        True -> Error(Nil)
        False -> Ok(LineNotCovered(l.product_code))
      }
    })

  let all_violations =
    list.append(list.reverse(violations_rev), missing_violations)
  case all_violations {
    [] -> Ok(valid_map)
    _ -> Error(all_violations)
  }
}

/// UC-007 Dispatch a shipment (BR-SHP-008, BR-SHP-009, BR-SHP-010, BR-SHP-015).
/// Returns `#(updated_shipment, optional_event)` or `#(DispatchRefusal, optional_escalation)`.
pub fn dispatch(
  shipment_opt: Option(Shipment),
  carrier_id: String,
  tracking_number: String,
  handed_over_at: Timestamp,
  taken_tracking_numbers: Set(String),
  now: Timestamp,
) -> Result(
  #(Shipment, Option(ShippingEvent)),
  #(DispatchRefusal, Option(ShippingEscalation)),
) {
  case is_valid_tracking_number(tracking_number) {
    False -> Error(#(TrackingNumberMalformed, None))
    True ->
      case shipment_opt {
        None -> Error(#(DispatchShipmentNotFound, None))
        Some(shipment) ->
          case shipment.stage {
            // Extension 2a / 2b: already dispatched/delivered/delivery-failed -> replay or dispatch-conflict
            Dispatched(
              carrier_id: rec_c,
              tracking_number: rec_t,
              handed_over_at: rec_h,
              ..,
            )
            | Delivered(
                carrier_id: rec_c,
                tracking_number: rec_t,
                handed_over_at: rec_h,
                ..,
              )
            | DeliveryFailed(
                carrier_id: rec_c,
                tracking_number: rec_t,
                handed_over_at: rec_h,
                ..,
              ) ->
              case
                rec_c == carrier_id
                && rec_t == tracking_number
                && rec_h == handed_over_at
              {
                True -> Ok(#(shipment, None))
                False -> Error(#(DispatchConflict, None))
              }

            // Extension 3d: cancelled (from picked) with valid handover & unused tracking -> escalate!
            Cancelled(prior_picked_at: Some(picked_at), ..) -> {
              let handover_valid =
                timestamp.is_at_or_after(handed_over_at, picked_at)
                && timestamp.is_at_or_before(handed_over_at, now)
              let tracking_free =
                !set.contains(taken_tracking_numbers, tracking_number)
              let esc = case handover_valid && tracking_free {
                True ->
                  Some(ShippingEscalation(
                    kind: CollectedAfterCancellation,
                    order_number: shipment.order_number,
                    carrier_id:,
                    tracking_number:,
                    handed_over_at:,
                    recorded_at: now,
                  ))
                False -> None
              }
              Error(#(ShipmentCancelled, esc))
            }

            Cancelled(prior_picked_at: None, ..) ->
              Error(#(ShipmentCancelled, None))

            Picked(picked_at:) ->
              case
                timestamp.is_at_or_after(handed_over_at, picked_at)
                && timestamp.is_at_or_before(handed_over_at, now)
              {
                False ->
                  Error(#(
                    HandoverTimestampOutOfBounds(
                      earliest: picked_at,
                      latest: now,
                    ),
                    None,
                  ))
                True ->
                  case set.contains(taken_tracking_numbers, tracking_number) {
                    True -> Error(#(TrackingNumberTaken, None))
                    False -> {
                      let updated =
                        Shipment(
                          ..shipment,
                          stage: Dispatched(
                            picked_at:,
                            carrier_id:,
                            tracking_number:,
                            handed_over_at:,
                            dispatch_recorded_at: now,
                          ),
                        )
                      Ok(#(
                        updated,
                        Some(ShipmentDispatchedEvent(
                          order_number: shipment.order_number,
                          carrier_id:,
                          tracking_number:,
                          handed_over_at:,
                          occurred_at: now,
                        )),
                      ))
                    }
                  }
              }

            other -> Error(#(ShipmentNotPicked(stage_name(other)), None))
          }
      }
  }
}

/// Parses raw outcome fields for UC-008 following exact refusal priority.
pub fn parse_delivery_outcome(
  outcome_raw: String,
  delivered_at_opt: Option(Timestamp),
  failure_reason_opt: Option(String),
) -> Result(DeliveryOutcomeInput, DeliveryOutcomeRefusal) {
  case outcome_raw {
    "delivered" ->
      case delivered_at_opt {
        Some(ts) -> Ok(DeliveredInput(ts))
        None -> Error(DeliveryTimestampMissing)
      }
    "failed" ->
      case failure_reason_opt {
        Some(raw) ->
          case parse_failure_reason(raw) {
            Ok(reason) -> Ok(FailedInput(reason))
            Error(Nil) -> Error(FailureReasonUnknown)
          }
        None -> Error(FailureReasonUnknown)
      }
    _ -> Error(DeliveryOutcomeUnknown)
  }
}

/// UC-008 Report a delivery outcome (BR-SHP-011, BR-SHP-013, BR-SHP-014).
pub fn report_delivery_outcome(
  shipment_opt: Option(Shipment),
  carrier_id: String,
  outcome: DeliveryOutcomeInput,
  now: Timestamp,
) -> Result(#(Shipment, Option(ShippingEvent)), DeliveryOutcomeRefusal) {
  case shipment_opt {
    None -> Error(DeliveryShipmentNotFound)
    Some(shipment) ->
      case shipment.stage {
        Delivered(carrier_id: rec_c, delivered_at: rec_d, ..) ->
          case rec_c == carrier_id {
            False -> Error(NotTheDispatchingCarrier)
            True ->
              case outcome {
                DeliveredInput(d) if d == rec_d -> Ok(#(shipment, None))
                _ -> Error(DeliveryOutcomeConflict)
              }
          }
        DeliveryFailed(carrier_id: rec_c, failure_reason: rec_r, ..) ->
          case rec_c == carrier_id {
            False -> Error(NotTheDispatchingCarrier)
            True ->
              case outcome {
                FailedInput(r) if r == rec_r -> Ok(#(shipment, None))
                _ -> Error(DeliveryOutcomeConflict)
              }
          }
        Dispatched(
          picked_at:,
          carrier_id: rec_c,
          tracking_number:,
          handed_over_at:,
          dispatch_recorded_at:,
        ) ->
          case rec_c == carrier_id {
            False -> Error(NotTheDispatchingCarrier)
            True ->
              case outcome {
                DeliveredInput(delivered_at) ->
                  case
                    timestamp.is_at_or_after(delivered_at, handed_over_at)
                    && timestamp.is_at_or_before(delivered_at, now)
                  {
                    False ->
                      Error(DeliveryTimestampOutOfBounds(
                        earliest: handed_over_at,
                        latest: now,
                      ))
                    True -> {
                      let updated =
                        Shipment(
                          ..shipment,
                          stage: Delivered(
                            picked_at:,
                            carrier_id: rec_c,
                            tracking_number:,
                            handed_over_at:,
                            dispatch_recorded_at:,
                            delivered_at:,
                          ),
                        )
                      Ok(#(
                        updated,
                        Some(ShipmentDeliveredEvent(
                          shipment.order_number,
                          delivered_at,
                          now,
                        )),
                      ))
                    }
                  }
                FailedInput(failure_reason) -> {
                  let updated =
                    Shipment(
                      ..shipment,
                      stage: DeliveryFailed(
                        picked_at:,
                        carrier_id: rec_c,
                        tracking_number:,
                        handed_over_at:,
                        dispatch_recorded_at:,
                        failure_reason:,
                      ),
                    )
                  Ok(#(
                    updated,
                    Some(DeliveryFailedEvent(
                      shipment.order_number,
                      failure_reason,
                      now,
                    )),
                  ))
                }
              }
          }
        other -> Error(ShipmentNotDispatched(stage_name(other)))
      }
  }
}

/// SHP-R002 Cancel shipment before handover (BR-SHP-012).
pub fn cancel_shipment(
  shipment: Shipment,
  now: Timestamp,
) -> #(Shipment, Option(ShippingEscalation)) {
  case shipment.stage {
    AwaitingPicking -> #(
      Shipment(
        ..shipment,
        stage: Cancelled(cancelled_at: now, prior_picked_at: None),
      ),
      None,
    )
    Picked(picked_at:) -> #(
      Shipment(
        ..shipment,
        stage: Cancelled(cancelled_at: now, prior_picked_at: Some(picked_at)),
      ),
      None,
    )
    Unfulfillable(..) | Cancelled(..) -> #(shipment, None)
    Dispatched(carrier_id:, tracking_number:, handed_over_at:, ..)
    | Delivered(carrier_id:, tracking_number:, handed_over_at:, ..)
    | DeliveryFailed(carrier_id:, tracking_number:, handed_over_at:, ..) -> #(
      shipment,
      Some(ShippingEscalation(
        kind: CancelledAfterHandover,
        order_number: shipment.order_number,
        carrier_id:,
        tracking_number:,
        handed_over_at:,
        recorded_at: now,
      )),
    )
  }
}
