//// Shipping use case handlers (UC-005..UC-008) and event reactions (SHP-R001, SHP-R002).
//// @implements UC-005, UC-006, UC-007, UC-008, SHP-R001, SHP-R002, BR-GEN-001, FR-GEN-008

import gleam/dict
import gleam/list
import gleam/option.{type Option, None, Some}
import gleam/set
import shipping/application/ports.{
  type IncomingEvent, type ShippingDeps, DeliveryCommit, DeliveryDomainRefusal,
  DispatchCommit, DispatchDomainRefusal, JournalEntry, OrderCancelledIn,
  OrderConfirmedIn, PickCommit, PickDomainRefusal, PickIdempotenceConflict,
  ShippingSnapshot, TxOutput,
}
import shipping/domain/shipment.{
  type DeliveryOutcomeRefusal, type DispatchRefusal, type PickLineInput,
  type PickRefusal, type Shipment,
}
import timekit/timestamp.{type Timestamp}
import workflow/command.{type Failure, Refusal, Unavailable}
import workflow/commit

pub type PickFailureRefusal {
  PickRequestConflict
  PickFailed(PickRefusal)
}

/// UC-005 View the picking list.
pub fn view_picking_list(
  deps: ShippingDeps,
) -> Result(List(Shipment), Failure(Nil)) {
  let now = deps.clock.now()
  case deps.store.read_snapshot() {
    Error(reason) -> Error(Unavailable(reason))
    Ok(snap) -> Ok(shipment.picking_list(dict.values(snap.shipments), now))
  }
}

/// UC-006 Pick a shipment.
pub fn pick_shipment(
  deps: ShippingDeps,
  picker_id: String,
  request_id: String,
  order_number: String,
  lines: List(PickLineInput),
) -> Result(String, Failure(PickFailureRefusal)) {
  // Check picking-result-unreadable (blank product_code) before idempotence per x-spec-refusals priority
  case shipment.check_picking_readability(lines) {
    Error(problems) ->
      Error(Refusal(PickFailed(shipment.PickingResultUnreadable(problems))))
    Ok(Nil) -> {
      let fp = ports.pick_fingerprint(order_number, lines)
      let now = deps.clock.now()
      case
        deps.store.transact_pick(fn(snap) {
          case ports.lookup_journal(snap, picker_id, request_id) {
            Some(JournalEntry(fingerprint:, stage_name:)) if fingerprint == fp ->
              Ok(TxOutput(next: snap, events: [], value: stage_name))
            Some(_) -> Error(PickIdempotenceConflict)
            None -> {
              let ship_opt =
                dict.get(snap.shipments, order_number) |> option.from_result
              case shipment.pick(ship_opt, lines, now) {
                Error(r) -> Error(PickDomainRefusal(r))
                Ok(#(updated, evt_opt)) -> {
                  let st = shipment.stage_name(updated.stage)
                  let events = case evt_opt {
                    Some(e) -> [e]
                    None -> []
                  }
                  let next_snap =
                    ShippingSnapshot(
                      ..snap,
                      shipments: dict.insert(
                        snap.shipments,
                        order_number,
                        updated,
                      ),
                      journal: dict.insert(
                        snap.journal,
                        #(picker_id, request_id),
                        JournalEntry(fingerprint: fp, stage_name: st),
                      ),
                    )
                  Ok(TxOutput(next: next_snap, events:, value: st))
                }
              }
            }
          }
        })
      {
        Ok(st) -> Ok(st)
        Error(PickIdempotenceConflict) -> Error(Refusal(PickRequestConflict))
        Error(PickDomainRefusal(r)) -> Error(Refusal(PickFailed(r)))
        Error(PickCommit(commit.Conflict)) ->
          Error(Unavailable("optimistic concurrency conflict"))
        Error(PickCommit(commit.Unavailable(r))) -> Error(Unavailable(r))
      }
    }
  }
}

/// UC-007 Dispatch a shipment.
pub fn dispatch_shipment(
  deps: ShippingDeps,
  carrier_id: String,
  order_number: String,
  tracking_number: String,
  handed_over_at: Timestamp,
) -> Result(#(String, String, Timestamp), Failure(DispatchRefusal)) {
  let now = deps.clock.now()
  case
    deps.store.transact_dispatch(fn(snap) {
      let ship_opt =
        dict.get(snap.shipments, order_number) |> option.from_result
      case
        shipment.dispatch(
          ship_opt,
          carrier_id,
          tracking_number,
          handed_over_at,
          snap.tracking_numbers,
          now,
        )
      {
        Error(#(refusal, None)) -> Error(DispatchDomainRefusal(refusal))
        Error(#(refusal, Some(esc))) -> {
          // Persist collected-after-cancellation escalation even though response is 409 shipment-cancelled!
          let _ =
            deps.store.transact_reaction(fn(s2) {
              Ok(TxOutput(
                next: ShippingSnapshot(
                  ..s2,
                  escalations: list.append(s2.escalations, [esc]),
                ),
                events: [],
                value: Nil,
              ))
            })
          Error(DispatchDomainRefusal(refusal))
        }
        Ok(#(updated, evt_opt)) -> {
          let events = case evt_opt {
            Some(e) -> [e]
            None -> []
          }
          let next_snap =
            ShippingSnapshot(
              ..snap,
              shipments: dict.insert(snap.shipments, order_number, updated),
              tracking_numbers: set.insert(
                snap.tracking_numbers,
                tracking_number,
              ),
            )
          Ok(
            TxOutput(next: next_snap, events:, value: #(
              carrier_id,
              tracking_number,
              handed_over_at,
            )),
          )
        }
      }
    })
  {
    Ok(v) -> Ok(v)
    Error(DispatchDomainRefusal(r)) -> Error(Refusal(r))
    Error(DispatchCommit(commit.Conflict)) ->
      Error(Unavailable("optimistic concurrency conflict"))
    Error(DispatchCommit(commit.Unavailable(r))) -> Error(Unavailable(r))
  }
}

/// UC-008 Report a delivery outcome.
pub fn report_delivery_outcome(
  deps: ShippingDeps,
  carrier_id: String,
  order_number: String,
  outcome_raw: String,
  delivered_at_opt: Option(Timestamp),
  failure_reason_opt: Option(String),
) -> Result(String, Failure(DeliveryOutcomeRefusal)) {
  case
    shipment.parse_delivery_outcome(
      outcome_raw,
      delivered_at_opt,
      failure_reason_opt,
    )
  {
    Error(r) -> Error(Refusal(r))
    Ok(outcome) -> {
      let now = deps.clock.now()
      case
        deps.store.transact_delivery(fn(snap) {
          let ship_opt =
            dict.get(snap.shipments, order_number) |> option.from_result
          case
            shipment.report_delivery_outcome(ship_opt, carrier_id, outcome, now)
          {
            Error(r) -> Error(DeliveryDomainRefusal(r))
            Ok(#(updated, evt_opt)) -> {
              let events = case evt_opt {
                Some(e) -> [e]
                None -> []
              }
              let next_snap =
                ShippingSnapshot(
                  ..snap,
                  shipments: dict.insert(snap.shipments, order_number, updated),
                )
              Ok(TxOutput(
                next: next_snap,
                events:,
                value: shipment.stage_name(updated.stage),
              ))
            }
          }
        })
      {
        Ok(st) -> Ok(st)
        Error(DeliveryDomainRefusal(r)) -> Error(Refusal(r))
        Error(DeliveryCommit(commit.Conflict)) ->
          Error(Unavailable("optimistic concurrency conflict"))
        Error(DeliveryCommit(commit.Unavailable(r))) -> Error(Unavailable(r))
      }
    }
  }
}

/// Handles incoming Ordering events (SHP-R001, SHP-R002) idempotently.
pub fn handle_event(
  deps: ShippingDeps,
  incoming: IncomingEvent,
) -> Result(Nil, String) {
  let event_id = case incoming {
    OrderConfirmedIn(event_id:, ..) -> event_id
    OrderCancelledIn(event_id:, ..) -> event_id
  }
  let now = deps.clock.now()
  commit.attempt(3, fn() {
    deps.store.transact_reaction(fn(snap) {
      case list.contains(snap.handled_events, event_id) {
        True -> Ok(TxOutput(next: snap, events: [], value: Nil))
        False -> {
          let handled_events = [event_id, ..snap.handled_events]
          case incoming {
            OrderConfirmedIn(
              order_number:,
              delivery_date:,
              order_cut_off:,
              delivery_address:,
              lines:,
              ..,
            ) -> {
              let next_shipments = case
                dict.has_key(snap.shipments, order_number)
              {
                True -> snap.shipments
                False ->
                  dict.insert(
                    snap.shipments,
                    order_number,
                    shipment.create_shipment(
                      order_number,
                      delivery_date,
                      order_cut_off,
                      delivery_address,
                      lines,
                    ),
                  )
              }
              Ok(TxOutput(
                next: ShippingSnapshot(
                  ..snap,
                  shipments: next_shipments,
                  handled_events:,
                ),
                events: [],
                value: Nil,
              ))
            }
            OrderCancelledIn(order_number:, ..) ->
              case dict.get(snap.shipments, order_number) {
                Error(Nil) ->
                  Ok(TxOutput(
                    next: ShippingSnapshot(..snap, handled_events:),
                    events: [],
                    value: Nil,
                  ))
                Ok(s) -> {
                  let #(updated, esc_opt) = shipment.cancel_shipment(s, now)
                  let escalations = case esc_opt {
                    Some(e) -> list.append(snap.escalations, [e])
                    None -> snap.escalations
                  }
                  Ok(TxOutput(
                    next: ShippingSnapshot(
                      ..snap,
                      shipments: dict.insert(
                        snap.shipments,
                        order_number,
                        updated,
                      ),
                      handled_events:,
                      escalations:,
                    ),
                    events: [],
                    value: Nil,
                  ))
                }
              }
          }
        }
      }
    })
  })
}
