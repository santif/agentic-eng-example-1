---
type: Design Guide
title: "Reference architecture"
description: "This guide defines the unified Rust DMMF system architecture across pure domain/application crates, zero-container in-memory verification, and multi-process production deployment."
tags: [ordering, billing, shipping, notifications, design, architecture]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-12T23:59:00Z" }
---

# Overview

The Shop is implemented in a single unified Rust workspace (`services/` and `kit/rust/`) governed by the knowledge bundle (`kb/`) and machine-readable contracts (`contracts/`) ([ADR-0012](../decisions/adr-0012-unified-rust-dmmf-and-in-memory-verification.md)):

1. **Zero-container in-memory execution (`cargo test --workspace`):** Pure `<context>-domain` crates, port-driven `<context>-application` services, Axum `<context>-presentation` routers, and wire `<context>-infra` event DTOs wired over optimistic-revision in-memory snapshot stores (with conflict detection and deterministic conflict injection), an ordered in-memory event bus, `ManualClock`, and scripted external counterparties (`services/crates/shop-runtime/tests/in_memory_shop_test.rs`).
2. **Production distributed services (`services/bins/`):** Eighteen distroless container images (fourteen bounded-context and infrastructure binaries plus four declarative actor-portal BFF gateways under [ADR-0013](../decisions/adr-0013-declarative-rust-bff-gateways.md)) over PostgreSQL, NATS JetStream, Redis, and SMTP, plus development-only verification binaries (`ops`, `payment-provider-sim`, `rule-executor`) excluded from production builds.

# Bounded context entrypoints

Every bounded context exposes explicit responsibilities through `<context>-application` and `<context>-presentation`, projecting directly onto production process binaries:

| Context | Responsibilities | Production binaries |
| :---- | :---- | :---- |
| [Ordering](../contexts/ordering.md) | HTTP routes, event subscription, outbox relay | `ordering-gateway`, `ordering-api`, `ordering-worker`, `outbox-relay` (`OUTBOX_SCHEMA=ordering`) |
| [Billing](../contexts/billing.md) | HTTP routes, event subscription, outbox relay, scheduled tasks | `billing-gateway`, `billing-api`, `billing-worker`, `billing-scheduler`, `outbox-relay` (`OUTBOX_SCHEMA=billing`) |
| [Shipping](../contexts/shipping.md) | HTTP routes, event subscription, outbox relay | `shipping-gateway`, `shipping-api`, `shipping-worker`, `outbox-relay` (`OUTBOX_SCHEMA=shipping`) |
| [Notifications](../contexts/notifications.md) | Event subscription, mail delivery runner | `notifications-worker`, `notifications-mailer` |
| Actor-portal edge BFFs ([ADR-0013](../decisions/adr-0013-declarative-rust-bff-gateways.md)) | Redis browser sessions, CSRF, rate limiting, multi-upstream pass-through, static SPA hosting | `storefront-bff`, `merchandising-bff`, `picking-bff`, `carrier-bff` |
| Shared infrastructure | — | `migrator` (one-shot SQL migration job) |

# Layer and dependency isolation

Each context splits into four strict Cargo crates (`<context>-domain`, `<context>-application`, `<context>-infra`, `<context>-presentation`; Notifications omits `presentation`):

- **`domain`:** Pure types, invariants, and synchronous `decide` functions. Depends solely on standard/time primitives; never imports `serde`, `tokio`, persistence, messaging, HTTP, or another context.
- **`application`:** Trait ports, use cases, and event reactions built on `workflow` (`load -> decide -> commit`). Depends solely on its own `domain`, `clock`, `workflow`, and pure port traits from `kit/rust` (such as `mailkit` in Notifications).
- **`infra`:** Persistence stores, row DTOs, event DTOs, subscriptions, and external adapters. Depends on its own `domain`, `application`, shared `shop-envelope`, `kit/rust` libraries, and official drivers (`sqlx`, `async-nats`, `lettre`, `reqwest`). Never imports `presentation`.
- **`presentation`:** HTTP routes, request/response DTOs, and refusal mappers. Depends on its own `domain`, `application`, and `httpkit`. Never imports `infra`.
- **No cross-context imports:** Contexts share only wire contracts in `contracts/` and the common event envelope (`event_id`, `event_type`, `order_number`, `occurred_at`, `data`).

Cargo crate boundaries, `specctl invariants`, and `services/crates/shop-runtime/tests/architecture_test.rs` enforce these boundaries at compile and test time.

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

- Binaries read runtime settings at startup via `kit/rust/envcfg`. The tracing subscriber reads `RUST_LOG` directly and falls back to `info` if the filter is absent or invalid.
- Every long-running binary exposes `GET /healthz`, `GET /readyz`, graceful `SIGTERM` shutdown, and a `healthcheck` subcommand for distroless container probes.
- Adjustable clock support (`dev-clock` Cargo feature) and development binaries (`ops`, `payment-provider-sim`, `rule-executor`) are compiled exclusively into development/verification targets and physically absent from production `release` builds.

# Runtime configuration

Every environment variable read through `kit/rust/envcfg` across `services/` is cataloged below (checked automatically by `specctl invariants`):

| Variable | Binaries / scope | Default | Purpose |
| :---- | :---- | :---- | :---- |
| `BIND_ADDR` | HTTP APIs, gateways, workers, relays, scheduler, mailer, dev tools | `0.0.0.0:8080` | TCP socket address for HTTP/health listener. |
| `DATABASE_URL` | APIs, workers, relays, scheduler, mailer, `migrator`, `ops` | required | PostgreSQL connection URL. |
| `DB_MAX_CONNECTIONS` | Context APIs (`10`), workers / scheduler / mailer (`5`) | `10` / `5` | Maximum SQLx connection pool size. |
| `NATS_URL` | Workers, relays, `ops`, and services using `shop-runtime`'s development clock | Required for workers, relays, and `ops`. Optional for clients that use it only for the development clock. | NATS JetStream server URL. A development client without a JetStream connection or URL uses the system clock. |
| `BUS_ACK_WAIT_MS` | Context workers | `30000` (`4000` in Compose) | JetStream pull consumer acknowledgment timeout in milliseconds. |
| `OUTBOX_SCHEMA` | `outbox-relay` | required | Context PostgreSQL schema polled by the relay (`ordering`, `billing`, `shipping`). |
| `OUTBOX_POLL_MS` | `outbox-relay` | `100` | Poll interval in milliseconds when the outbox queue is idle. |
| `OUTBOX_BATCH_SIZE` | `outbox-relay` | `50` | Maximum unpublished outbox rows fetched per batch. |
| `UPSTREAM_BASE_URL` | Edge gateways | required | Internal base URL of the context backend HTTP API. |
| `ORDERING_UPSTREAM_URL` | `storefront-bff`, `merchandising-bff` | required | Internal base URL of the Ordering backend HTTP API (`ordering-api`). |
| `BILLING_UPSTREAM_URL` | `storefront-bff` | required | Internal base URL of the Billing backend HTTP API (`billing-api`). |
| `SHIPPING_UPSTREAM_URL` | `picking-bff`, `carrier-bff` | required | Internal base URL of the Shipping backend HTTP API (`shipping-api`). |
| `UPSTREAM_TIMEOUT_MS` | Edge gateways, BFF gateways | `15000` | Upstream reverse-proxy request timeout in milliseconds. |
| `EDGE_POLICY_PATH` | Edge gateways, BFF gateways | embedded `contracts/edge.yaml` | Optional filesystem override for declarative edge policy YAML. |
| `BFF_POLICY_PATH` | BFF gateways | embedded `contracts/bff.yaml` | Optional filesystem override for declarative BFF portal policy YAML. |
| `JWT_ALG` | Edge gateways, BFF gateways | `HS256` | Single accepted JWT signature algorithm (`HS256`, `RS256`, or `ES256`). |
| `JWT_KEY` | Edge gateways, BFF gateways (when `JWKS_URL` is unset), `ops` (always) | required in those scopes | Secret or PEM verification key for gateways and BFFs. `ops` uses an HS256 signing secret. |
| `JWKS_URL` | Edge gateways, BFF gateways | none | Optional remote JWKS endpoint replacing static `JWT_KEY`. |
| `JWKS_CACHE_TTL_SECONDS` | Edge gateways, BFF gateways | `300` | Cache TTL in seconds for fetched JWKS key sets. |
| `JWKS_TIMEOUT_MS` | Edge gateways, BFF gateways | `5000` | HTTP timeout in milliseconds when fetching `JWKS_URL`. |
| `JWKS_MIN_REFRESH_INTERVAL_SECONDS` | Edge gateways, BFF gateways | `10` | Minimum interval in seconds between consecutive live JWKS fetches (including post-failure cooldown). |
| `JWT_ISSUER` | Edge gateways, BFF gateways | none | Optional expected JWT `iss` claim. |
| `JWT_AUDIENCE` | Edge gateways, BFF gateways | none | Optional expected JWT `aud` claim. |
| `JWT_ROLE_CLAIM` | Edge gateways, BFF gateways | policy `default_role_claim` (`role`) | JWT claim name or dot-delimited path carrying the caller role string or array of role strings. |
| `REDIS_URL` | BFF gateways (required), Edge gateways (optional), `ops` (optional) | required for BFFs; none for context gateways | Redis connection URL backing BFF session/PKCE storage (`bff:sess:*`), sliding-window rate limiting, and `ops` reset flush. |
| `RATE_LIMIT_MAX_REQUESTS` | Edge gateways, BFF gateways | `120` (`500` in Compose) | Maximum allowed requests per caller `sub` per window. |
| `RATE_LIMIT_WINDOW_SECONDS` | Edge gateways, BFF gateways | `60` | Sliding rate-limit window duration in seconds. |
| `RATE_LIMIT_FAIL_CLOSED` | Edge gateways, BFF gateways | `false` | When `true`, Redis outage returns `503 rate-limit-unavailable` and fails `/readyz`. |
| `COOKIE_SECURE` | BFF gateways | `true` (`false` in plain-HTTP Compose) | Emits `__Host-bff_session` with `Secure` when `true`, or `bff_session` for local plain-HTTP `127.0.0.1` development when `false`. |
| `SESSION_MAX_TTL_SECONDS` | BFF gateways | `28800` | Upper bound in seconds on Redis browser session lifetime (`min(jwt.exp - now, SESSION_MAX_TTL_SECONDS)`). |
| `DEV_AUTH_TOKEN_EXCHANGE` | BFF gateways | `false` (`true` in Compose) | Enables `POST /auth/session` JSON token exchange for local development and automated verification ([ADR-0013](../decisions/adr-0013-declarative-rust-bff-gateways.md)). |
| `BFF_ALLOWED_ORIGINS` | BFF gateways | none (matches `Origin` against `Host`) | Optional comma-separated allowlist of permitted browser `Origin` header values on CSRF-checked mutations. |
| `OIDC_AUTH_URL` | BFF gateways | none | Optional OIDC authorization endpoint enabling confidential PKCE `GET /auth/login` and `GET /auth/callback`. |
| `OIDC_TOKEN_URL` | BFF gateways (when `OIDC_AUTH_URL` is set) | required with `OIDC_AUTH_URL` | OIDC back-channel token exchange endpoint. |
| `OIDC_CLIENT_ID` | BFF gateways (when `OIDC_AUTH_URL` is set) | required with `OIDC_AUTH_URL` | OIDC relying-party client identifier. |
| `OIDC_CLIENT_SECRET` | BFF gateways (when `OIDC_AUTH_URL` is set) | required with `OIDC_AUTH_URL` | OIDC confidential client secret. |
| `OIDC_REDIRECT_URI` | BFF gateways (when `OIDC_AUTH_URL` is set) | required with `OIDC_AUTH_URL` | Registered OIDC callback redirect URI for the portal BFF. |
| `OIDC_SCOPES` | BFF gateways (when `OIDC_AUTH_URL` is set) | `openid profile email` | Space-delimited OIDC scopes requested during `GET /auth/login`. |
| `STATIC_DIR` | BFF gateways | none | Optional directory of compiled SPA assets served same-origin with `index.html` client-route fallback. |
| `PAYMENT_PROVIDER_BASE_URL` | `billing-api`, `billing-worker`, `billing-scheduler` | required | Base URL of the external payment provider HTTP API. |
| `PAYMENT_PROVIDER_API_KEY` | `billing-api`, `billing-worker`, `billing-scheduler`, `payment-provider-sim` | none | Optional bearer API key sent to (and enforced by) the payment provider. |
| `PAYMENT_PROVIDER_TIMEOUT_MS` | `billing-api`, `billing-worker`, `billing-scheduler` | `10000` | HTTP timeout in milliseconds for payment provider calls. |
| `PAYMENT_PROVIDER_REQUEST_TTL_SECONDS` | `billing-api`, `billing-worker`, `billing-scheduler` | `60` | Authorization `valid_until` TTL in seconds (`min(now + ttl, order_cut_off)`). |
| `PAYMENT_PROVIDER_CLOCK_SKEW_SECONDS` | `billing-api`, `billing-worker`, `billing-scheduler` | `10` | Safety margin in seconds added to `valid_until` before closing `404` attempts. |
| `SCHEDULER_INTERVAL_MS` | `billing-scheduler` | `500` | Tick interval in milliseconds for payment lapse and reconciliation sweeps. |
| `MAILER_POLL_MS` | `notifications-mailer` | `500` | Poll interval in milliseconds for pending notification emails. |
| `MAILER_MAX_ATTEMPTS` | `notifications-mailer` | `5` | Maximum transient delivery attempts before marking an email failed. |
| `MAILER_BASE_BACKOFF_SECONDS` | `notifications-mailer` | `5` | Initial exponential retry backoff in seconds after transient SMTP failure. |
| `MAILER_MAX_BACKOFF_SECONDS` | `notifications-mailer` | `300` | Upper bound in seconds on exponential retry backoff. |
| `MAIL_MESSAGE_ID_DOMAIN` | `notifications-mailer` | `theshop.example` | Domain part used in deterministic RFC 5322 `Message-ID` headers. |
| `MAIL_TRANSPORT` | `notifications-mailer` | `smtp` | Delivery transport (`smtp` or `log`). |
| `MAIL_FROM` | `notifications-mailer` (`MAIL_TRANSPORT=smtp`) | `orders@theshop.example` | Sender address for outgoing notification letters. |
| `SMTP_HOST` | `notifications-mailer` (`MAIL_TRANSPORT=smtp`) | required for `smtp` | SMTP relay hostname. |
| `SMTP_PORT` | `notifications-mailer` | `1025` | SMTP relay port. |
| `SMTP_USERNAME` | `notifications-mailer` | none | Optional SMTP authentication username. |
| `SMTP_PASSWORD` | `notifications-mailer` | none | Optional SMTP authentication password (secret). |
| `SMTP_TLS` | `notifications-mailer` | `false` | Enables STARTTLS when `true`. |
| `DEV_CLOCK_ENABLED` | `shop-runtime` (`dev-clock` builds only) | `true` | Enables reading shared adjustable clock from NATS KV in development builds. |
| `DEV_CLOCK_BUCKET` | `shop-runtime`, `ops` (`dev-clock` builds only) | `dev_clock` | NATS KV bucket storing adjustable clock state. |
| `PAYMENT_PROVIDER_SIM_URL` | `ops` (dev only) | none | Optional `payment-provider-sim` URL called during `POST /reset`. |
| `MAILPIT_API_URL` | `ops` (dev only) | none | Optional Mailpit HTTP API URL called to purge messages during `POST /reset`. |
| `RUST_LOG` | All binaries (`tracing_subscriber`) | `info` | Structured log verbosity filter. |
