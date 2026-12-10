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

# Runtime configuration

Every environment variable read through `kit/rust/envcfg` across `services/` is cataloged below (checked automatically by `specctl invariants`):

| Variable | Binaries / scope | Default | Purpose |
| :---- | :---- | :---- | :---- |
| `BIND_ADDR` | HTTP APIs, gateways, workers, relays, scheduler, mailer, dev tools | `0.0.0.0:8080` | TCP socket address for HTTP/health listener. |
| `DATABASE_URL` | APIs, workers, relays, scheduler, mailer, `migrator`, `ops` | required | PostgreSQL connection URL. |
| `DB_MAX_CONNECTIONS` | Context APIs (`10`), workers / scheduler / mailer (`5`) | `10` / `5` | Maximum SQLx connection pool size. |
| `NATS_URL` | Workers, relays, `ops`, `shop-runtime` (`dev-clock`) | required (workers/relays/ops) | NATS JetStream server URL. |
| `BUS_ACK_WAIT_MS` | Context workers | `30000` | JetStream pull consumer acknowledgment timeout in milliseconds. |
| `OUTBOX_SCHEMA` | `outbox-relay` | required | Context PostgreSQL schema polled by the relay (`ordering`, `billing`, `shipping`). |
| `OUTBOX_POLL_MS` | `outbox-relay` | `100` | Poll interval in milliseconds when the outbox queue is idle. |
| `OUTBOX_BATCH_SIZE` | `outbox-relay` | `50` | Maximum unpublished outbox rows fetched per batch. |
| `UPSTREAM_BASE_URL` | Edge gateways | required | Internal base URL of the context backend HTTP API. |
| `UPSTREAM_TIMEOUT_MS` | Edge gateways | `15000` | Upstream reverse-proxy request timeout in milliseconds. |
| `EDGE_POLICY_PATH` | Edge gateways | embedded `contracts/edge.yaml` | Optional filesystem override for declarative edge policy YAML. |
| `JWT_ALG` | Edge gateways | `HS256` | Single accepted JWT signature algorithm (`HS256`, `RS256`, or `ES256`). |
| `JWT_KEY` | Edge gateways (when `JWKS_URL` unset), `ops` | required (without `JWKS_URL`) | Secret or PEM verification key (signing key in `ops`). |
| `JWKS_URL` | Edge gateways | none | Optional remote JWKS endpoint replacing static `JWT_KEY`. |
| `JWKS_CACHE_TTL_SECONDS` | Edge gateways | `300` | Cache TTL in seconds for fetched JWKS key sets. |
| `JWKS_TIMEOUT_MS` | Edge gateways | `5000` | HTTP timeout in milliseconds when fetching `JWKS_URL`. |
| `JWKS_MIN_REFRESH_INTERVAL_SECONDS` | Edge gateways | `10` | Minimum interval in seconds between consecutive live JWKS fetches (including post-failure cooldown). |
| `JWT_ISSUER` | Edge gateways | none | Optional expected JWT `iss` claim. |
| `JWT_AUDIENCE` | Edge gateways | none | Optional expected JWT `aud` claim. |
| `JWT_ROLE_CLAIM` | Edge gateways | policy `default_role_claim` (`role`) | JWT claim name carrying the caller role. |
| `REDIS_URL` | Edge gateways, `ops` | none | Optional Redis URL enabling sliding-window rate limiting (and reset flush in `ops`). |
| `RATE_LIMIT_MAX_REQUESTS` | Edge gateways | `120` | Maximum allowed requests per caller `sub` per window. |
| `RATE_LIMIT_WINDOW_SECONDS` | Edge gateways | `60` | Sliding rate-limit window duration in seconds. |
| `RATE_LIMIT_FAIL_CLOSED` | Edge gateways | `false` | When `true`, Redis outage returns `503 rate-limit-unavailable` and fails `/readyz`. |
| `PAYMENT_PROVIDER_BASE_URL` | `billing-api`, `billing-worker`, `billing-scheduler` | required | Base URL of the external payment provider HTTP API. |
| `PAYMENT_PROVIDER_API_KEY` | `billing-api`, `billing-worker`, `billing-scheduler`, `payment-provider-sim` | none | Optional bearer API key sent to (and enforced by) the payment provider. |
| `PAYMENT_PROVIDER_TIMEOUT_MS` | `billing-api`, `billing-worker`, `billing-scheduler` | `10000` | HTTP timeout in milliseconds for payment provider calls. |
| `PAYMENT_PROVIDER_REQUEST_TTL_SECONDS` | `billing-api`, `billing-worker`, `billing-scheduler` | `60` | Authorization `valid_until` TTL in seconds (`min(now + ttl, order_cut_off)`). |
| `PAYMENT_PROVIDER_CLOCK_SKEW_SECONDS` | `billing-api`, `billing-worker`, `billing-scheduler` | `10` | Safety margin in seconds added to `valid_until` before closing `404` attempts. |
| `SCHEDULER_INTERVAL_MS` | `billing-scheduler` | `1000` | Tick interval in milliseconds for payment lapse and reconciliation sweeps. |
| `MAILER_POLL_MS` | `notifications-mailer` | `500` | Poll interval in milliseconds for pending notification emails. |
| `MAILER_MAX_ATTEMPTS` | `notifications-mailer` | `5` | Maximum transient delivery attempts before marking an email failed. |
| `MAILER_BASE_BACKOFF_SECONDS` | `notifications-mailer` | `5` | Initial exponential retry backoff in seconds after transient SMTP failure. |
| `MAILER_MAX_BACKOFF_SECONDS` | `notifications-mailer` | `300` | Upper bound in seconds on exponential retry backoff. |
| `MAIL_MESSAGE_ID_DOMAIN` | `notifications-mailer` | `theshop.example` | Domain part used in deterministic RFC 5322 `Message-ID` headers. |
| `MAIL_TRANSPORT` | `notifications-mailer` | `smtp` | Delivery transport (`smtp` or `log`). |
| `MAIL_FROM` | `notifications-mailer` | `orders@theshop.example` | Sender address for outgoing notification letters. |
| `SMTP_HOST` | `notifications-mailer` (`MAIL_TRANSPORT=smtp`) | required for `smtp` | SMTP relay hostname. |
| `SMTP_PORT` | `notifications-mailer` | `1025` | SMTP relay port. |
| `SMTP_USERNAME` | `notifications-mailer` | none | Optional SMTP authentication username. |
| `SMTP_PASSWORD` | `notifications-mailer` | none | Optional SMTP authentication password (secret). |
| `SMTP_TLS` | `notifications-mailer` | `false` | Enables STARTTLS when `true`. |
| `DEV_CLOCK_ENABLED` | `shop-runtime` (`dev-clock` builds only) | `true` | Enables reading shared adjustable clock from NATS KV in development builds. |
| `DEV_CLOCK_BUCKET` | `shop-runtime`, `ops` (`dev-clock` builds only) | `shop_dev_clock` | NATS KV bucket storing adjustable clock state. |
| `PAYMENT_PROVIDER_SIM_URL` | `ops` (dev only) | none | Optional `payment-provider-sim` URL called during `POST /reset`. |
| `MAILPIT_API_URL` | `ops` (dev only) | none | Optional Mailpit HTTP API URL called to purge messages during `POST /reset`. |
| `RUST_LOG` | All binaries (`tracing_subscriber`) | `info` | Structured log verbosity filter. |
