//// System composition root wiring all four autonomous bounded contexts over an in-memory bus and adjustable clock.
//// @implements ADR-0001, ADR-0006, ADR-0008, FR-GEN-005, FR-GEN-006, FR-GEN-007, FR-GEN-010

import billing
import gleam/list
import gleam/result
import httpkit/request.{type Request}
import httpkit/response.{type Response}
import httpkit/router.{type Route}
import memstore/bus.{type Bus}
import notifications
import ordering
import shipping
import timekit/clock.{type AdjustableClock}
import timekit/timestamp.{type Timestamp}

pub type Shop {
  Shop(
    clock: AdjustableClock,
    bus: Bus,
    ordering: ordering.Context,
    billing: billing.Context,
    shipping: shipping.Context,
    notifications: notifications.Context,
  )
}

pub fn start(initial_time: Timestamp) -> Shop {
  let clock_handle = clock.adjustable(initial_time)
  let c = clock.as_clock(clock_handle)
  let b = bus.new()
  let ord = ordering.new(c)
  let bil = billing.new(c)
  let shp = shipping.new(c)
  let ntf = notifications.new(c)

  bus.subscribe(b, ordering.event_subscription(ord))
  bus.subscribe(b, billing.event_subscription(bil))
  bus.subscribe(b, shipping.event_subscription(shp))
  bus.subscribe(b, notifications.event_subscription(ntf))

  Shop(
    clock: clock_handle,
    bus: b,
    ordering: ord,
    billing: bil,
    shipping: shp,
    notifications: ntf,
  )
}

pub fn stop(site: Shop) -> Nil {
  ordering.stop(site.ordering)
  billing.stop(site.billing)
  shipping.stop(site.shipping)
  notifications.stop(site.notifications)
  bus.stop(site.bus)
}

pub fn routes(site: Shop) -> List(Route) {
  list.flatten([
    ordering.http_routes(site.ordering),
    billing.http_routes(site.billing),
    shipping.http_routes(site.shipping),
  ])
}

pub fn handle_http(site: Shop, req: Request) -> Response {
  router.dispatch(routes(site), req)
}

/// Drains all three publishing contexts' outboxes into the ordered message bus.
pub fn drain_outboxes(site: Shop) -> Result(Int, String) {
  use n1 <- result.try(ordering.outbox(site.ordering, site.bus))
  use n2 <- result.try(billing.outbox(site.billing, site.bus))
  use n3 <- result.try(shipping.outbox(site.shipping, site.bus))
  Ok(n1 + n2 + n3)
}

/// Deterministically drains outboxes, bus deliveries, and mail delivery until quiescence.
pub fn settle(site: Shop) -> Result(Nil, String) {
  do_settle(site, 64)
}

fn do_settle(site: Shop, max_rounds: Int) -> Result(Nil, String) {
  case max_rounds <= 0 {
    True -> Error("event settlement exceeded maximum rounds")
    False -> {
      use published <- result.try(drain_outboxes(site))
      use delivered <- result.try(bus.drain(site.bus))
      use mailed <- result.try(notifications.mail_delivery(site.notifications))
      case published + delivered + mailed == 0 {
        True -> Ok(Nil)
        False -> do_settle(site, max_rounds - 1)
      }
    }
  }
}

/// Runs Billing scheduled tasks (reconciliation + UC-004 lapse sweep) and settles all resulting events.
pub fn run_scheduled(site: Shop) -> Result(Nil, String) {
  use _ <- result.try(billing.scheduled_tasks(site.billing))
  settle(site)
}

pub fn now(site: Shop) -> Timestamp {
  clock.now(site.clock)
}

pub fn set_clock(site: Shop, ts: Timestamp) -> Nil {
  clock.set(site.clock, ts)
}

pub fn advance_seconds(site: Shop, delta: Int) -> Timestamp {
  clock.advance_seconds(site.clock, delta)
}
