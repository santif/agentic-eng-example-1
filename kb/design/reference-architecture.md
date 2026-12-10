---
type: Design Guide
title: "Reference architecture"
description: "This guide defines the dual-form system architecture: a pure in-memory Gleam executable reference and a multi-process Rust production deployment."
tags: [ordering, billing, shipping, notifications, design, architecture]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:10:00-03:00" }
---

# Overview

The Shop exists in two synchronized executable forms governed by the same knowledge bundle (`kb/`) and machine-readable contracts (`contracts/`):

1. **Executable functional reference (`design/`, Gleam):** A pure in-memory modular monolith implementing all four bounded contexts with zero external infrastructure dependencies ([ADR-0001](../decisions/adr-0001-pure-in-memory-functional-reference.md)).
2. **Production distributed services (`services/`, Rust):** Fourteen distroless container images over PostgreSQL, NATS JetStream, Redis, and SMTP, plus two development-only images (`ops`, `payment-provider-sim`) excluded from production builds.

# Bounded context entrypoints

Every context root in `design/src/<context>.gleam` exposes explicit named entrypoints stating the exact ports each responsibility requires, projecting one-to-one onto production process binaries:

| Context | Named entrypoints | Production binaries |
| :---- | :---- | :---- |
| [Ordering](../contexts/ordering.md) | `http_routes`, `event_subscription`, `outbox` | `ordering-gateway`, `ordering-api`, `ordering-worker`, `outbox-relay` (`OUTBOX_SCHEMA=ordering`) |
| [Billing](../contexts/billing.md) | `http_routes`, `event_subscription`, `outbox`, `scheduled_tasks` | `billing-gateway`, `billing-api`, `billing-worker`, `billing-scheduler`, `outbox-relay` (`OUTBOX_SCHEMA=billing`) |
| [Shipping](../contexts/shipping.md) | `http_routes`, `event_subscription`, `outbox` | `shipping-gateway`, `shipping-api`, `shipping-worker`, `outbox-relay` (`OUTBOX_SCHEMA=shipping`) |
| [Notifications](../contexts/notifications.md) | `event_subscription`, `mail_delivery` | `notifications-worker`, `notifications-mailer` |
| Shared infrastructure | — | `migrator` (one-shot SQL migration job) |

# Layer and dependency isolation

Each context splits into four strict layers (`domain`, `application`, `infra`, `presentation`; Notifications omits `presentation`):

- **`domain`:** Pure types, invariants, and `decide` functions. Depends solely on standard/time primitives; never imports `serde`, persistence, messaging, HTTP, or another context.
- **`application`:** Ports, use cases, and event reactions built on `workflow` (`load -> decide -> commit`). Depends solely on its own `domain` and `workflow`.
- **`infra`:** Persistence stores, row DTOs, event DTOs, subscriptions, and external adapters. Depends on its own `domain`, `application`, shared `shop-envelope`, `kit` libraries, and official drivers (`sqlx`, `async-nats`, `lettre`, `reqwest`). Never imports `presentation`.
- **`presentation`:** HTTP routes, request/response DTOs, and refusal mappers. Depends on its own `domain`, `application`, and `httpkit`. Never imports `infra`.
- **No cross-context imports:** Contexts share only wire contracts in `contracts/` and the common event envelope (`event_id`, `event_type`, `order_number`, `occurred_at`, `data`).

In `design/`, `architecture_test.gleam` enforces these boundaries statically and emits `traceability.json`. In `services/`, Cargo crate boundaries enforce them at compile time.

# Write shape and consistency guarantees

Every write operation follows **load → decide → commit** inside a single atomic transaction on the owning context's PostgreSQL schema:

1. **Idempotent command (`command::once`):** Checks `(requester, request_identifier)` journal by SHA-256 canonical fingerprint ([BR-GEN-001](../rules/br-gen-001-repeated-requests.md), [ADR-0003](../decisions/adr-0003-canonical-request-fingerprint.md)); replays recorded answer on identical retry, returns `409 request-identifier-conflict` on mismatch.
2. **Idempotent reaction (`reaction::once`):** Checks `handled_events(event_id)` ([FR-GEN-008](../requirements/general.md#contexts-and-announcements)); skips already-handled events without side effects.
3. **Optimistic concurrency (`commit::attempt`):** Retries up to three times on version or unique-constraint conflicts.
4. **Transactional outbox:** Aggregate rows, child rows, escalations, journal/handled-event entries, and `outbox` rows commit in one transaction; `outbox-relay` publishes in `position` order under a PostgreSQL advisory lock (`outbox-relay:<schema>`).

# Failure and recovery matrix

| Failure | Mechanism ensuring zero loss or duplication |
| :---- | :---- |
| API stops before commit | Nothing persisted; client retry executes cleanly as a first attempt. |
| API stops after commit, before response | Request journal committed atomically; client retry with same `Idempotency-Key` returns recorded outcome. |
| Concurrent writes race on one aggregate | Optimistic `WHERE version = $n` fails; workflow reloads and re-decides (up to 3 attempts). |
| Relay stops between publish and mark | Re-publishes on restart; NATS `Nats-Msg-Id` deduplicates within window and `handled_events` deduplicates forever. |
| Worker stops mid-event | Unacknowledged message redelivered after `BUS_ACK_WAIT_MS`; single-message pull consumer (`max_ack_pending = 1`) preserves order. |
| Malformed event breaks contract | Copied to `rejected.<context>.<topic>` and acknowledged so healthy events are never blocked. |
| Payment provider times out | Instruction stays unsettled with permanent ID; `billing-scheduler` (advisory lock) inquires and settles ([BR-BIL-008](../rules/br-bil-008-single-charge-and-refund-execution.md)). |
| Mail server unavailable | Letters remain queued in `notifications.emails` and retry with exponential backoff in per-order sequence under deterministic `Message-ID`. |

# Operational conventions

- Every runtime setting is read at startup via `kit/rust/envcfg` with fail-fast validation; secrets never reach logs.
- Every long-running binary exposes `GET /healthz`, `GET /readyz`, graceful `SIGTERM` shutdown, and a `healthcheck` subcommand for distroless container probes.
- Adjustable clock support (`dev-clock` Cargo feature) and development binaries (`ops`, `payment-provider-sim`) are compiled exclusively into development images and physically absent from production `release` builds.
