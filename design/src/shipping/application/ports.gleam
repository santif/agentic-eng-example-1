//// Shipping application ports, fingerprints, and incoming event types.
//// @implements UC-005, UC-006, UC-007, UC-008, SHP-R001, SHP-R002, ADR-0003

import gleam/dict.{type Dict}
import gleam/list
import gleam/option.{type Option}
import gleam/set.{type Set}
import gleam/string
import shipping/domain/shipment.{
  type DeliveryAddress, type DeliveryOutcomeRefusal, type DispatchRefusal,
  type PickLineInput, type PickRefusal, type Shipment, type ShipmentLine,
  type ShippingEscalation, type ShippingEvent, Grams, Pieces,
}
import timekit/calendar.{type Date}
import timekit/clock.{type Clock}
import timekit/timestamp.{type Timestamp}
import workflow/commit.{type CommitError}
import workflow/fingerprint.{IntVal, ListVal, ObjVal, StrVal}

pub type JournalEntry {
  JournalEntry(fingerprint: String, stage_name: String)
}

pub type ShippingSnapshot {
  ShippingSnapshot(
    shipments: Dict(String, Shipment),
    tracking_numbers: Set(String),
    journal: Dict(#(String, String), JournalEntry),
    handled_events: List(String),
    escalations: List(ShippingEscalation),
  )
}

pub type TxOutput(a) {
  TxOutput(next: ShippingSnapshot, events: List(ShippingEvent), value: a)
}

pub type PickTxError {
  PickDomainRefusal(PickRefusal)
  PickIdempotenceConflict
  PickCommit(CommitError)
}

pub type DispatchTxError {
  DispatchDomainRefusal(DispatchRefusal)
  DispatchCommit(CommitError)
}

pub type DeliveryTxError {
  DeliveryDomainRefusal(DeliveryOutcomeRefusal)
  DeliveryCommit(CommitError)
}

pub type ShippingStore {
  ShippingStore(
    read_snapshot: fn() -> Result(ShippingSnapshot, String),
    transact_pick: fn(
      fn(ShippingSnapshot) -> Result(TxOutput(String), PickTxError),
    ) -> Result(String, PickTxError),
    transact_dispatch: fn(
      fn(ShippingSnapshot) ->
        Result(
          TxOutput(Result(#(String, String, Timestamp), DispatchRefusal)),
          DispatchTxError,
        ),
    ) ->
      Result(
        Result(#(String, String, Timestamp), DispatchRefusal),
        DispatchTxError,
      ),
    transact_delivery: fn(
      fn(ShippingSnapshot) -> Result(TxOutput(String), DeliveryTxError),
    ) -> Result(String, DeliveryTxError),
    transact_reaction: fn(
      fn(ShippingSnapshot) -> Result(TxOutput(Nil), CommitError),
    ) -> Result(Nil, CommitError),
  )
}

pub type IncomingEvent {
  OrderConfirmedIn(
    event_id: String,
    order_number: String,
    delivery_date: Date,
    order_cut_off: Timestamp,
    delivery_address: DeliveryAddress,
    delivery_note: Option(String),
    lines: List(ShipmentLine),
  )
  OrderCancelledIn(event_id: String, order_number: String)
}

pub type ShippingDeps {
  ShippingDeps(store: ShippingStore, clock: Clock)
}

/// Canonical SHA-256 fingerprint for pick-shipment (ADR-0003: includes order_number, lines sorted by product_code).
pub fn pick_fingerprint(
  order_number: String,
  lines: List(PickLineInput),
) -> String {
  let sorted_lines =
    lines
    |> list.sort(fn(a, b) { string.compare(a.product_code, b.product_code) })
    |> list.map(fn(l) {
      let qty_val = case l.picked_quantity {
        Grams(g) -> ObjVal([#("grams", IntVal(g))])
        Pieces(p) -> ObjVal([#("pieces", IntVal(p))])
      }
      ObjVal([
        #("product_code", StrVal(l.product_code)),
        #("picked_quantity", qty_val),
      ])
    })
  fingerprint.digest("pick-shipment", [
    #("order_number", StrVal(order_number)),
    #("lines", ListVal(sorted_lines)),
  ])
}

pub fn lookup_journal(
  snap: ShippingSnapshot,
  requester: String,
  request_id: String,
) -> Option(JournalEntry) {
  dict.get(snap.journal, #(requester, request_id)) |> option.from_result
}
