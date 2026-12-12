---
type: Design Guide
title: "Edge security and external adapter contracts"
description: "This guide specifies gateway authentication, uniform malformed-input refusals, payment provider protocol semantics, and mail delivery guarantees."
tags: [ordering, billing, shipping, notifications, design, edge, payment, notification]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-12T02:18:00Z" }
---

# Overview

Edge gateways and external system adapters form the anti-corruption boundaries of the production system. Their normative route/role policies live in `contracts/edge.yaml` and refusal shapes in `contracts/refusals.yaml` ([ADR-0005](../decisions/adr-0005-gateway-edge-authentication.md), [ADR-0007](../decisions/adr-0007-external-adapter-failure-semantics.md), [ADR-0015](../decisions/adr-0015-keycloak-idp-and-multi-role-edge-claims.md)).

# Edge gateways and authentication

Every HTTP-facing context (`Ordering`, `Billing`, `Shipping`) is exposed exclusively through its dedicated gateway (`<context>-gateway`); backend API containers bind only on the internal network.

- **JWT verification:** Gateways accept `authorization: Bearer <JWT>` signed under the single configured algorithm (`HS256`, `RS256`, or `ES256`), verified either via a static key (`JWT_KEY`) or a cached remote JWKS endpoint (`JWKS_URL`, with `kid` lookup, key-rotation refetch on cache miss, and `503 authentication-unavailable` when the JWKS endpoint cannot be fetched and no cached key exists). Gateways require `exp`, validate `nbf` when present, validate `iss`/`aud` when configured, and match the route's required role (`customer`, `merchandiser`, `picker`, `carrier`) from `JWT_ROLE_CLAIM` (supporting flat claim names such as `role`/`roles` or dot-delimited nested paths such as `realm_access.roles`, matching either a single string or membership in a JSON array of strings per [ADR-0015](../decisions/adr-0015-keycloak-idp-and-multi-role-edge-claims.md)) plus mandatory claims (`email` for [UC-001](../use-cases/uc-001-place-an-order.md)).
- **Header sanitization and injection:** Gateways strip any incoming identity headers (`x-customer-id`, `x-customer-email`, `x-merchandiser-id`, `x-picker-id`, `x-carrier-id`) before injecting verified values from `sub` and `email`.
- **Rate limiting:** Sliding-window per-caller (`sub`) counter stored in Redis (`kit/rust/rediskit`) with configurable fail-open/fail-closed behavior.
- **Uniform edge and malformed-input refusals:**
  - `401 not-authenticated` (missing/invalid/expired token), `403 not-authorised` (missing role or required claim), `404 route-not-found`, `405 method-not-allowed`, `429 rate-limited`, `502 upstream-unavailable`, `503 authentication-unavailable` / `rate-limit-unavailable`, `504 upstream-timeout`.
  - Context presentation routers and gateways return uniform `400 {"refusal":"request-unreadable"}` on malformed JSON bodies and `415` on non-JSON media types.
  - Backend APIs still require identity headers and return `401 {"refusal":"requester-not-identified"}` if reached directly without them.

# Payment provider adapter semantics

Billing communicates with the external [payment provider](../concepts/payment-provider.md) through the HTTP protocol specified in `contracts/external/payment-provider.openapi.yaml`, built around **permanent instruction identifiers** (`ATT-<order>-<n>`, `CAP-<order>`, `VOID-<order>`, `<refund-ref>`, see [BR-BIL-008](../rules/br-bil-008-single-charge-and-refund-execution.md)):

- **Operations:** `PUT /instructions/{identifier}` (`authorize` with mandatory `valid_until = min(initiated_at + 60s, order cut-off)`, `capture` which atomically releases any uncaptured remainder, `void` for full cancellation release and `0.00` finalized totals, `pay-out`) and `GET /instructions/{identifier}` (reconciliation inquiry). Default `PAYMENT_PROVIDER_REQUEST_TTL_SECONDS=60` and `PAYMENT_PROVIDER_CLOCK_SKEW_SECONDS=10`.
- **Idempotence & expiry guarantees:** Executing the same instruction identifier with identical parameters changes nothing and returns the first outcome; conflicting parameters return `409 instruction-conflict`. Any `authorize` `PUT` arriving at or after `valid_until` is rejected by the provider as `declined` (`"instruction expired"`).
- **Four-way outcome taxonomy:** Every provider call maps deterministically to:
  1. `Accepted` — provider confirmed execution (`200 status=accepted`).
  2. `Declined(reason)` — provider rejected the instruction (`200 status=declined`). On `authorize`, transitions attempt to `declined`; on `capture`, `void`, or `pay-out`, transitions the instruction to failed (`capture-failed`, `void-failed`, or refund `failed`), clears `unsettled`, and escalates to manual staff operations.
  3. `Unknown` (`Pending`) — provider accepted for asynchronous settlement (`202`) or timed out; Billing persists the unsettled instruction and `billing-scheduler` reconciles via `GET /instructions/{identifier}`.
  4. `Unavailable` — provider unreachable (`503` / transport failure) without confirmation; Billing persists the unsettled instruction (returning `202 processing` in [UC-002](../use-cases/uc-002-pay-for-an-order.md)) so `billing-scheduler` reconciles via `GET /instructions/{identifier}`.
- **Non-retryable defects (`400`, `401`, `422`, `409`) — `PUT` only:**
  - `PermanentError` (`400`/`401`/`422`) and `Conflict` (`409`) apply solely to `PUT /instructions/{identifier}`. On `GET /instructions/{identifier}`, any response other than `200` or `404` maps to `Unavailable` and retries later.
  - On `authorize` `PUT`, `400`/`401`/`422` close the attempt as `declined` (applying `UC-002`/`UC-004`/`BIL-R002` ownership) and record a `provider-instruction-failed` escalation. On `capture`/`void`/`pay-out` `PUT`, they halt retries (`capture-failed`/`void-failed`/`failed`) and record an escalation.
  - On `409 instruction-conflict` (any `PUT` instruction), Billing records a `provider-instruction-conflict` escalation and first queries `GET /instructions/{identifier}` to observe and reconcile against the provider's real state.
  - Delayed replies whose instruction identifier does not match the active `attempt_id`/`instruction_id` are ignored as no-ops.
- **Safe `404 instruction-unknown` recovery:** For `capture`, `void`, and `pay-out`, `billing-scheduler` re-issues `PUT /instructions/{identifier}` under the same ID. For `authorize`, `billing-scheduler` re-issues `PUT` with the identical `valid_until` while `now < valid_until` and no cancellation is pending; once `now >= valid_until + clock_skew_margin`, a final `GET /instructions/{identifier}` either closes the attempt as `declined("provider unavailable")` immediately on `404` (without waiting for `order cut-off`), or reconciles an `authorized` reply by voiding **only** when `cancellation_pending = true` and honoring [UC-004](../use-cases/uc-004-lapse-an-unpaid-payment.md) extension 1a otherwise ([ADR-0007](../decisions/adr-0007-external-adapter-failure-semantics.md)).

# Mail delivery adapter semantics

Notifications separates **composing & recording letters** from **transport delivery**:

- `notifications-worker` persists each composed [notification letter](../concepts/notification-letter.md) atomically inside `notifications.emails` in the same transaction as the [recipient](../concepts/recipient.md) update and `handled_events` record.
- `notifications-mailer` acquires the PostgreSQL advisory lock `notifications-mailer`, reads pending letters oldest-first, and delivers via `lettre` (SMTP with configurable TLS, or `log` transport).
- **Delivery guarantees:**
  - **At-least-once delivery** with a deterministic `Message-ID` derived from the recorded letter identifier so retries are deduplicated downstream.
  - **Per-order ordering:** Pending e-mails for the same order are delivered in exact recording order; if an e-mail fails transiently, later e-mails for that order wait rather than overtaking it.
  - **Failure classification:** Transient SMTP/network errors retry with exponential backoff up to `MAILER_MAX_ATTEMPTS`; permanent rejections or exhausted attempts are marked visibly as failed without blocking unrelated orders.

# Development control plane (`dev-clock`)

In development and automated verification builds (`--features ops/dev-clock`):

- `ops` provides `GET/PUT/DELETE /clock` (supporting `"stopped": true` frozen instants shared via a NATS KV bucket), `POST /tokens`, `GET/POST /events`, `GET /settled`, and `POST /reset` (multi-pass clean slate including external simulator and Mailpit reset hooks).
- An optional local Keycloak OIDC overlay (`compose.keycloak.yaml`, `infra/keycloak/realm-the-shop.json`, `make up-keycloak`) provisions realm `the-shop` (confidential BFF clients, public PKCE + Device Flow `shop-cli` client, and single/multi-role seed users) and switches gateways to `RS256` JWKS verification while keeping the default `ops` `HS256` stack intact for deterministic OKF §10 attestations ([ADR-0015](../decisions/adr-0015-keycloak-idp-and-multi-role-edge-claims.md)).
- `payment-provider-sim` implements the exact payment provider protocol in memory with scriptable control endpoints (`PUT /scripts/...`, `GET /instructed`, `POST /reset`).
- Production `release` builds compile without `dev-clock`, excluding both the mutable clock and `ops`.
