//// Deterministic single-stream ordered in-memory message bus with fault and ordering controls.

import gleam/list
import gleam/option.{type Option, None, Some}
import gleam/result
import gleam/set.{type Set}
import memstore/store.{type Store}

pub type Message {
  Message(id: String, topic: String, key: String, payload: String)
}

pub type HandlingError {
  /// Transient dependency outage: keep message for redelivery.
  Retry(reason: String)
  /// Malformed or permanently unacceptable message: divert to dead-letter log and advance.
  Reject(reason: String)
}

pub type Handler =
  fn(Message) -> Result(Nil, HandlingError)

pub type Subscription {
  Subscription(name: String, handlers: List(#(String, Handler)))
}

pub type Delivery {
  Delivery(subscription: String, message: Message)
}

pub type DeadLetter {
  DeadLetter(subscription: String, message: Message, reason: String)
}

type BusState {
  BusState(
    subscriptions: List(Subscription),
    published_ids: Set(String),
    pending: List(Delivery),
    delivered: List(Delivery),
    dead_letters: List(DeadLetter),
  )
}

pub opaque type Bus {
  Bus(cell: Store(BusState))
}

pub fn new() -> Bus {
  Bus(
    cell: store.new(
      BusState(
        subscriptions: [],
        published_ids: set.new(),
        pending: [],
        delivered: [],
        dead_letters: [],
      ),
    ),
  )
}

pub fn stop(bus: Bus) -> Nil {
  store.stop(bus.cell)
}

pub fn subscribe(bus: Bus, subscription: Subscription) -> Nil {
  let _ =
    store.transact(bus.cell, fn(s) {
      Ok(#(
        BusState(
          ..s,
          subscriptions: list.append(s.subscriptions, [subscription]),
        ),
        Nil,
      ))
    })
  Nil
}

/// Publishes a message once per unique `message.id` to all matching subscriptions in publication order.
pub fn publish(bus: Bus, message: Message) -> Result(Nil, String) {
  case
    store.transact(bus.cell, fn(s) {
      case set.contains(s.published_ids, message.id) {
        True -> Ok(#(s, Nil))
        False -> {
          let new_deliveries =
            s.subscriptions
            |> list.filter(fn(sub) {
              list.any(sub.handlers, fn(h) { h.0 == message.topic })
            })
            |> list.map(fn(sub) { Delivery(subscription: sub.name, message:) })
          Ok(#(
            BusState(
              ..s,
              published_ids: set.insert(s.published_ids, message.id),
              pending: list.append(s.pending, new_deliveries),
            ),
            Nil,
          ))
        }
      }
    })
  {
    Ok(Nil) -> Ok(Nil)
    Error(store.Unavailable(reason)) -> Error(reason)
    Error(_) -> Error("bus publish error")
  }
}

/// Delivers the next pending delivery matching `predicate`, returning `Ok(True)` if one was processed.
/// On `Retry`, the delivery remains queued; on `Reject`, it moves to `dead_letters`.
pub fn deliver_where(
  bus: Bus,
  predicate: fn(Delivery) -> Bool,
) -> Result(Bool, String) {
  let picked =
    store.transact(bus.cell, fn(s) {
      case pop_first_matching(s.pending, predicate, []) {
        None -> Ok(#(s, None))
        Some(#(delivery, remaining)) -> {
          let sub_opt =
            list.find(s.subscriptions, fn(sub) {
              sub.name == delivery.subscription
            })
          Ok(#(BusState(..s, pending: remaining), Some(#(delivery, sub_opt))))
        }
      }
    })

  case picked {
    Error(store.Unavailable(reason)) -> Error(reason)
    Error(_) -> Error("bus transaction failed")
    Ok(None) -> Ok(False)
    Ok(Some(#(delivery, Error(Nil)))) -> {
      record_dead_letter(bus, delivery, "unknown subscription")
      Ok(True)
    }
    Ok(Some(#(delivery, Ok(sub)))) ->
      case dispatch(sub, delivery.message) {
        Ok(Nil) -> {
          let _ =
            store.transact(bus.cell, fn(s) {
              Ok(#(
                BusState(..s, delivered: list.append(s.delivered, [delivery])),
                Nil,
              ))
            })
          Ok(True)
        }
        Error(Retry(reason)) -> {
          // Put back at the front of pending queue for redelivery
          let _ =
            store.transact(bus.cell, fn(s) {
              Ok(#(BusState(..s, pending: [delivery, ..s.pending]), Nil))
            })
          Error(reason)
        }
        Error(Reject(reason)) -> {
          record_dead_letter(bus, delivery, reason)
          Ok(True)
        }
      }
  }
}

/// Delivers the head pending message (FIFO).
pub fn deliver_next(bus: Bus) -> Result(Bool, String) {
  deliver_where(bus, fn(_) { True })
}

/// Drains all pending messages until the queue is empty or a `Retry` error stops progress.
pub fn drain(bus: Bus) -> Result(Int, String) {
  do_drain(bus, 0)
}

fn do_drain(bus: Bus, count: Int) -> Result(Int, String) {
  case deliver_next(bus) {
    Ok(True) -> do_drain(bus, count + 1)
    Ok(False) -> Ok(count)
    Error(reason) -> Error(reason)
  }
}

/// Test helper: duplicates a specific delivery back into the pending queue (at-least-once simulation).
pub fn enqueue_duplicate(bus: Bus, delivery: Delivery) -> Nil {
  let _ =
    store.transact(bus.cell, fn(s) {
      Ok(#(BusState(..s, pending: list.append(s.pending, [delivery])), Nil))
    })
  Nil
}

/// Test helper: reorders pending deliveries deterministically (e.g., to exercise cross-context races).
pub fn reorder_pending(
  bus: Bus,
  transform: fn(List(Delivery)) -> List(Delivery),
) -> Nil {
  let _ =
    store.transact(bus.cell, fn(s) {
      Ok(#(BusState(..s, pending: transform(s.pending)), Nil))
    })
  Nil
}

pub fn pending(bus: Bus) -> List(Delivery) {
  store.snapshot(bus.cell).pending
}

pub fn delivered(bus: Bus) -> List(Delivery) {
  store.snapshot(bus.cell).delivered
}

pub fn dead_letters(bus: Bus) -> List(DeadLetter) {
  store.snapshot(bus.cell).dead_letters
}

pub fn dispatch(
  subscription: Subscription,
  message: Message,
) -> Result(Nil, HandlingError) {
  list.key_find(subscription.handlers, message.topic)
  |> result.replace_error(Reject("no handler for " <> message.topic))
  |> result.try(fn(handler) { handler(message) })
}

fn record_dead_letter(bus: Bus, delivery: Delivery, reason: String) -> Nil {
  let _ =
    store.transact(bus.cell, fn(s) {
      let dl =
        DeadLetter(
          subscription: delivery.subscription,
          message: delivery.message,
          reason:,
        )
      Ok(#(BusState(..s, dead_letters: list.append(s.dead_letters, [dl])), Nil))
    })
  Nil
}

fn pop_first_matching(
  items: List(Delivery),
  predicate: fn(Delivery) -> Bool,
  prefix_rev: List(Delivery),
) -> Option(#(Delivery, List(Delivery))) {
  case items {
    [] -> None
    [head, ..tail] ->
      case predicate(head) {
        True -> Some(#(head, list.append(list.reverse(prefix_rev), tail)))
        False -> pop_first_matching(tail, predicate, [head, ..prefix_rev])
      }
  }
}
