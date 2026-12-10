//// Notifications bounded context composition root exposing named entrypoints:
//// `event_subscription` and `mail_delivery`.
//// @implements FR-NTF-001, FR-NTF-002, FR-NTF-003, FR-NTF-004, FR-NTF-005, FR-NTF-006, FR-NTF-007, FR-NTF-008, FR-NTF-009, ADR-0007

import memstore/bus.{type Subscription}
import notifications/application/ports.{
  type NotificationsDeps, NotificationsDeps,
}
import notifications/application/use_cases
import notifications/infra/messaging/subscription
import notifications/infra/persistence/store.{
  type MemoryMailSink, type MemoryNotificationsStore,
}
import timekit/clock.{type Clock}

pub type Context {
  Context(
    store: MemoryNotificationsStore,
    mail_sink: MemoryMailSink,
    clock: Clock,
  )
}

pub fn new(clock: Clock) -> Context {
  Context(store: store.new(), mail_sink: store.new_mail_sink(), clock:)
}

pub fn stop(ctx: Context) -> Nil {
  store.stop(ctx.store)
  store.stop_mail_sink(ctx.mail_sink)
}

fn deps(ctx: Context) -> NotificationsDeps {
  NotificationsDeps(
    store: store.as_port(ctx.store),
    mailer: store.as_mailer_port(ctx.mail_sink),
    clock: ctx.clock,
  )
}

/// Named entrypoint matching `notifications-worker`.
pub fn event_subscription(ctx: Context) -> Subscription {
  subscription.subscription(deps(ctx))
}

/// Named entrypoint matching `notifications-mailer`.
pub fn mail_delivery(ctx: Context) -> Result(Int, String) {
  use_cases.drain_mail(deps(ctx))
}
