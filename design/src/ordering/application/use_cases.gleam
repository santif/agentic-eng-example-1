//// Ordering use case handlers (UC-001, UC-003, UC-009, UC-010, UC-011, UC-012, UC-013)
//// and asynchronous event reaction handlers (ORD-R001 through ORD-R009).
//// @implements UC-001, UC-003, UC-009, UC-010, UC-011, UC-012, UC-013, ORD-R001, ORD-R002, ORD-R003, ORD-R004, ORD-R005, ORD-R006, ORD-R007, ORD-R008, ORD-R009, BR-GEN-001, BR-GEN-002, FR-GEN-008, FR-GEN-009, FR-GEN-012, FR-GEN-013

import gleam/dict
import gleam/list
import gleam/option.{None, Some}
import ordering/application/fingerprints
import ordering/application/ports.{
  type IncomingEvent, type OrderingDeps, type OrderingReplay,
  type OrderingSnapshot, type PlaceOrderInput, type TrackRefusal,
  type TrackResult, CancelledReplay, CatalogueCommit, CatalogueDomainRefusal,
  CatalogueIdempotenceConflict, DeliveryFailedIn, JournalEntry, OrderingSnapshot,
  PaymentAuthorizedIn, PaymentCapturedIn, PaymentDeclinedIn, PaymentLapsedIn,
  PaymentRefundedIn, PaymentVoidedIn, PlaceCommit, PlaceConflict, PlaceRefusal,
  PlacedReplay, ProductReplay, RefundCommit, RefundDomainRefusal,
  RefundIdempotenceConflict, RefundReplay, ShipmentDeliveredIn,
  ShipmentDispatchedIn, ShipmentPickedIn, ShipmentUnfulfillableIn,
  TrackOrderNotFound, Tracked, TxOutput,
}
import ordering/domain/catalogue.{type CatalogueRefusal}
import ordering/domain/order.{
  type CancelRefusal, type LineRefundRefusal, type Order, type PlacementRefusal,
}
import ordering/domain/types.{type CancellationReason, type RefundRecord}
import workflow/command.{type Failure, Refusal, Unavailable}
import workflow/commit
import workflow/reaction

pub type PlaceFailureRefusal {
  PlaceRequestConflict
  PlaceInvalid(PlacementRefusal)
}

pub type CancelFailureRefusal {
  CancelRequestConflict
  CancelFailed(CancelRefusal)
}

pub type LineRefundFailureRefusal {
  LineRefundRequestConflict
  LineRefundFailed(LineRefundRefusal)
}

pub type CatalogueFailureRefusal {
  CatalogueRequestConflict
  CatalogueFailed(CatalogueRefusal)
}

fn lookup_replay(
  snap: OrderingSnapshot,
  requester: String,
  request_id: String,
) -> option.Option(#(String, OrderingReplay)) {
  case ports.lookup_journal(snap, requester, request_id) {
    Some(JournalEntry(fingerprint:, replay:)) -> Some(#(fingerprint, replay))
    None -> None
  }
}

fn record_replay(
  requester: String,
  request_id: String,
) -> fn(OrderingSnapshot, String, OrderingReplay) -> OrderingSnapshot {
  fn(next_snap, fingerprint, replay) {
    OrderingSnapshot(
      ..next_snap,
      journal: dict.insert(
        next_snap.journal,
        #(requester, request_id),
        JournalEntry(fingerprint:, replay:),
      ),
    )
  }
}

/// UC-001 Place an order.
pub fn place_order(
  deps: OrderingDeps,
  input: PlaceOrderInput,
) -> Result(Order, Failure(PlaceFailureRefusal)) {
  let fp =
    fingerprints.place_order(
      input.delivery_date,
      input.delivery_address,
      input.delivery_note,
      input.lines,
    )
  run_place_attempts(deps, input, fp, 3)
}

fn run_place_attempts(
  deps: OrderingDeps,
  input: PlaceOrderInput,
  fp: String,
  remaining: Int,
) -> Result(Order, Failure(PlaceFailureRefusal)) {
  let current_now = deps.clock.now()
  case
    deps.store.transact_order(fn(snap) {
      case
        command.once(
          snap,
          fn(s) { lookup_replay(s, input.customer_id, input.request_id) },
          fp,
          PlaceConflict,
          fn(s) {
            let order_num = order.format_order_number(s.next_order_seq)
            case
              order.place(
                order_num,
                input.customer_id,
                input.customer_email,
                input.delivery_date,
                input.delivery_address,
                input.delivery_note,
                input.lines,
                s.products,
                current_now,
              )
            {
              Error(refusal) -> Error(PlaceRefusal(refusal))
              Ok(#(new_order, event)) -> {
                let next_snap =
                  OrderingSnapshot(
                    ..s,
                    orders: dict.insert(s.orders, order_num, new_order),
                    next_order_seq: s.next_order_seq + 1,
                  )
                Ok(#(next_snap, PlacedReplay(new_order), [event]))
              }
            }
          },
          record_replay(input.customer_id, input.request_id),
        )
      {
        Error(e) -> Error(e)
        Ok(#(next, PlacedReplay(ord), events)) ->
          Ok(TxOutput(next:, events:, value: ord))
        Ok(_) -> Error(PlaceConflict)
      }
    })
  {
    Ok(ord) -> Ok(ord)
    Error(PlaceConflict) -> Error(Refusal(PlaceRequestConflict))
    Error(PlaceRefusal(r)) -> Error(Refusal(PlaceInvalid(r)))
    Error(PlaceCommit(commit.Conflict)) if remaining > 1 ->
      run_place_attempts(deps, input, fp, remaining - 1)
    Error(PlaceCommit(commit.Conflict)) ->
      Error(Unavailable("optimistic concurrency conflict"))
    Error(PlaceCommit(commit.Unavailable(reason))) -> Error(Unavailable(reason))
  }
}

/// UC-010 Track an order.
pub fn track_order(
  deps: OrderingDeps,
  customer_id: String,
  order_number: String,
) -> Result(TrackResult, Failure(TrackRefusal)) {
  let now = deps.clock.now()
  case deps.store.read_snapshot() {
    Error(reason) -> Error(Unavailable(reason))
    Ok(snap) ->
      case dict.get(snap.orders, order_number) {
        Ok(ord) if ord.customer_id == customer_id -> Ok(Tracked(ord, now))
        _ -> Error(Refusal(TrackOrderNotFound))
      }
  }
}

/// UC-003 Cancel an order.
pub fn cancel_order(
  deps: OrderingDeps,
  customer_id: String,
  request_id: String,
  order_number: String,
) -> Result(#(String, CancellationReason), Failure(CancelFailureRefusal)) {
  let fp = fingerprints.cancel_order(order_number)
  run_cancel_attempts(deps, customer_id, request_id, order_number, fp, 3)
}

fn run_cancel_attempts(
  deps: OrderingDeps,
  customer_id: String,
  request_id: String,
  order_number: String,
  fp: String,
  remaining: Int,
) -> Result(#(String, CancellationReason), Failure(CancelFailureRefusal)) {
  let now = deps.clock.now()
  case
    deps.store.transact_cancel(fn(snap) {
      case
        command.once(
          snap,
          fn(s) { lookup_replay(s, customer_id, request_id) },
          fp,
          ports.CancelIdempotenceConflict,
          fn(s) {
            let ord_opt = dict.get(s.orders, order_number) |> option.from_result
            case order.cancel(ord_opt, customer_id, now) {
              Error(r) -> Error(ports.CancelDomainRefusal(r))
              Ok(#(updated, reason, evt_opt)) -> {
                let events = case evt_opt {
                  Some(e) -> [e]
                  None -> []
                }
                let next_snap =
                  OrderingSnapshot(
                    ..s,
                    orders: dict.insert(s.orders, order_number, updated),
                  )
                Ok(#(next_snap, CancelledReplay(order_number:, reason:), events))
              }
            }
          },
          record_replay(customer_id, request_id),
        )
      {
        Error(e) -> Error(e)
        Ok(#(next, CancelledReplay(order_number: onum, reason:), events)) ->
          Ok(TxOutput(next:, events:, value: #(onum, reason)))
        Ok(_) -> Error(ports.CancelIdempotenceConflict)
      }
    })
  {
    Ok(res) -> Ok(res)
    Error(ports.CancelIdempotenceConflict) ->
      Error(Refusal(CancelRequestConflict))
    Error(ports.CancelDomainRefusal(r)) -> Error(Refusal(CancelFailed(r)))
    Error(ports.CancelCommit(commit.Conflict)) if remaining > 1 ->
      run_cancel_attempts(
        deps,
        customer_id,
        request_id,
        order_number,
        fp,
        remaining - 1,
      )
    Error(ports.CancelCommit(commit.Conflict)) ->
      Error(Unavailable("optimistic concurrency conflict"))
    Error(ports.CancelCommit(commit.Unavailable(reason))) ->
      Error(Unavailable(reason))
  }
}

/// UC-009 Request a line refund.
pub fn request_line_refund(
  deps: OrderingDeps,
  customer_id: String,
  request_id: String,
  order_number: String,
  product_code: String,
  reason_raw: String,
) -> Result(RefundRecord, Failure(LineRefundFailureRefusal)) {
  let fp =
    fingerprints.request_line_refund(order_number, product_code, reason_raw)
  run_refund_attempts(
    deps,
    customer_id,
    request_id,
    order_number,
    product_code,
    reason_raw,
    fp,
    3,
  )
}

fn run_refund_attempts(
  deps: OrderingDeps,
  customer_id: String,
  request_id: String,
  order_number: String,
  product_code: String,
  reason_raw: String,
  fp: String,
  remaining: Int,
) -> Result(RefundRecord, Failure(LineRefundFailureRefusal)) {
  let now = deps.clock.now()
  case
    deps.store.transact_refund(fn(snap) {
      case
        command.once(
          snap,
          fn(s) { lookup_replay(s, customer_id, request_id) },
          fp,
          RefundIdempotenceConflict,
          fn(s) {
            let ord_opt = dict.get(s.orders, order_number) |> option.from_result
            let ref_id = order.format_refund_reference(s.next_refund_seq)
            case
              order.request_line_refund(
                ord_opt,
                customer_id,
                product_code,
                reason_raw,
                ref_id,
                now,
              )
            {
              Error(r) -> Error(RefundDomainRefusal(r))
              Ok(#(updated, refund, event)) -> {
                let next_snap =
                  OrderingSnapshot(
                    ..s,
                    orders: dict.insert(s.orders, order_number, updated),
                    next_refund_seq: s.next_refund_seq + 1,
                  )
                Ok(#(next_snap, RefundReplay(refund), [event]))
              }
            }
          },
          record_replay(customer_id, request_id),
        )
      {
        Error(e) -> Error(e)
        Ok(#(next, RefundReplay(rec), events)) ->
          Ok(TxOutput(next:, events:, value: rec))
        Ok(_) -> Error(RefundIdempotenceConflict)
      }
    })
  {
    Ok(rec) -> Ok(rec)
    Error(RefundIdempotenceConflict) ->
      Error(Refusal(LineRefundRequestConflict))
    Error(RefundDomainRefusal(r)) -> Error(Refusal(LineRefundFailed(r)))
    Error(RefundCommit(commit.Conflict)) if remaining > 1 ->
      run_refund_attempts(
        deps,
        customer_id,
        request_id,
        order_number,
        product_code,
        reason_raw,
        fp,
        remaining - 1,
      )
    Error(RefundCommit(commit.Conflict)) ->
      Error(Unavailable("optimistic concurrency conflict"))
    Error(RefundCommit(commit.Unavailable(reason))) ->
      Error(Unavailable(reason))
  }
}

/// UC-011 Add a product.
pub fn add_product(
  deps: OrderingDeps,
  merchandiser_id: String,
  request_id: String,
  code: String,
  name: String,
  selling_method: String,
  price_cents: Int,
) -> Result(String, Failure(CatalogueFailureRefusal)) {
  let fp = fingerprints.add_product(code, name, selling_method, price_cents)
  run_catalogue_attempts(
    deps,
    merchandiser_id,
    request_id,
    fp,
    fn(snap) {
      let existing = dict.get(snap.products, code) |> option.from_result
      catalogue.add_product(existing, code, name, selling_method, price_cents)
    },
    3,
  )
}

/// UC-012 Set a product price.
pub fn set_product_price(
  deps: OrderingDeps,
  merchandiser_id: String,
  request_id: String,
  code: String,
  price_cents: Int,
) -> Result(String, Failure(CatalogueFailureRefusal)) {
  let fp = fingerprints.set_product_price(code, price_cents)
  run_catalogue_attempts(
    deps,
    merchandiser_id,
    request_id,
    fp,
    fn(snap) {
      let existing = dict.get(snap.products, code) |> option.from_result
      catalogue.set_price(existing, price_cents)
    },
    3,
  )
}

/// UC-013 Change product offer status.
pub fn change_offer_status(
  deps: OrderingDeps,
  merchandiser_id: String,
  request_id: String,
  code: String,
  offer_status: String,
) -> Result(String, Failure(CatalogueFailureRefusal)) {
  let fp = fingerprints.change_offer_status(code, offer_status)
  run_catalogue_attempts(
    deps,
    merchandiser_id,
    request_id,
    fp,
    fn(snap) {
      let existing = dict.get(snap.products, code) |> option.from_result
      catalogue.change_offer_status(existing, offer_status)
    },
    3,
  )
}

fn run_catalogue_attempts(
  deps: OrderingDeps,
  requester: String,
  request_id: String,
  fp: String,
  decide: fn(OrderingSnapshot) -> Result(types.Product, CatalogueRefusal),
  remaining: Int,
) -> Result(String, Failure(CatalogueFailureRefusal)) {
  case
    deps.store.transact_catalogue(fn(snap) {
      case
        command.once(
          snap,
          fn(s) { lookup_replay(s, requester, request_id) },
          fp,
          CatalogueIdempotenceConflict,
          fn(s) {
            case decide(s) {
              Error(r) -> Error(CatalogueDomainRefusal(r))
              Ok(prod) -> {
                let next_snap =
                  OrderingSnapshot(
                    ..s,
                    products: dict.insert(s.products, prod.code, prod),
                  )
                Ok(#(next_snap, ProductReplay(prod.code), []))
              }
            }
          },
          record_replay(requester, request_id),
        )
      {
        Error(e) -> Error(e)
        Ok(#(next, ProductReplay(code), events)) ->
          Ok(TxOutput(next:, events:, value: code))
        Ok(_) -> Error(CatalogueIdempotenceConflict)
      }
    })
  {
    Ok(code) -> Ok(code)
    Error(CatalogueIdempotenceConflict) ->
      Error(Refusal(CatalogueRequestConflict))
    Error(CatalogueDomainRefusal(r)) -> Error(Refusal(CatalogueFailed(r)))
    Error(CatalogueCommit(commit.Conflict)) if remaining > 1 ->
      run_catalogue_attempts(
        deps,
        requester,
        request_id,
        fp,
        decide,
        remaining - 1,
      )
    Error(CatalogueCommit(commit.Conflict)) ->
      Error(Unavailable("optimistic concurrency conflict"))
    Error(CatalogueCommit(commit.Unavailable(reason))) ->
      Error(Unavailable(reason))
  }
}

/// Applies an incoming Billing or Shipping event idempotently (ORD-R001 .. ORD-R009).
pub fn handle_event(
  deps: OrderingDeps,
  incoming: IncomingEvent,
) -> Result(Nil, String) {
  let event_id = incoming_event_id(incoming)
  commit.attempt(3, fn() {
    deps.store.transact_reaction(fn(snap) {
      let #(next_snap, events, value) =
        reaction.once(
          snap,
          event_id,
          fn(s, id) { list.contains(s.handled_events, id) },
          fn(s, id) {
            OrderingSnapshot(..s, handled_events: [id, ..s.handled_events])
          },
          Nil,
          fn(s) {
            let onum = incoming_order_number(incoming)
            case dict.get(s.orders, onum) {
              Error(Nil) -> #(s, [], Nil)
              Ok(ord) -> {
                let #(updated_ord, evts, next_refund_seq) =
                  apply_event_to_order(ord, incoming, s.next_refund_seq)
                let next =
                  OrderingSnapshot(
                    ..s,
                    orders: dict.insert(s.orders, onum, updated_ord),
                    next_refund_seq:,
                  )
                #(next, evts, Nil)
              }
            }
          },
        )
      Ok(TxOutput(next: next_snap, events:, value:))
    })
  })
}

fn apply_event_to_order(
  ord: Order,
  incoming: IncomingEvent,
  next_refund_seq: Int,
) -> #(Order, List(order.OrderingEvent), Int) {
  case incoming {
    PaymentAuthorizedIn(authorized_cents:, occurred_at:, ..) -> {
      let #(u, evts) = order.confirm(ord, authorized_cents, occurred_at)
      #(u, evts, next_refund_seq)
    }
    PaymentDeclinedIn(reason:, occurred_at:, ..) -> #(
      order.record_payment_declined(ord, reason, occurred_at),
      [],
      next_refund_seq,
    )
    PaymentLapsedIn(occurred_at:, ..) -> {
      let #(u, evts) = order.cancel_lapsed(ord, occurred_at)
      #(u, evts, next_refund_seq)
    }
    PaymentCapturedIn(captured_cents:, released_cents:, occurred_at:, ..) -> #(
      order.record_payment_captured(
        ord,
        captured_cents,
        released_cents,
        occurred_at,
      ),
      [],
      next_refund_seq,
    )
    PaymentVoidedIn(released_cents:, occurred_at:, ..) -> #(
      order.record_payment_voided(ord, released_cents, occurred_at),
      [],
      next_refund_seq,
    )
    PaymentRefundedIn(refund_reference:, occurred_at:, ..) -> #(
      order.record_refund_paid(ord, refund_reference, occurred_at),
      [],
      next_refund_seq,
    )
    ShipmentPickedIn(lines:, occurred_at:, ..) -> {
      let #(u, evts) = order.finalize_total(ord, lines, occurred_at)
      #(u, evts, next_refund_seq)
    }
    ShipmentUnfulfillableIn(occurred_at:, ..) -> {
      let #(u, evts) = order.cancel_unfulfillable(ord, occurred_at)
      #(u, evts, next_refund_seq)
    }
    ShipmentDispatchedIn(
      carrier_id:,
      tracking_number:,
      handed_over_at:,
      occurred_at:,
      ..,
    ) -> #(
      order.record_dispatch(
        ord,
        carrier_id,
        tracking_number,
        handed_over_at,
        occurred_at,
      ),
      [],
      next_refund_seq,
    )
    ShipmentDeliveredIn(delivered_at:, occurred_at:, ..) -> #(
      order.record_delivery(ord, delivered_at, occurred_at),
      [],
      next_refund_seq,
    )
    DeliveryFailedIn(failure_reason:, occurred_at:, ..) -> {
      let #(u, evts) =
        order.record_delivery_failure(
          ord,
          failure_reason,
          fn() { order.format_refund_reference(next_refund_seq) },
          occurred_at,
        )
      let bumped = case list.length(evts) > 1 {
        True -> next_refund_seq + 1
        False -> next_refund_seq
      }
      #(u, evts, bumped)
    }
  }
}

fn incoming_event_id(ev: IncomingEvent) -> String {
  case ev {
    PaymentAuthorizedIn(event_id:, ..) -> event_id
    PaymentDeclinedIn(event_id:, ..) -> event_id
    PaymentLapsedIn(event_id:, ..) -> event_id
    PaymentCapturedIn(event_id:, ..) -> event_id
    PaymentVoidedIn(event_id:, ..) -> event_id
    PaymentRefundedIn(event_id:, ..) -> event_id
    ShipmentPickedIn(event_id:, ..) -> event_id
    ShipmentUnfulfillableIn(event_id:, ..) -> event_id
    ShipmentDispatchedIn(event_id:, ..) -> event_id
    ShipmentDeliveredIn(event_id:, ..) -> event_id
    DeliveryFailedIn(event_id:, ..) -> event_id
  }
}

fn incoming_order_number(ev: IncomingEvent) -> String {
  case ev {
    PaymentAuthorizedIn(order_number:, ..) -> order_number
    PaymentDeclinedIn(order_number:, ..) -> order_number
    PaymentLapsedIn(order_number:, ..) -> order_number
    PaymentCapturedIn(order_number:, ..) -> order_number
    PaymentVoidedIn(order_number:, ..) -> order_number
    PaymentRefundedIn(order_number:, ..) -> order_number
    ShipmentPickedIn(order_number:, ..) -> order_number
    ShipmentUnfulfillableIn(order_number:, ..) -> order_number
    ShipmentDispatchedIn(order_number:, ..) -> order_number
    ShipmentDeliveredIn(order_number:, ..) -> order_number
    DeliveryFailedIn(order_number:, ..) -> order_number
  }
}
