//// Shipping bounded context composition root exposing named entrypoints:
//// `http_routes`, `event_subscription`, and `outbox`.
//// @implements FR-SHP-001, FR-SHP-002, FR-SHP-003, FR-SHP-004, FR-SHP-005, FR-SHP-006, FR-SHP-007

import httpkit/router.{type Route}
import memstore/bus.{type Bus, type Subscription}
import shipping/application/ports.{type ShippingDeps, ShippingDeps}
import shipping/infra/messaging/subscription
import shipping/infra/persistence/store.{type MemoryShippingStore}
import shipping/presentation/http/routes
import timekit/clock.{type Clock}

pub type Context {
  Context(store: MemoryShippingStore, clock: Clock)
}

pub fn new(clock: Clock) -> Context {
  Context(store: store.new(), clock:)
}

pub fn stop(ctx: Context) -> Nil {
  store.stop(ctx.store)
}

fn deps(ctx: Context) -> ShippingDeps {
  ShippingDeps(store: store.as_port(ctx.store), clock: ctx.clock)
}

/// Named entrypoint matching `shipping-api`.
pub fn http_routes(ctx: Context) -> List(Route) {
  routes.routes(deps(ctx))
}

/// Named entrypoint matching `shipping-worker`.
pub fn event_subscription(ctx: Context) -> Subscription {
  subscription.subscription(deps(ctx))
}

/// Named entrypoint matching `outbox-relay` (`OUTBOX_SCHEMA=shipping`).
pub fn outbox(ctx: Context, bus_handle: Bus) -> Result(Int, String) {
  store.drain_outbox(ctx.store, bus_handle)
}
