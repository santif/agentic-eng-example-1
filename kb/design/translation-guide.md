---
type: Design Guide
title: "Specification-to-service projection guide"
description: "This guide specifies the deterministic mapping from OKF concepts, rules, and operations to Rust bounded-context crates, traceability headers, and in-memory vs production adapter boundaries."
tags: [ordering, billing, shipping, notifications, design, architecture]
status: draft
generated: { by: "antigravity/gemini-4-carbon", at: "2026-12-12T14:15:00Z" }
---

# Overview

Projection from the OKF v0.3 knowledge bundle (`kb/`) and machine-readable contracts (`contracts/`) to the Rust workspace (`services/`) is mechanical ([ADR-0012](../decisions/adr-0012-unified-rust-dmmf-and-in-memory-verification.md)): each bounded context owns isolated Cargo crates per architectural layer, validated both in milliseconds via in-memory adapters and end to end against the live distributed stack.

# File and crate projection

| Specification & contract artifacts | Rust workspace (`services/` & `tests/`) |
| :---- | :---- |
| `kb/concepts/*.md`, `kb/rules/br-<ctx>-*.md` | `services/crates/<context>-domain/src/*.rs` + `services/crates/<context>-domain/tests/*.rs` |
| `kb/rules/br-gen-*.md` | `services/crates/<context>-{application,presentation}/src/*.rs` + `services/crates/shop-runtime/tests/in_memory_shop_test.rs` |
| `kb/use-cases/*.md`, `kb/reactions/<context>.md` | `services/crates/<context>-application/src/{ports,fingerprints,use_cases}.rs` |
| `contracts/events/*.schema.json` | `services/crates/<context>-infra/src/messaging/**` + `services/crates/shop-envelope` |
| `contracts/data/<context>.yaml` | `services/crates/<context>-infra/src/persistence/**` + `services/migrations/<context>/NNNN_*.sql` |
| `contracts/http/<context>.openapi.yaml`, `contracts/refusals.yaml` | `services/crates/<context>-presentation/src/{dto,refusals,router}.rs` |
| `contracts/edge.yaml`, `contracts/bff.yaml` | `services/bins/{gateways,bffs}` + `kit/rust/edgekit` |
| `contracts/samples/manifest.json`, `tests/fixtures/*.json` | `services/crates/shop-runtime/tests/contract_samples_test.rs` |
| Worked example, cross-context idempotence & races (in-memory) | `services/crates/shop-runtime/tests/in_memory_shop_test.rs` |
| Live stack deterministic scenarios & process-control races | `tests/e2e/**/*.hurl`, `tests/races/*.sh`, `services/bins/{ops,payment-provider-sim,rule-executor}` |
| Actor portal macro-components, deterministic contract/axe floor & durable UI Gherkin (when `web_root` is active) | `web/apps/<portal>/src/**/*.feature`, `web/apps/<portal>/src/**/*.{ts,tsx}` ([ADR-0013](../decisions/adr-0013-declarative-rust-bff-gateways.md), [ADR-0014](../decisions/adr-0014-multi-design-system-ui-kit-and-gherkin-frontends.md), [ADR-0015](../decisions/adr-0015-agentic-portal-behavior-verification-and-evidence-model.md)) |

Reusable project-agnostic primitives live under `kit/rust/` and `kit/typescript/` with zero business vocabulary.

# Structured traceability headers (`@implements`)

Every source, binary, and integration-test module under `services/` declares its implemented specification identifiers in its top module documentation comment:

```rust
//! @implements UC-006, BR-SHP-004, BR-SHP-005, BR-SHP-006
```

`specctl trace` extracts these structured annotations mechanically across `contracts/`, `services/`, `tests/` (`# Design:` in Hurl/Gherkin and `@race:` in race scripts), and `web/` when configured (`# Design:` in co-located macro-component `.feature` files paired with `// @implements ...` headers on implementing TypeScript modules) to detect unimplemented rules/operations, dangling IDs, uncovered context domain rules in `<context>-domain`, or domain unit-test counts below the KB `# Examples` floor.

# Rust DMMF idioms by layer

## Domain (`<context>-domain`)

- `x-spec-concept-kind: identifier`, `measure`, `temporal` → newtype `struct` with private field, smart constructor (`parse` / `new`), and pure accessors.
- Choice concepts and lifecycle `subject` stages → algebraic `enum` with distinct per-stage struct variants making illegal states unrepresentable.
- Pure `decide` functions take explicit timestamps (`chrono::DateTime<Utc>`), perform zero I/O, and never use `async` or `serde`.
- Money and quantities use whole integer units (cents, grams, pieces); exact rational intermediate line amounts preserve exact numerator/denominator arithmetic until total rounding ([BR-ORD-010](../rules/br-ord-010-exact-line-amount.md), [BR-ORD-011](../rules/br-ord-011-merchandise-total.md)).

## Application (`<context>-application`)

- Ports are Rust traits (`#[async_trait]`, `Send + Sync`) isolating transactional storage, clock access, and external counterparties.
- Command and reaction handlers compose `kit/rust/workflow` (`command::once`, `reaction::once`, `commit::attempt`) with canonical SHA-256 request fingerprints ([ADR-0003](../decisions/adr-0003-canonical-request-fingerprint.md)).

## Presentation and messaging (`<context>-presentation`, `<context>-infra`)

- HTTP routes, status codes, headers, refusal priority order, and JSON field omission rules (`skip_serializing_if = "Option::is_none"`) match `contracts/http/`, `contracts/refusals.yaml`, and `contracts/samples/` byte for byte.
- Event topics (`<context>.<event-type>`), `event_type` strings, common envelope, and `data` payloads match `contracts/events/` and `contracts/samples/` byte for byte. Each publisher and consumer maintains its own isolated DTO module.

## Paginated list queries and wire mapping (`UC-014` through `UC-017`)

Read-only paginated list queries map declarative business terms from `kb/use-cases/uc-014..017.md` and `kb/rules/br-{gen-003,gen-004,ord-028..030,shp-016..017}.md` onto uniform HTTP query parameters and JSON response envelopes:

| Use case | HTTP route & role | Query parameters (`snake_case`) | Sort enum values (`sort`) | JSON collection envelope & item fields |
| :---- | :---- | :---- | :---- | :---- |
| [UC-014](../use-cases/uc-014-browse-the-offered-catalogue.md) | `GET /ordering/catalogue` (`customer`) | `q`, `selling_method` (`weighed` \| `unit`), `sort`, `limit` (`1..=100`, default `20`), `cursor` | `name_asc` (default), `code_asc`, `price_asc`, `price_desc` (tie-broken by `code ASC`) | `{ "products": [{ "code", "name", "selling_method", "price_cents" }], "next_cursor": string \| null }` |
| [UC-015](../use-cases/uc-015-list-catalogue-products.md) | `GET /ordering/products` (`merchandiser`) | `q`, `offer_status` (`on-offer` \| `withdrawn`), `selling_method` (`weighed` \| `unit`), `sort`, `limit` (`1..=100`, default `20`), `cursor` | `name_asc` (default), `code_asc`, `price_asc`, `price_desc` (tie-broken by `code ASC`) | `{ "products": [{ "code", "name", "selling_method", "price_cents", "offer_status" }], "next_cursor": string \| null }` |
| [UC-016](../use-cases/uc-016-list-customer-orders.md) | `GET /ordering/orders` (`customer`) | `q`, `stage` (`awaiting-payment` \| `confirmed` \| `finalized` \| `dispatched` \| `delivered` \| `undelivered` \| `cancelled`), `sort`, `limit` (`1..=100`, default `20`), `cursor` | `placed_at_desc` (default), `delivery_date_asc` (tie-broken by `order_number DESC`) | `{ "orders": [{ "order_number", "stage", "placed_at", "delivery_date", "order_cut_off", "line_count", "delivery_fee_cents", "estimated_total_cents", "maximum_total_cents", "final_total_cents"?, "payment_status", "cancellable" }], "next_cursor": string \| null }` |
| [UC-017](../use-cases/uc-017-list-carrier-shipments.md) | `GET /shipping/shipments` (`carrier`) | `q`, `stage` (`picked` \| `dispatched` \| `delivered` \| `delivery-failed`), `delivery_date` (`YYYY-MM-DD`), `sort`, `limit` (`1..=100`, default `20`), `cursor` | `delivery_date_asc` (default: `delivery_date ASC, order_cut_off ASC, order_number ASC`), `order_number_asc` (`order_number ASC`) | `{ "shipments": [{ "order_number", "shipment_stage", "delivery_date", "order_cut_off", "delivery_address": { "recipient_name", "street_and_number", "city", "postcode" }, "delivery_note"?, "line_count", "carrier_id"?, "tracking_number"?, "handed_over_at"?, "delivered_at"?, "failure_reason"? }], "next_cursor": string \| null }` |

# In-memory test harness vs production deployment adapters

Both verification modes execute the **exact same** `<context>-domain`, `<context>-application`, `<context>-presentation` routers, and `<context>-infra::messaging::events_dto` codecs, differing only at the injected port implementations:

| Concern | Fast in-memory harness (`shop-runtime/tests/`) | Production deployment (`services/bins/`) | Rationale |
| :---- | :---- | :---- | :---- |
| Process topology | Single test process merging context Axum routers | Eighteen production binaries (context APIs/workers/relays, context edge gateways, and actor-portal BFF gateways) | Millisecond inner-loop testing vs independent scaling, fault isolation, and security boundaries. |
| Persistence | Optimistic-revision snapshot stores (`rev` conflict detection, conflict injection, and unique-key guards) | Normalized PostgreSQL relational schemas (zero `json`/`jsonb`, SQL `CHECK` & `UNIQUE` constraints) | Zero-container unit/workflow speed (without evaluating full SQL syntax or locks) vs SQL-enforced durability ([ADR-0002](../decisions/adr-0002-normalized-relational-persistence.md)). |
| Messaging transport | In-memory ordered outbox drain & bus delivery | NATS JetStream via `async-nats` + transactional outbox relays | Deterministic synchronous settlement vs durable at-least-once delivery ([ADR-0006](../decisions/adr-0006-single-stream-ordered-event-delivery.md)). |
| Edge security | Trusted identity headers supplied directly to context routers | Dedicated JWT + Redis rate-limiting gateways stripping caller headers | Direct presentation testing vs production edge authentication ([ADR-0005](../decisions/adr-0005-gateway-edge-authentication.md)). |
| External systems | Scripted in-memory `PaymentProviderPort` and `MailSender` | HTTP payment provider client (+ dev simulator) and SMTP mailer queue (`lettre`) | Scripted deterministic fault injection vs real external I/O ([ADR-0007](../decisions/adr-0007-external-adapter-failure-semantics.md)). |
| Adjustable clock | `clock::ManualClock` | `dev-clock` Cargo feature backed by NATS KV bucket + `ops` binary | Instant clock jumps in `cargo test` vs multi-process clock sync in Compose E2E. |
