//// Notifications application ports and incoming events.
//// @implements NTF-R001, NTF-R002, NTF-R003, NTF-R004, NTF-R005, NTF-R006, NTF-R007, NTF-R008, NTF-R009, ADR-0007

import gleam/dict.{type Dict}
import gleam/option.{type Option}
import notifications/domain/recipient.{
  type FinalizedLineSummary, type NotificationLetter, type Recipient,
}
import timekit/clock.{type Clock}
import timekit/timestamp.{type Timestamp}
import workflow/commit.{type CommitError}

pub type MailDeliveryState {
  Queued
  Delivered(delivered_at: Timestamp)
  GivenUp(given_up_at: Timestamp, reason: String)
}

pub type QueuedEmail {
  QueuedEmail(
    position: Int,
    letter: NotificationLetter,
    attempts: Int,
    state: MailDeliveryState,
  )
}

pub type MailError {
  TransientMailError(reason: String)
  PermanentMailError(reason: String)
}

pub type MailSenderPort {
  MailSenderPort(send: fn(NotificationLetter) -> Result(Nil, MailError))
}

pub type NotificationsSnapshot {
  NotificationsSnapshot(
    recipients: Dict(String, Recipient),
    emails: List(QueuedEmail),
    handled_events: List(String),
    next_email_pos: Int,
  )
}

pub type NotificationsStore {
  NotificationsStore(
    read_snapshot: fn() -> Result(NotificationsSnapshot, String),
    transact: fn(
      fn(NotificationsSnapshot) -> Result(NotificationsSnapshot, CommitError),
    ) -> Result(Nil, CommitError),
  )
}

pub type IncomingEvent {
  OrderPlacedIn(
    event_id: String,
    order_number: String,
    customer_email: String,
    estimated_total_cents: Int,
    maximum_total_cents: Int,
    order_cut_off: Timestamp,
    occurred_at: Timestamp,
  )
  PaymentDeclinedIn(
    event_id: String,
    order_number: String,
    decline_reason: String,
    occurred_at: Timestamp,
  )
  OrderConfirmedIn(
    event_id: String,
    order_number: String,
    occurred_at: Timestamp,
  )
  OrderCancelledIn(
    event_id: String,
    order_number: String,
    cancellation_reason: String,
    occurred_at: Timestamp,
  )
  OrderTotalFinalizedIn(
    event_id: String,
    order_number: String,
    lines: List(FinalizedLineSummary),
    final_total_cents: Int,
    occurred_at: Timestamp,
  )
  ShipmentDispatchedIn(
    event_id: String,
    order_number: String,
    carrier_id: String,
    tracking_number: String,
    occurred_at: Timestamp,
  )
  ShipmentDeliveredIn(
    event_id: String,
    order_number: String,
    delivered_at: Timestamp,
    occurred_at: Timestamp,
  )
  OrderUndeliveredIn(
    event_id: String,
    order_number: String,
    failure_reason: String,
    refund_amount_cents: Int,
    occurred_at: Timestamp,
  )
  PaymentRefundedIn(
    event_id: String,
    order_number: String,
    amount_cents: Int,
    occurred_at: Timestamp,
  )
}

pub type NotificationsDeps {
  NotificationsDeps(
    store: NotificationsStore,
    mailer: MailSenderPort,
    clock: Clock,
  )
}

pub fn queued_emails(snap: NotificationsSnapshot) -> List(QueuedEmail) {
  snap.emails
}

pub fn find_recipient(
  snap: NotificationsSnapshot,
  order_number: String,
) -> Option(Recipient) {
  dict.get(snap.recipients, order_number) |> option.from_result
}
