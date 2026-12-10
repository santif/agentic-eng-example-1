import gleeunit
import memstore/bus.{Delivery, Message, Reject, Retry, Subscription}
import memstore/outbox
import memstore/store

pub fn main() -> Nil {
  gleeunit.main()
}

pub fn store_transact_conflict_and_outage_test() {
  let s = store.new(0)
  assert store.transact(s, fn(n) { Ok(#(n + 1, n + 1)) }) == Ok(1)
  assert store.read(s, fn(n) { n }) == Ok(1)

  store.inject_conflicts(s, 1)
  assert store.transact(s, fn(n) { Ok(#(n + 1, n + 1)) })
    == Error(store.Conflict)
  assert store.transact(s, fn(n) { Ok(#(n + 1, n + 1)) }) == Ok(2)

  store.set_available(s, False)
  assert store.read(s, fn(n) { n }) == Error("store unavailable")
  store.set_available(s, True)
  assert store.snapshot(s) == 2
  store.stop(s)
}

pub fn outbox_append_and_drain_test() {
  let ob =
    outbox.new()
    |> outbox.append("e1", "alpha.created", "k1", "{}")
    |> outbox.append("e2", "alpha.updated", "k1", "{}")
  let cell = store.new(ob)
  let drained =
    outbox.drain(
      fn() { store.read(cell, outbox.unpublished) },
      fn(_) { Ok(Nil) },
      fn(pos) {
        case
          store.transact(cell, fn(cur) {
            Ok(#(outbox.mark_published(cur, pos), Nil))
          })
        {
          Ok(Nil) -> Ok(Nil)
          Error(_) -> Error("failed")
        }
      },
    )
  assert drained == Ok(2)
  assert outbox.unpublished(store.snapshot(cell)) == []
  store.stop(cell)
}

pub fn bus_deduplicates_retries_and_dead_letters_test() {
  let b = bus.new()
  let log = store.new([])
  let fail_once = store.new(True)

  bus.subscribe(
    b,
    Subscription(name: "sub-a", handlers: [
      #("alpha.ok", fn(m: bus.Message) {
        let _ = store.transact(log, fn(xs) { Ok(#([m.id, ..xs], Nil)) })
        Ok(Nil)
      }),
      #("alpha.retry", fn(_) {
        case store.transact(fail_once, fn(f) { Ok(#(False, f)) }) {
          Ok(True) -> Error(Retry("transient"))
          _ -> Ok(Nil)
        }
      }),
      #("alpha.bad", fn(_) { Error(Reject("malformed payload")) }),
    ]),
  )

  let m1 = Message(id: "m1", topic: "alpha.ok", key: "k", payload: "{}")
  assert bus.publish(b, m1) == Ok(Nil)
  // Duplicate publish with same id is ignored
  assert bus.publish(b, m1) == Ok(Nil)
  assert bus.drain(b) == Ok(1)
  assert store.snapshot(log) == ["m1"]

  // Retry stops drain, then succeeds on retry
  let m2 = Message(id: "m2", topic: "alpha.retry", key: "k", payload: "{}")
  assert bus.publish(b, m2) == Ok(Nil)
  assert bus.drain(b) == Error("transient")
  assert bus.drain(b) == Ok(1)

  // Reject diverts to dead letters without blocking subsequent messages
  let m3 = Message(id: "m3", topic: "alpha.bad", key: "k", payload: "bad")
  let m4 = Message(id: "m4", topic: "alpha.ok", key: "k", payload: "{}")
  assert bus.publish(b, m3) == Ok(Nil)
  assert bus.publish(b, m4) == Ok(Nil)
  assert bus.drain(b) == Ok(2)
  assert bus.dead_letters(b)
    == [
      bus.DeadLetter(
        subscription: "sub-a",
        message: m3,
        reason: "malformed payload",
      ),
    ]
  assert store.snapshot(log) == ["m4", "m1"]

  // Duplicate delivery simulation
  bus.enqueue_duplicate(b, Delivery(subscription: "sub-a", message: m4))
  assert bus.drain(b) == Ok(1)

  store.stop(log)
  store.stop(fail_once)
  bus.stop(b)
}
