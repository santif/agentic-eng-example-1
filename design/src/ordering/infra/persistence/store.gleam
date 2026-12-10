//// Ordering in-memory transactional store and outbox adapter.
//// @implements ADR-0001, ADR-0002, FR-GEN-007, FR-GEN-008

import gleam/dict
import gleam/int
import gleam/list
import memstore/bus.{type Bus, Message}
import memstore/outbox.{type Outbox}
import memstore/store.{type Store}
import ordering/application/ports.{
  type OrderingSnapshot, type OrderingStore, type TxOutput, CancelCommit,
  CatalogueCommit, OrderingSnapshot, OrderingStore, PlaceCommit, RefundCommit,
}
import ordering/domain/order.{type OrderingEvent}
import ordering/infra/messaging/events_dto
import workflow/commit

type InnerState {
  InnerState(snap: OrderingSnapshot, outbox: Outbox, next_event_seq: Int)
}

pub opaque type MemoryOrderingStore {
  MemoryOrderingStore(cell: Store(InnerState))
}

pub fn new() -> MemoryOrderingStore {
  let initial =
    InnerState(
      snap: OrderingSnapshot(
        products: dict.new(),
        orders: dict.new(),
        journal: dict.new(),
        handled_events: [],
        next_order_seq: 1001,
        next_refund_seq: 1,
      ),
      outbox: outbox.new(),
      next_event_seq: 1,
    )
  MemoryOrderingStore(cell: store.new(initial))
}

pub fn stop(s: MemoryOrderingStore) -> Nil {
  store.stop(s.cell)
}

pub fn set_available(s: MemoryOrderingStore, available: Bool) -> Nil {
  store.set_available(s.cell, available)
}

pub fn snapshot(s: MemoryOrderingStore) -> OrderingSnapshot {
  store.snapshot(s.cell).snap
}

pub fn as_port(s: MemoryOrderingStore) -> OrderingStore {
  OrderingStore(
    read_snapshot: fn() { store.read(s.cell, fn(inner) { inner.snap }) },
    transact_order: fn(tx) {
      case run_tx(s, tx) {
        Ok(val) -> Ok(val)
        Error(store.DomainError(e)) -> Error(e)
        Error(store.Conflict) -> Error(PlaceCommit(commit.Conflict))
        Error(store.Unavailable(r)) -> Error(PlaceCommit(commit.Unavailable(r)))
      }
    },
    transact_cancel: fn(tx) {
      case run_tx(s, tx) {
        Ok(val) -> Ok(val)
        Error(store.DomainError(e)) -> Error(e)
        Error(store.Conflict) -> Error(CancelCommit(commit.Conflict))
        Error(store.Unavailable(r)) ->
          Error(CancelCommit(commit.Unavailable(r)))
      }
    },
    transact_refund: fn(tx) {
      case run_tx(s, tx) {
        Ok(val) -> Ok(val)
        Error(store.DomainError(e)) -> Error(e)
        Error(store.Conflict) -> Error(RefundCommit(commit.Conflict))
        Error(store.Unavailable(r)) ->
          Error(RefundCommit(commit.Unavailable(r)))
      }
    },
    transact_catalogue: fn(tx) {
      case run_tx(s, tx) {
        Ok(val) -> Ok(val)
        Error(store.DomainError(e)) -> Error(e)
        Error(store.Conflict) -> Error(CatalogueCommit(commit.Conflict))
        Error(store.Unavailable(r)) ->
          Error(CatalogueCommit(commit.Unavailable(r)))
      }
    },
    transact_reaction: fn(tx) {
      case run_tx(s, tx) {
        Ok(val) -> Ok(val)
        Error(store.DomainError(e)) -> Error(e)
        Error(store.Conflict) -> Error(commit.Conflict)
        Error(store.Unavailable(r)) -> Error(commit.Unavailable(r))
      }
    },
  )
}

pub fn drain_outbox(
  s: MemoryOrderingStore,
  bus_handle: Bus,
) -> Result(Int, String) {
  outbox.drain(
    fn() { store.read(s.cell, fn(inner) { outbox.unpublished(inner.outbox) }) },
    fn(entry) {
      bus.publish(
        bus_handle,
        Message(
          id: entry.event_id,
          topic: entry.topic,
          key: entry.key,
          payload: entry.payload,
        ),
      )
    },
    fn(pos) {
      case
        store.transact(s.cell, fn(inner) {
          Ok(#(
            InnerState(
              ..inner,
              outbox: outbox.mark_published(inner.outbox, pos),
            ),
            Nil,
          ))
        })
      {
        Ok(Nil) -> Ok(Nil)
        Error(_) -> Error("failed to mark outbox entry published")
      }
    },
  )
}

fn run_tx(
  s: MemoryOrderingStore,
  tx: fn(OrderingSnapshot) -> Result(TxOutput(a), e),
) -> Result(a, store.TxError(e)) {
  store.transact(s.cell, fn(inner) {
    case tx(inner.snap) {
      Error(e) -> Error(e)
      Ok(out) -> {
        let #(next_outbox, next_seq) =
          append_events(inner.outbox, inner.next_event_seq, out.events)
        Ok(#(
          InnerState(
            snap: out.next,
            outbox: next_outbox,
            next_event_seq: next_seq,
          ),
          out.value,
        ))
      }
    }
  })
}

fn append_events(
  ob: Outbox,
  seq: Int,
  events: List(OrderingEvent),
) -> #(Outbox, Int) {
  list.fold(events, #(ob, seq), fn(acc, evt) {
    let #(cur_ob, cur_seq) = acc
    let event_id = "ord-evt-" <> int.to_string(cur_seq)
    let #(topic, order_num, payload) = events_dto.encode_event(event_id, evt)
    #(outbox.append(cur_ob, event_id, topic, order_num, payload), cur_seq + 1)
  })
}
