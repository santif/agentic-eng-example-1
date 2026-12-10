//// Billing bounded context composition root exposing named entrypoints:
//// `http_routes`, `event_subscription`, `outbox`, and `scheduled_tasks`.
//// @implements FR-BIL-001, FR-BIL-002, FR-BIL-003, FR-BIL-004, FR-BIL-005, FR-BIL-006, FR-BIL-007, FR-BIL-008, ADR-0007, ADR-0008

import billing/application/ports.{type BillingDeps, BillingDeps}
import billing/application/use_cases
import billing/domain/payment
import billing/infra/messaging/subscription
import billing/infra/persistence/store.{type MemoryBillingStore}
import billing/infra/provider/simulator.{type SimulatedProvider}
import billing/presentation/http/routes
import httpkit/router.{type Route}
import memstore/bus.{type Bus, type Subscription}
import timekit/clock.{type Clock}

pub type Context {
  Context(
    store: MemoryBillingStore,
    provider: SimulatedProvider,
    clock: Clock,
    provider_request_ttl_seconds: Int,
    clock_skew_margin_seconds: Int,
  )
}

pub fn new(clock: Clock) -> Context {
  Context(
    store: store.new(),
    provider: simulator.new(clock),
    clock:,
    provider_request_ttl_seconds: payment.default_provider_request_ttl_seconds,
    clock_skew_margin_seconds: payment.default_clock_skew_margin_seconds,
  )
}

pub fn stop(ctx: Context) -> Nil {
  store.stop(ctx.store)
  simulator.stop(ctx.provider)
}

fn deps(ctx: Context) -> BillingDeps {
  BillingDeps(
    store: store.as_port(ctx.store),
    provider: simulator.as_port(ctx.provider),
    clock: ctx.clock,
    provider_request_ttl_seconds: ctx.provider_request_ttl_seconds,
    clock_skew_margin_seconds: ctx.clock_skew_margin_seconds,
  )
}

/// Named entrypoint matching `billing-api`.
pub fn http_routes(ctx: Context) -> List(Route) {
  routes.routes(deps(ctx))
}

/// Named entrypoint matching `billing-worker`.
pub fn event_subscription(ctx: Context) -> Subscription {
  subscription.subscription(deps(ctx))
}

/// Named entrypoint matching `outbox-relay` (`OUTBOX_SCHEMA=billing`).
pub fn outbox(ctx: Context, bus_handle: Bus) -> Result(Int, String) {
  store.drain_outbox(ctx.store, bus_handle)
}

/// Named entrypoint matching `billing-scheduler`.
pub fn scheduled_tasks(ctx: Context) -> Result(Nil, String) {
  use_cases.run_scheduled_tasks(deps(ctx))
}
