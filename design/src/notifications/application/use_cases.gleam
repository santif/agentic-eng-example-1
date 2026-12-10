//// Notifications reaction handlers (NTF-R001..NTF-R009) and decoupled mail delivery loop.
//// @implements NTF-R001, NTF-R002, NTF-R003, NTF-R004, NTF-R005, NTF-R006, NTF-R007, NTF-R008, NTF-R009, FR-GEN-008, ADR-0007

import gleam/dict
import gleam/list
import gleam/option.{None, Some}
import gleam/set.{type Set}
import notifications/application/ports.{
  type IncomingEvent, type NotificationsDeps, type NotificationsSnapshot,
  type QueuedEmail, Delivered, GivenUp, NotificationsSnapshot, OrderCancelledIn,
  OrderConfirmedIn, OrderPlacedIn, OrderTotalFinalizedIn, OrderUndeliveredIn,
  PaymentDeclinedIn, PaymentRefundedIn, PermanentMailError, Queued, QueuedEmail,
  ShipmentDeliveredIn, ShipmentDispatchedIn, TransientMailError,
}
import notifications/domain/recipient.{type NotificationLetter}
import workflow/commit
import workflow/reaction

/// Handles an incoming Ordering, Billing, or Shipping event idempotently, recording letters atomically.
pub fn handle_event(
  deps: NotificationsDeps,
  incoming: IncomingEvent,
) -> Result(Nil, String) {
  let event_id = incoming_event_id(incoming)
  commit.attempt(3, fn() {
    deps.store.transact(fn(snap) {
      let #(next_snap, _, _) =
        reaction.once(
          snap,
          event_id,
          fn(s, id) { list.contains(s.handled_events, id) },
          fn(s, id) {
            NotificationsSnapshot(..s, handled_events: [id, ..s.handled_events])
          },
          Nil,
          fn(s) {
            let #(next_recipients, new_letters) = apply_event(s, incoming)
            let #(next_emails, next_pos) =
              enqueue_letters(s.emails, s.next_email_pos, new_letters)
            #(
              NotificationsSnapshot(
                ..s,
                recipients: next_recipients,
                emails: next_emails,
                next_email_pos: next_pos,
              ),
              [],
              Nil,
            )
          },
        )
      Ok(next_snap)
    })
  })
}

/// Drains queued letters in recording order via the mail sender port (`notifications-mailer`).
/// A transient failure halts delivery only for that order's subsequent emails, never other orders.
pub fn drain_mail(deps: NotificationsDeps) -> Result(Int, String) {
  case deps.store.read_snapshot() {
    Error(reason) -> Error(reason)
    Ok(snap) -> {
      let pending =
        list.filter(snap.emails, fn(e) {
          case e.state {
            Queued -> True
            _ -> False
          }
        })
      send_pending(deps, pending, set.new(), 0)
    }
  }
}

fn send_pending(
  deps: NotificationsDeps,
  items: List(QueuedEmail),
  blocked_orders: Set(String),
  sent_count: Int,
) -> Result(Int, String) {
  case items {
    [] -> Ok(sent_count)
    [item, ..rest] ->
      case set.contains(blocked_orders, item.letter.order_number) {
        True -> send_pending(deps, rest, blocked_orders, sent_count)
        False -> {
          let now = deps.clock.now()
          case deps.mailer.send(item.letter) {
            Ok(Nil) -> {
              let _ =
                commit.attempt(3, fn() {
                  deps.store.transact(fn(snap) {
                    Ok(
                      update_email(snap, item.position, fn(e) {
                        QueuedEmail(
                          ..e,
                          attempts: e.attempts + 1,
                          state: Delivered(now),
                        )
                      }),
                    )
                  })
                })
              send_pending(deps, rest, blocked_orders, sent_count + 1)
            }
            Error(PermanentMailError(reason)) -> {
              let _ =
                commit.attempt(3, fn() {
                  deps.store.transact(fn(snap) {
                    Ok(
                      update_email(snap, item.position, fn(e) {
                        QueuedEmail(
                          ..e,
                          attempts: e.attempts + 1,
                          state: GivenUp(now, reason),
                        )
                      }),
                    )
                  })
                })
              send_pending(deps, rest, blocked_orders, sent_count)
            }
            Error(TransientMailError(_)) -> {
              let _ =
                commit.attempt(3, fn() {
                  deps.store.transact(fn(snap) {
                    Ok(
                      update_email(snap, item.position, fn(e) {
                        QueuedEmail(..e, attempts: e.attempts + 1)
                      }),
                    )
                  })
                })
              // Halt only this order's remaining emails; continue delivering other orders.
              send_pending(
                deps,
                rest,
                set.insert(blocked_orders, item.letter.order_number),
                sent_count,
              )
            }
          }
        }
      }
  }
}

fn update_email(
  snap: NotificationsSnapshot,
  position: Int,
  f: fn(QueuedEmail) -> QueuedEmail,
) -> NotificationsSnapshot {
  let updated =
    list.map(snap.emails, fn(e) {
      case e.position == position {
        True -> f(e)
        False -> e
      }
    })
  NotificationsSnapshot(..snap, emails: updated)
}

fn apply_event(
  snap: NotificationsSnapshot,
  incoming: IncomingEvent,
) -> #(dict.Dict(String, recipient.Recipient), List(NotificationLetter)) {
  case incoming {
    OrderPlacedIn(
      event_id:,
      order_number:,
      customer_email:,
      estimated_total_cents:,
      maximum_total_cents:,
      order_cut_off:,
      occurred_at:,
    ) -> {
      let existing = ports.find_recipient(snap, order_number)
      let #(updated, letters) =
        recipient.on_order_placed(
          existing,
          order_number,
          event_id,
          customer_email,
          estimated_total_cents,
          maximum_total_cents,
          order_cut_off,
          occurred_at,
        )
      #(dict.insert(snap.recipients, order_number, updated), letters)
    }
    PaymentDeclinedIn(event_id:, order_number:, decline_reason:, occurred_at:) -> {
      let existing = ports.find_recipient(snap, order_number)
      let #(updated, letters) =
        recipient.on_payment_declined(
          existing,
          order_number,
          event_id,
          decline_reason,
          occurred_at,
        )
      #(dict.insert(snap.recipients, order_number, updated), letters)
    }
    OrderConfirmedIn(event_id:, order_number:, occurred_at:) -> {
      let existing = ports.find_recipient(snap, order_number)
      let #(opt, letters) =
        recipient.on_order_confirmed(
          existing,
          order_number,
          event_id,
          occurred_at,
        )
      #(put_opt(snap.recipients, order_number, opt), letters)
    }
    OrderCancelledIn(
      event_id:,
      order_number:,
      cancellation_reason:,
      occurred_at:,
    ) -> {
      let existing = ports.find_recipient(snap, order_number)
      let #(opt, letters) =
        recipient.on_order_cancelled(
          existing,
          order_number,
          event_id,
          cancellation_reason,
          occurred_at,
        )
      #(put_opt(snap.recipients, order_number, opt), letters)
    }
    OrderTotalFinalizedIn(
      event_id:,
      order_number:,
      lines:,
      final_total_cents:,
      occurred_at:,
    ) -> {
      let existing = ports.find_recipient(snap, order_number)
      let #(opt, letters) =
        recipient.on_order_total_finalized(
          existing,
          order_number,
          event_id,
          lines,
          final_total_cents,
          occurred_at,
        )
      #(put_opt(snap.recipients, order_number, opt), letters)
    }
    ShipmentDispatchedIn(
      event_id:,
      order_number:,
      carrier_id:,
      tracking_number:,
      occurred_at:,
    ) -> {
      let existing = ports.find_recipient(snap, order_number)
      let #(updated, letters) =
        recipient.on_shipment_dispatched(
          existing,
          order_number,
          event_id,
          carrier_id,
          tracking_number,
          occurred_at,
        )
      #(dict.insert(snap.recipients, order_number, updated), letters)
    }
    ShipmentDeliveredIn(event_id:, order_number:, delivered_at:, occurred_at:) -> {
      let existing = ports.find_recipient(snap, order_number)
      let #(updated, letters) =
        recipient.on_shipment_delivered(
          existing,
          order_number,
          event_id,
          delivered_at,
          occurred_at,
        )
      #(dict.insert(snap.recipients, order_number, updated), letters)
    }
    OrderUndeliveredIn(
      event_id:,
      order_number:,
      failure_reason:,
      refund_amount_cents:,
      occurred_at:,
    ) -> {
      let existing = ports.find_recipient(snap, order_number)
      let #(opt, letters) =
        recipient.on_order_undelivered(
          existing,
          order_number,
          event_id,
          failure_reason,
          refund_amount_cents,
          occurred_at,
        )
      #(put_opt(snap.recipients, order_number, opt), letters)
    }
    PaymentRefundedIn(event_id:, order_number:, amount_cents:, occurred_at:) -> {
      let existing = ports.find_recipient(snap, order_number)
      let #(updated, letters) =
        recipient.on_payment_refunded(
          existing,
          order_number,
          event_id,
          amount_cents,
          occurred_at,
        )
      #(dict.insert(snap.recipients, order_number, updated), letters)
    }
  }
}

fn put_opt(
  m: dict.Dict(String, recipient.Recipient),
  key: String,
  val: option.Option(recipient.Recipient),
) -> dict.Dict(String, recipient.Recipient) {
  case val {
    Some(r) -> dict.insert(m, key, r)
    None -> m
  }
}

fn enqueue_letters(
  existing: List(QueuedEmail),
  pos: Int,
  letters: List(NotificationLetter),
) -> #(List(QueuedEmail), Int) {
  list.fold(letters, #(existing, pos), fn(acc, letter) {
    let #(xs, p) = acc
    #(
      list.append(xs, [
        QueuedEmail(position: p, letter:, attempts: 0, state: Queued),
      ]),
      p + 1,
    )
  })
}

fn incoming_event_id(ev: IncomingEvent) -> String {
  case ev {
    OrderPlacedIn(event_id:, ..) -> event_id
    PaymentDeclinedIn(event_id:, ..) -> event_id
    OrderConfirmedIn(event_id:, ..) -> event_id
    OrderCancelledIn(event_id:, ..) -> event_id
    OrderTotalFinalizedIn(event_id:, ..) -> event_id
    ShipmentDispatchedIn(event_id:, ..) -> event_id
    ShipmentDeliveredIn(event_id:, ..) -> event_id
    OrderUndeliveredIn(event_id:, ..) -> event_id
    PaymentRefundedIn(event_id:, ..) -> event_id
  }
}
