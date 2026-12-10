//// Billing in-memory transactional store and outbox adapter.
//// @implements ADR-0001, ADR-0002, FR-GEN-007, FR-GEN-008

import billing/application/ports.{
  type BillingSnapshot, type BillingStore, type TxOutput, BillingSnapshot,
  BillingStore, PayCommit,
}
import billing/domain/payment.{type BillingEvent}
import billing/infra/messaging/events_dto
import gleam/dict
import gleam/int
import gleam/list
import memstore/bus.{type Bus, Message}
import memstore/outbox.{type Outbox}
import memstore/store.{type Store}
import workflow/commit

type InnerState {
  InnerState(snap: BillingSnapshot, outbox: Outbox, next_event_seq: Int)
}

pub opaque type MemoryBillingStore {
  MemoryBillingStore(cell: Store(InnerState))
}

pub fn new() -> MemoryBillingStore {
  MemoryBillingStore(
    cell: store.new(InnerState(
      snap: BillingSnapshot(
        payments: dict.new(),
        journal: dict.new(),
        handled_events: [],
        escalations: [],
        pending_reissues: dict.new(),
      ),
      outbox: outbox.new(),
      next_event_seq: 1,
    )),
  )
}

pub fn stop(s: MemoryBillingStore) -> Nil {
  store.stop(s.cell)
}

pub fn set_available(s: MemoryBillingStore, available: Bool) -> Nil {
  store.set_available(s.cell, available)
}

pub fn snapshot(s: MemoryBillingStore) -> BillingSnapshot {
  store.snapshot(s.cell).snap
}

pub fn as_port(s: MemoryBillingStore) -> BillingStore {
  BillingStore(
    read_snapshot: fn() { store.read(s.cell, fn(inner) { inner.snap }) },
    transact_pay: fn(tx) {
      case run_tx(s, tx) {
        Ok(v) -> Ok(v)
        Error(store.DomainError(e)) -> Error(e)
        Error(store.Conflict) -> Error(PayCommit(commit.Conflict))
        Error(store.Unavailable(r)) -> Error(PayCommit(commit.Unavailable(r)))
      }
    },
    transact_state: fn(tx) {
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
  s: MemoryBillingStore,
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
  s: MemoryBillingStore,
  tx: fn(BillingSnapshot) -> Result(TxOutput(a), e),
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
  events: List(BillingEvent),
) -> #(Outbox, Int) {
  list.fold(events, #(ob, seq), fn(acc, evt) {
    let #(cur_ob, cur_seq) = acc
    let event_id = "bil-evt-" <> int.to_string(cur_seq)
    let #(topic, order_num, payload) = events_dto.encode_event(event_id, evt)
    #(outbox.append(cur_ob, event_id, topic, order_num, payload), cur_seq + 1)
  })
}
