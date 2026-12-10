//// Ordering application ports and command/reaction types.
//// @implements UC-001, UC-003, UC-009, UC-010, UC-011, UC-012, UC-013, ORD-R001, ORD-R002, ORD-R003, ORD-R004, ORD-R005, ORD-R006, ORD-R007, ORD-R008, ORD-R009

import gleam/dict.{type Dict}
import gleam/option.{type Option}
import ordering/domain/catalogue.{type CatalogueRefusal}
import ordering/domain/order.{
  type CancelRefusal, type LineRefundRefusal, type Order, type OrderLineInput,
  type OrderingEvent, type PlacementRefusal,
}
import ordering/domain/types.{
  type CancellationReason, type DeliveryAddress, type FailureReason,
  type PickedQuantity, type Product, type RefundRecord,
}
import timekit/calendar.{type Date}
import timekit/clock.{type Clock}
import timekit/timestamp.{type Timestamp}
import workflow/commit.{type CommitError}

pub type OrderingReplay {
  PlacedReplay(Order)
  CancelledReplay(order_number: String, reason: CancellationReason)
  RefundReplay(RefundRecord)
  ProductReplay(product_code: String)
}

pub type JournalEntry {
  JournalEntry(fingerprint: String, replay: OrderingReplay)
}

pub type OrderingSnapshot {
  OrderingSnapshot(
    products: Dict(String, Product),
    orders: Dict(String, Order),
    journal: Dict(#(String, String), JournalEntry),
    handled_events: List(String),
    next_order_seq: Int,
    next_refund_seq: Int,
  )
}

pub type TxOutput(a) {
  TxOutput(next: OrderingSnapshot, events: List(OrderingEvent), value: a)
}

pub type OrderingStore {
  OrderingStore(
    read_snapshot: fn() -> Result(OrderingSnapshot, String),
    transact_order: fn(
      fn(OrderingSnapshot) -> Result(TxOutput(Order), PlaceTxError),
    ) -> Result(Order, PlaceTxError),
    transact_cancel: fn(
      fn(OrderingSnapshot) ->
        Result(TxOutput(#(String, CancellationReason)), CancelTxError),
    ) -> Result(#(String, CancellationReason), CancelTxError),
    transact_refund: fn(
      fn(OrderingSnapshot) -> Result(TxOutput(RefundRecord), RefundTxError),
    ) -> Result(RefundRecord, RefundTxError),
    transact_catalogue: fn(
      fn(OrderingSnapshot) -> Result(TxOutput(String), CatalogueTxError),
    ) -> Result(String, CatalogueTxError),
    transact_reaction: fn(
      fn(OrderingSnapshot) -> Result(TxOutput(Nil), CommitError),
    ) -> Result(Nil, CommitError),
  )
}

pub type PlaceTxError {
  PlaceRefusal(PlacementRefusal)
  PlaceConflict
  PlaceCommit(CommitError)
}

pub type CancelTxError {
  CancelDomainRefusal(CancelRefusal)
  CancelIdempotenceConflict
  CancelCommit(CommitError)
}

pub type RefundTxError {
  RefundDomainRefusal(LineRefundRefusal)
  RefundIdempotenceConflict
  RefundCommit(CommitError)
}

pub type CatalogueTxError {
  CatalogueDomainRefusal(CatalogueRefusal)
  CatalogueIdempotenceConflict
  CatalogueCommit(CommitError)
}

pub type PlaceOrderInput {
  PlaceOrderInput(
    customer_id: String,
    customer_email: String,
    request_id: String,
    delivery_date: Date,
    delivery_address: DeliveryAddress,
    delivery_note: Option(String),
    lines: List(OrderLineInput),
  )
}

pub type IncomingEvent {
  PaymentAuthorizedIn(
    event_id: String,
    order_number: String,
    authorized_cents: Int,
    occurred_at: Timestamp,
  )
  PaymentDeclinedIn(
    event_id: String,
    order_number: String,
    reason: String,
    occurred_at: Timestamp,
  )
  PaymentLapsedIn(
    event_id: String,
    order_number: String,
    occurred_at: Timestamp,
  )
  PaymentCapturedIn(
    event_id: String,
    order_number: String,
    captured_cents: Int,
    released_cents: Int,
    occurred_at: Timestamp,
  )
  PaymentVoidedIn(
    event_id: String,
    order_number: String,
    released_cents: Int,
    occurred_at: Timestamp,
  )
  PaymentRefundedIn(
    event_id: String,
    order_number: String,
    refund_reference: String,
    amount_cents: Int,
    occurred_at: Timestamp,
  )
  ShipmentPickedIn(
    event_id: String,
    order_number: String,
    lines: Dict(String, PickedQuantity),
    occurred_at: Timestamp,
  )
  ShipmentUnfulfillableIn(
    event_id: String,
    order_number: String,
    occurred_at: Timestamp,
  )
  ShipmentDispatchedIn(
    event_id: String,
    order_number: String,
    carrier_id: String,
    tracking_number: String,
    handed_over_at: Timestamp,
    occurred_at: Timestamp,
  )
  ShipmentDeliveredIn(
    event_id: String,
    order_number: String,
    delivered_at: Timestamp,
    occurred_at: Timestamp,
  )
  DeliveryFailedIn(
    event_id: String,
    order_number: String,
    failure_reason: FailureReason,
    occurred_at: Timestamp,
  )
}

pub type OrderingDeps {
  OrderingDeps(store: OrderingStore, clock: Clock)
}

pub type TrackResult {
  Tracked(order: Order, now: Timestamp)
}

pub type TrackRefusal {
  TrackOrderNotFound
}

pub fn lookup_journal(
  snap: OrderingSnapshot,
  requester: String,
  request_id: String,
) -> Option(JournalEntry) {
  dict.get(snap.journal, #(requester, request_id)) |> option.from_result
}
