---
type: Design Guide
title: "Edge security and external adapter contracts"
description: "This guide specifies gateway authentication, uniform malformed-input refusals, payment provider protocol semantics, and mail delivery guarantees."
tags: [ordering, billing, shipping, notifications, design, edge, payment, notification]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:36:00-03:00" }
---

# Overview

Edge gateways and external system adapters form the anti-corruption boundaries of the production system. Their normative route/role policies live in `contracts/edge.yaml` and refusal shapes in `contracts/refusals.yaml` ([ADR-0005](../decisions/adr-0005-gateway-edge-authentication.md), [ADR-0007](../decisions/adr-0007-external-adapter-failure-semantics.md)).

# Edge gateways and authentication

Every HTTP-facing context (`Ordering`, `Billing`, `Shipping`) is exposed exclusively through its dedicated gateway (`<context>-gateway`); backend API containers bind only on the internal network.

- **JWT verification:** Gateways accept `authorization: Bearer <JWT>` signed under the single configured algorithm (`HS256`, `RS256`, or `ES256`), requiring `exp`, validating `nbf` when present, validating `iss`/`aud` when configured, and matching the route's required role (`customer`, `merchandiser`, `picker`, `carrier`) plus mandatory claims (`email` for [UC-001](../use-cases/uc-001-place-an-order.md)).
- **Header sanitization and injection:** Gateways strip any incoming identity headers (`x-customer-id`, `x-customer-email`, `x-merchandiser-id`, `x-picker-id`, `x-carrier-id`) before injecting verified values from `sub` and `email`.
- **Rate limiting:** Sliding-window per-caller (`sub`) counter stored in Redis (`kit/rust/rediskit`) with configurable fail-open/fail-closed behavior.
- **Uniform edge and malformed-input refusals:**
  - `401 not-authenticated` (missing/invalid/expired token), `403 not-authorised` (missing role or required claim), `404 route-not-found`, `405 method-not-allowed`, `429 rate-limited`, `502 upstream-unavailable`, `503 authentication-unavailable` / `rate-limit-unavailable`, `504 upstream-timeout`.
  - Both Gleam (`design/`) and Rust (`services/`) return uniform `400 {"refusal":"request-unreadable"}` on malformed JSON bodies and `415` on non-JSON media types.
  - Backend APIs still require identity headers and return `401 {"refusal":"requester-not-identified"}` if reached directly without them.

# Payment provider adapter semantics

Billing communicates with the external [payment provider](../concepts/payment-provider.md) through the HTTP protocol specified in `contracts/external/payment-provider.openapi.yaml`, built around **permanent instruction identifiers** (`ATT-<order>-<n>`, `CAP-<order>`, `VOID-<order>`, `<refund-ref>`, see [BR-BIL-008](../rules/br-bil-008-single-charge-and-refund-execution.md)):

- **Operations:** `PUT /instructions/{identifier}` (`authorize` with mandatory `valid_until`, `capture` which atomically releases any uncaptured remainder, `void` for full cancellation release and `0.00` finalized totals, `pay-out`) and `GET /instructions/{identifier}` (reconciliation inquiry).
- **Idempotence & expiry guarantees:** Executing the same instruction identifier with identical parameters changes nothing and returns the first outcome; conflicting parameters return `409 instruction-conflict`. Any `authorize` `PUT` arriving at or after `valid_until` is rejected by the provider as `declined` (`"instruction expired"`).
- **Four-way outcome taxonomy:** Every provider call maps deterministically to:
  1. `Accepted` — provider confirmed execution (`200 status=accepted`).
  2. `Declined(reason)` — provider rejected the instruction (`200 status=declined`). On `authorize`, transitions attempt to `declined`; on `capture`, `void`, or `pay-out`, marks the instruction permanently failed and escalates to manual staff operations.
  3. `Unknown` (`Pending`) — provider accepted for asynchronous settlement (`202`) or timed out; Billing persists the unsettled instruction and `billing-scheduler` reconciles via `GET /instructions/{identifier}`.
  4. `Unavailable` — provider unreachable (`503` / transport failure) without confirmation; Billing persists the unsettled instruction (returning `202 processing` in [UC-002](../use-cases/uc-002-pay-for-an-order.md)) so `billing-scheduler` reconciles via `GET /instructions/{identifier}`.
- **Non-retryable defects (`409`, `400`, `401`, `422`):** `409 instruction-conflict` and client/auth errors (`400`, `401`, `422`) never retry blindly; Billing preserves payment state and records an operational escalation.
- **Safe `404 instruction-unknown` recovery:** For `capture`, `void`, and `pay-out`, `billing-scheduler` re-issues `PUT /instructions/{identifier}` under the same ID. For `authorize`, `billing-scheduler` re-issues `PUT` with the identical `valid_until` while `now < valid_until` and no cancellation is pending; if cancellation is pending or `now >= order cut-off`, Billing waits until `now >= valid_until` and confirms via a final `GET /instructions/{identifier}` before settling as `declined` (`"provider unavailable"`), preventing orphaned holds from delayed in-flight `PUT` requests ([ADR-0007](../decisions/adr-0007-external-adapter-failure-semantics.md)).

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
- `payment-provider-sim` implements the exact payment provider protocol in memory with scriptable control endpoints (`PUT /scripts/...`, `GET /instructed`, `POST /reset`).
- Production `release` builds compile without `dev-clock`, excluding both the mutable clock and `ops`.
