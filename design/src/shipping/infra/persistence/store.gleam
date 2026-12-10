//// Shipping in-memory transactional store and outbox adapter.
//// @implements ADR-0001, ADR-0002, FR-GEN-007, FR-GEN-008

import gleam/dict
import gleam/int
import gleam/list
import gleam/set
import memstore/bus.{type Bus, Message}
import memstore/outbox.{type Outbox}
import memstore/store.{type Store}
import shipping/application/ports.{
  type ShippingSnapshot, type ShippingStore, type TxOutput, DeliveryCommit,
  DispatchCommit, PickCommit, ShippingSnapshot, ShippingStore,
}
import shipping/domain/shipment.{type ShippingEvent}
import shipping/infra/messaging/events_dto
import workflow/commit

type InnerState {
  InnerState(snap: ShippingSnapshot, outbox: Outbox, next_event_seq: Int)
}

pub opaque type MemoryShippingStore {
  MemoryShippingStore(cell: Store(InnerState))
}

pub fn new() -> MemoryShippingStore {
  MemoryShippingStore(
    cell: store.new(InnerState(
      snap: ShippingSnapshot(
        shipments: dict.new(),
        tracking_numbers: set.new(),
        journal: dict.new(),
        handled_events: [],
        escalations: [],
      ),
      outbox: outbox.new(),
      next_event_seq: 1,
    )),
  )
}

pub fn stop(s: MemoryShippingStore) -> Nil {
  store.stop(s.cell)
}

pub fn set_available(s: MemoryShippingStore, available: Bool) -> Nil {
  store.set_available(s.cell, available)
}

pub fn snapshot(s: MemoryShippingStore) -> ShippingSnapshot {
  store.snapshot(s.cell).snap
}

pub fn as_port(s: MemoryShippingStore) -> ShippingStore {
  ShippingStore(
    read_snapshot: fn() { store.read(s.cell, fn(inner) { inner.snap }) },
    transact_pick: fn(tx) {
      case run_tx(s, tx) {
        Ok(v) -> Ok(v)
        Error(store.DomainError(e)) -> Error(e)
        Error(store.Conflict) -> Error(PickCommit(commit.Conflict))
        Error(store.Unavailable(r)) -> Error(PickCommit(commit.Unavailable(r)))
      }
    },
    transact_dispatch: fn(tx) {
      case run_tx(s, tx) {
        Ok(v) -> Ok(v)
        Error(store.DomainError(e)) -> Error(e)
        Error(store.Conflict) -> Error(DispatchCommit(commit.Conflict))
        Error(store.Unavailable(r)) ->
          Error(DispatchCommit(commit.Unavailable(r)))
      }
    },
    transact_delivery: fn(tx) {
      case run_tx(s, tx) {
        Ok(v) -> Ok(v)
        Error(store.DomainError(e)) -> Error(e)
        Error(store.Conflict) -> Error(DeliveryCommit(commit.Conflict))
        Error(store.Unavailable(r)) ->
          Error(DeliveryCommit(commit.Unavailable(r)))
      }
    },
    transact_reaction: fn(tx) {
      case run_tx(s, tx) {
        Ok(v) -> Ok(v)
        Error(store.DomainError(e)) -> Error(e)
        Error(store.Conflict) -> Error(commit.Conflict)
        Error(store.Unavailable(r)) -> Error(commit.Unavailable(r))
      }
    },
  )
}

pub fn drain_outbox(
  s: MemoryShippingStore,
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
  s: MemoryShippingStore,
  tx: fn(ShippingSnapshot) -> Result(TxOutput(a), e),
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
  events: List(ShippingEvent),
) -> #(Outbox, Int) {
  list.fold(events, #(ob, seq), fn(acc, evt) {
    let #(cur_ob, cur_seq) = acc
    let event_id = "shp-evt-" <> int.to_string(cur_seq)
    let #(topic, order_num, payload) = events_dto.encode_event(event_id, evt)
    #(outbox.append(cur_ob, event_id, topic, order_num, payload), cur_seq + 1)
  })
}
