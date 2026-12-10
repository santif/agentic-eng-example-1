//// Ordering bounded context composition root exposing named entrypoints:
//// `http_routes`, `event_subscription`, and `outbox`.
//// @implements FR-ORD-001, FR-ORD-002, FR-ORD-003, FR-ORD-004, FR-ORD-005, FR-ORD-006, FR-ORD-007, FR-ORD-008, FR-ORD-009, FR-ORD-010, FR-ORD-011, FR-ORD-012, ADR-0008

import httpkit/router.{type Route}
import memstore/bus.{type Bus, type Subscription}
import ordering/application/ports.{OrderingDeps}
import ordering/infra/messaging/subscription
import ordering/infra/persistence/store.{type MemoryOrderingStore}
import ordering/presentation/http/routes
import timekit/clock.{type Clock}

pub type Context {
  Context(store: MemoryOrderingStore, clock: Clock)
}

pub fn new(clock: Clock) -> Context {
  Context(store: store.new(), clock:)
}

pub fn stop(ctx: Context) -> Nil {
  store.stop(ctx.store)
}

/// Named entrypoint matching `ordering-api`.
pub fn http_routes(ctx: Context) -> List(Route) {
  routes.routes(OrderingDeps(store: store.as_port(ctx.store), clock: ctx.clock))
}

/// Named entrypoint matching `ordering-worker`.
pub fn event_subscription(ctx: Context) -> Subscription {
  subscription.subscription(OrderingDeps(
    store: store.as_port(ctx.store),
    clock: ctx.clock,
  ))
}

/// Named entrypoint matching `outbox-relay` (`OUTBOX_SCHEMA=ordering`).
pub fn outbox(ctx: Context, bus_handle: Bus) -> Result(Int, String) {
  store.drain_outbox(ctx.store, bus_handle)
}
