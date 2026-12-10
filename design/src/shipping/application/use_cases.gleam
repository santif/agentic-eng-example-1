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
import workflow/reaction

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
          case
            command.once(
              snap,
              fn(s) {
                case ports.lookup_journal(s, picker_id, request_id) {
                  Some(JournalEntry(fingerprint:, stage_name:)) ->
                    Some(#(fingerprint, stage_name))
                  None -> None
                }
              },
              fp,
              PickIdempotenceConflict,
              fn(s) {
                let ship_opt =
                  dict.get(s.shipments, order_number) |> option.from_result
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
                        ..s,
                        shipments: dict.insert(
                          s.shipments,
                          order_number,
                          updated,
                        ),
                      )
                    Ok(#(next_snap, st, events))
                  }
                }
              },
              fn(next_snap, fingerprint, stage_name) {
                ShippingSnapshot(
                  ..next_snap,
                  journal: dict.insert(
                    next_snap.journal,
                    #(picker_id, request_id),
                    JournalEntry(fingerprint:, stage_name:),
                  ),
                )
              },
            )
          {
            Error(e) -> Error(e)
            Ok(#(next, value, events)) -> Ok(TxOutput(next:, events:, value:))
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
        Error(#(refusal, Some(esc))) ->
          // UC-007 3d: atomically persist collected-after-cancellation escalation once per (kind, order_number)
          // in the same transaction while still returning the 409 shipment-cancelled refusal.
          Ok(TxOutput(
            next: ShippingSnapshot(
              ..snap,
              escalations: record_escalation_once(snap.escalations, esc),
            ),
            events: [],
            value: Error(refusal),
          ))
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
          Ok(TxOutput(
            next: next_snap,
            events:,
            value: Ok(#(carrier_id, tracking_number, handed_over_at)),
          ))
        }
      }
    })
  {
    Ok(Ok(v)) -> Ok(v)
    Ok(Error(r)) -> Error(Refusal(r))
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
      let #(next_snap, events, value) =
        reaction.once(
          snap,
          event_id,
          fn(s, id) { list.contains(s.handled_events, id) },
          fn(s, id) {
            ShippingSnapshot(..s, handled_events: [id, ..s.handled_events])
          },
          Nil,
          fn(s) {
            case incoming {
              OrderConfirmedIn(
                order_number:,
                delivery_date:,
                order_cut_off:,
                delivery_address:,
                delivery_note:,
                lines:,
                ..,
              ) -> {
                let next_shipments = case
                  dict.has_key(s.shipments, order_number)
                {
                  True -> s.shipments
                  False ->
                    dict.insert(
                      s.shipments,
                      order_number,
                      shipment.create_shipment(
                        order_number,
                        delivery_date,
                        order_cut_off,
                        delivery_address,
                        delivery_note,
                        lines,
                      ),
                    )
                }
                #(ShippingSnapshot(..s, shipments: next_shipments), [], Nil)
              }
              OrderCancelledIn(order_number:, ..) ->
                case dict.get(s.shipments, order_number) {
                  Error(Nil) -> #(s, [], Nil)
                  Ok(ship) -> {
                    let #(updated, esc_opt) =
                      shipment.cancel_shipment(ship, now)
                    let escalations = case esc_opt {
                      Some(e) -> record_escalation_once(s.escalations, e)
                      None -> s.escalations
                    }
                    #(
                      ShippingSnapshot(
                        ..s,
                        shipments: dict.insert(
                          s.shipments,
                          order_number,
                          updated,
                        ),
                        escalations:,
                      ),
                      [],
                      Nil,
                    )
                  }
                }
            }
          },
        )
      Ok(TxOutput(next: next_snap, events:, value:))
    })
  })
}

fn record_escalation_once(
  existing: List(shipment.ShippingEscalation),
  esc: shipment.ShippingEscalation,
) -> List(shipment.ShippingEscalation) {
  let already =
    list.any(existing, fn(e) {
      e.kind == esc.kind && e.order_number == esc.order_number
    })
  case already {
    True -> existing
    False -> list.append(existing, [esc])
  }
}
