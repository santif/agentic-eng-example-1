---
type: Architecture Decision
title: "ADR-0007 External adapter failure semantics for payment provider and mail"
description: "Model payment provider calls around permanent instruction IDs with four-way outcomes and isolate SMTP delivery into a durable per-order queue with deterministic Message-ID deduplication."
tags: [billing, notifications, decision, payment, notification]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T12:05:00-03:00" }
x-spec-id: ADR-0007
---

# Context

External counterparties ([payment provider](../concepts/payment-provider.md) and SMTP mail servers) fail independently of internal services ([FR-GEN-010](../requirements/general.md#contexts-and-announcements)), and [BR-BIL-008](../rules/br-bil-008-single-charge-and-refund-execution.md) strictly prohibits duplicate charges or duplicate payouts when responses time out.

# Decision

1. **Payment provider:** Execute every `authorize`, `capture`, `void`, and `pay-out` instruction under a permanent deterministic identifier (`ATT-<order>-<n>`, `CAP-<order>`, `VOID-<order>`, `<refund-ref>`) following the normative contract in `contracts/external/payment-provider.openapi.yaml`:
   - **Atomic remainder release on capture & zero-total void:** `capture` (`CAP-<order>`, for `final total >= 0.01`) captures `final total` and atomically releases the remaining authorization (`authorized amount - final total`); a finalized total of `0.00` uses `void` (`VOID-<order>`) to release the full authorization.
   - **Authorization expiry (`valid_until`) & clock-skew margin:** Every `authorize` instruction carries a mandatory UTC delivery deadline `valid_until = min(initiated_at + provider_request_ttl, order cut-off)` where `provider_request_ttl` defaults to `60 seconds` (`PAYMENT_PROVIDER_REQUEST_TTL_SECONDS`). The provider must reject any `authorize` `PUT` arriving at or after `valid_until` as `declined("instruction expired")`. To account for clock skew between Billing and the provider, Billing considers an authorization deadline safely expired at the provider only once `now >= valid_until + clock_skew_margin`, where `clock_skew_margin` defaults to `10 seconds` (`PAYMENT_PROVIDER_CLOCK_SKEW_SECONDS`).
   - **Four-way outcome taxonomy:** Every call maps to `Accepted` (`200 status=accepted`), `Declined(reason)` (`200 status=declined`), `Unknown` (`202` pending or timeout), or `Unavailable` (`503` / transport failure). Any `Unknown` or `Unavailable` instruction persists in Billing as unsettled and is reconciled asynchronously via `GET /instructions/{id}` by `billing-scheduler`.
   - **Safe `404 instruction-unknown` reconciliation:**
     - For `capture`, `void`, and `pay-out`, `404` means the provider never received the instruction; `billing-scheduler` re-issues `PUT /instructions/{id}` under the exact same permanent identifier until settled.
     - For `authorize` (`ATT-<order>-<n>`), while `now < valid_until` and no cancellation is pending, `billing-scheduler` safely re-issues `PUT /instructions/{id}` with the identical `id` and `valid_until`. Once `now >= valid_until + clock_skew_margin`, `billing-scheduler` performs a final `GET /instructions/{id}` check:
       - If the provider still returns `404` (or `declined`), Billing immediately closes the attempt as `declined("provider unavailable")` **without waiting for `order cut-off`**: if `cancellation_pending = true`, [BIL-R002](../reactions/billing.md#bil-r002-handle-order-cancellation) closes the payment (`closed`); else if `now >= order cut-off`, [UC-004](../use-cases/uc-004-lapse-an-unpaid-payment.md) announces `Payment Declined` and lapses the payment (`lapsed`); else (`now < order cut-off`), the payment remains `open` and announces `Payment Declined` so the customer may try another payment method immediately.
       - If the final inquiry returns `authorized` (a delayed `PUT` arrived before `valid_until`), Billing follows normal settlement ownership: if `cancellation_pending = true`, [BIL-R002](../reactions/billing.md#bil-r002-handle-order-cancellation) announces `Payment Authorized` and immediately issues `VOID-<order>`; if `cancellation_pending = false` (even when `now >= order cut-off`), [UC-004](../use-cases/uc-004-lapse-an-unpaid-payment.md) extension 1a applies and the authorization counts (`authorized`, announcing `Payment Authorized`).
   - **Permanent refusals & conflicts (`declined`, `400`/`401`/`422`, `409`) — `PUT` only:**
     - `PermanentError` (`400`, `401`, `422`) and `Conflict` (`409`) apply **exclusively** to `PUT /instructions/{id}`. On read-only reconciliation inquiries (`GET /instructions/{id}`), only `200` (`accepted` / `declined` / `pending`) and `404` (`NotFound`) carry definitive semantics; any other `GET` status (`400`, `401`, `409`, `422`, `5xx`, or transport failure) maps to `Unavailable` so a transient authentication or proxy fault during inquiry never permanently aborts or declines an unsettled instruction.
     - On `authorize` `PUT`, client/auth rejections (`400`, `401`, `422`) confirm no funds were reserved: Billing closes the attempt as `declined` (applying the owning `UC-002` / `UC-004` / `BIL-R002` transition so the attempt never hangs) and records a `provider-instruction-failed` escalation in `billing.escalations`.
     - On `capture`, `void`, or `pay-out` `PUT`, permanent provider rejections (`declined`, `400`, `401`, `422`) halt automatic retries (`capture-failed`, `void-failed`, or refund state `failed`, with `unsettled = false` when no other unsettled refund remains) and record a `provider-instruction-failed` escalation in `billing.escalations`.
     - On `409 instruction-conflict` for **any** `PUT` instruction (including `authorize`), Billing never discards or assumes the outcome blindly: it records a `provider-instruction-conflict` escalation and first queries `GET /instructions/{id}` to reconcile against the provider's real state (`accepted` / `declined` / `pending`), halting further retries if the conflict cannot be reconciled cleanly.
     - **Late-reply isolation:** Settlement of any `authorize`, `capture`, or `void` reply applies only when the reply's instruction identifier matches the currently active `attempt_id` or `instruction_id` in durable payment state; delayed replies for superseded attempts are strict no-ops.
2. **E-mail delivery:** Decouple letter composition (`notifications-worker`, atomic with `recipient` and `handled_events`) from SMTP transport (`notifications-mailer` over `lettre` under PostgreSQL advisory lock), sending per order in recording order with deterministic `Message-ID` headers and exponential backoff on transient SMTP errors.

# Consequences

- Timeouts never trigger blind duplicate payment charges or duplicate refund payouts.
- Mail server outages never block event consumption in `notifications-worker`.
- Development simulators (`payment-provider-sim` and Mailpit) exercise the exact production wire protocols.
