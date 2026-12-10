//// Notifications in-memory store and letter capture sink.
//// @implements ADR-0001, ADR-0002, ADR-0007

import gleam/dict
import gleam/list
import memstore/store.{type Store}
import notifications/application/ports.{
  type MailError, type MailSenderPort, type NotificationsSnapshot,
  type NotificationsStore, MailSenderPort, NotificationsSnapshot,
  NotificationsStore,
}
import notifications/domain/recipient.{type NotificationLetter}
import workflow/commit

pub opaque type MemoryNotificationsStore {
  MemoryNotificationsStore(cell: Store(NotificationsSnapshot))
}

pub fn new() -> MemoryNotificationsStore {
  MemoryNotificationsStore(
    cell: store.new(NotificationsSnapshot(
      recipients: dict.new(),
      emails: [],
      handled_events: [],
      next_email_pos: 1,
    )),
  )
}

pub fn stop(s: MemoryNotificationsStore) -> Nil {
  store.stop(s.cell)
}

pub fn snapshot(s: MemoryNotificationsStore) -> NotificationsSnapshot {
  store.snapshot(s.cell)
}

pub fn as_port(s: MemoryNotificationsStore) -> NotificationsStore {
  NotificationsStore(
    read_snapshot: fn() { store.read(s.cell, fn(snap) { snap }) },
    transact: fn(tx) {
      case
        store.transact(s.cell, fn(snap) {
          case tx(snap) {
            Ok(next) -> Ok(#(next, Nil))
            Error(e) -> Error(e)
          }
        })
      {
        Ok(Nil) -> Ok(Nil)
        Error(store.DomainError(e)) -> Error(e)
        Error(store.Conflict) -> Error(commit.Conflict)
        Error(store.Unavailable(r)) -> Error(commit.Unavailable(r))
      }
    },
  )
}

type MailSinkState {
  MailSinkState(sent: List(NotificationLetter), next_error: Option(MailError))
}

type Option(a) {
  NoErr
  FailOnce(a)
}

pub opaque type MemoryMailSink {
  MemoryMailSink(cell: Store(MailSinkState))
}

pub fn new_mail_sink() -> MemoryMailSink {
  MemoryMailSink(cell: store.new(MailSinkState(sent: [], next_error: NoErr)))
}

pub fn stop_mail_sink(sink: MemoryMailSink) -> Nil {
  store.stop(sink.cell)
}

pub fn fail_next_send(sink: MemoryMailSink, err: MailError) -> Nil {
  let _ =
    store.transact(sink.cell, fn(s) {
      Ok(#(MailSinkState(..s, next_error: FailOnce(err)), Nil))
    })
  Nil
}

pub fn sent_letters(sink: MemoryMailSink) -> List(NotificationLetter) {
  store.snapshot(sink.cell).sent
}

pub fn as_mailer_port(sink: MemoryMailSink) -> MailSenderPort {
  MailSenderPort(send: fn(letter) {
    case
      store.transact(sink.cell, fn(s) {
        case s.next_error {
          FailOnce(err) ->
            Ok(#(MailSinkState(..s, next_error: NoErr), Error(err)))
          NoErr ->
            Ok(#(
              MailSinkState(..s, sent: list.append(s.sent, [letter])),
              Ok(Nil),
            ))
        }
      })
    {
      Ok(res) -> res
      Error(_) -> Error(ports.TransientMailError("mail sink unavailable"))
    }
  })
}
