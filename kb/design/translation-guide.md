---
type: Design Guide
title: "Design-to-production translation guide"
description: "This guide specifies the deterministic mapping from OKF concepts and Gleam reference modules to Rust production crates, traceability headers, and deliberate differences."
tags: [ordering, billing, shipping, notifications, design, architecture]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:10:00-03:00" }
---

# Overview

Translation from the Gleam executable design (`design/`) to the Rust production workspace (`services/`) is mechanical: the same bounded context, the same layer, the same module name, and the same behavioral contract validated against `contracts/`.

# File and module projection

| Design (`design/`) | Production (`services/`) |
| :---- | :---- |
| `src/<context>/domain/<module>.gleam` | `crates/<context>/domain/src/<module>.rs` + inline `#[cfg(test)]` |
| `src/<context>/application/<module>.gleam` | `crates/<context>/application/src/<module>.rs` |
| `src/<context>/application/ports.gleam` | `crates/<context>/application/src/ports.rs` |
| `src/<context>/infra/messaging/**` | `crates/<context>/infra/src/messaging/**` |
| `src/<context>/infra/persistence/**` | `crates/<context>/infra/src/persistence/**` + `migrations/<context>/NNNN_*.sql` |
| `src/<context>/presentation/http/**` | `crates/<context>/presentation/src/http/**` |
| `src/<context>.gleam` (named entrypoints) | `bins/<context>-api`, `bins/<context>-worker`, `bins/<context>-gateway`, … |
| `src/shop/event_envelope.gleam` | `crates/shop/envelope` |
| `dev/operations/*` | `kit/rust/clock` (`adjustable` feature) + `bins/ops` |
| `test/<context>/domain/*_test.gleam` | Inline `#[cfg(test)]` in every `crates/<context>/domain/src/*.rs` (mandatory 100% context parity) |
| `test/blackbox/*` | `tests/e2e/**/*.hurl` |
| `test/fault_ordering/*` | `tests/races/*.sh` |

Reusable infrastructure packages live in parallel under `kit/gleam/` and `kit/rust/` with zero business vocabulary.

# Structured traceability headers (`@implements`)

Every domain, application, infrastructure, and presentation module in both Gleam and Rust declares implemented specification identifiers in its top module documentation comment:

- **Gleam:** `//// @implements UC-006, BR-SHP-004, BR-SHP-005, BR-SHP-006`
- **Rust:** `//! @implements UC-006, BR-SHP-004, BR-SHP-005, BR-SHP-006`

`specctl trace` extracts these structured annotations mechanically across all three layers (`kb/`, `design/`, `services/`) plus `# Design:` / `@race:` tags in `tests/` to detect unimplemented rules, dangling IDs, or missing domain unit tests.

# Language idioms by layer

## Domain

- Gleam `pub opaque type` with `parse` → Rust newtype struct with private field, `pub fn parse(&str) -> Option<Self>` (or `Result`) and `as_str()`.
- Gleam custom sum type → Rust `enum`; record → `struct`. Distinct per-stage types remain distinct types under one aggregate enum.
- Pure `decide` functions take timestamps explicitly, perform zero I/O, and never use `async` or `serde`.
- `Timestamp` maps to `chrono::DateTime<Utc>`; calendar dates map to `chrono::NaiveDate`; money and quantities use whole integer units (cents, grams, pieces) wrapped in domain newtypes; exact rational intermediate line amounts preserve exact numerator/denominator arithmetic until total rounding ([BR-ORD-010](../rules/br-ord-010-exact-line-amount.md), [BR-ORD-011](../rules/br-ord-011-merchandise-total.md)).

## Application

- Ports are Rust traits with `Send + Sync` supertraits returning `impl Future<Output = ...> + Send`.
- Use cases have signature `pub async fn handle(deps: &(impl PortA + PortB), input) -> Result<Outcome, Failure<Refusal>>`.
- Closures passed to `workflow::command::once`, `reaction::once`, and `commit::attempt` are plain closures returning futures (`|| async { ... }`) to preserve `Send` bounds.

## Presentation and messaging

- HTTP routes, status codes, headers, refusal codes, and JSON field omission rules (`skip_serializing_if = "Option::is_none"`) match `contracts/http/`, `contracts/refusals.yaml`, and `contracts/samples/` byte for byte.
- Event topics (`<context>.<event-type>`), `event_type` strings, common envelope, and `data` payloads match `contracts/events/` and `contracts/samples/` byte for byte. Each publisher and consumer maintains its own isolated DTO module.

# Deliberate differences between reference and production

Only the items listed below are permitted to differ between `design/` and `services/`; any other divergence is drift and fails verification:

| Concern | Functional reference (`design/`) | Production (`services/`) | Rationale |
| :---- | :---- | :---- | :---- |
| Process topology | Single in-memory modular monolith | Fourteen production binaries + gateways | Independent scaling, fault isolation, and security boundaries. |
| Persistence | In-memory repositories | Normalized PostgreSQL relational schemas (zero `json`/`jsonb`) | Production durability and SQL-enforced integrity ([ADR-0002](../decisions/adr-0002-normalized-relational-persistence.md)). |
| Messaging transport | In-memory ordered bus | NATS JetStream via `async-nats` + transactional outbox relays | Durable at-least-once delivery across processes ([ADR-0006](../decisions/adr-0006-single-stream-ordered-event-delivery.md)). |
| Edge security | Identity headers supplied directly by caller or test harness | Dedicated JWT + Redis rate-limiting gateways stripping caller identity headers | Production authentication and edge protection ([ADR-0005](../decisions/adr-0005-gateway-edge-authentication.md)). |
| External systems | In-memory scripted payment provider and letter capture | HTTP payment provider adapter (+ dev simulator) and SMTP mailer queue (`lettre`) | Real external I/O with reconciliation and retry semantics ([ADR-0007](../decisions/adr-0007-external-adapter-failure-semantics.md)). |
| Adjustable clock | In-memory dev actor (`dev/operations/`) | `dev-clock` Cargo feature backed by NATS KV bucket + `ops` binary | Multi-process clock synchronization in dev/test while absent from release builds. |
