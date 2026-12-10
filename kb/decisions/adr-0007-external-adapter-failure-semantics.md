---
type: Architecture Decision
title: "ADR-0007 External adapter failure semantics for payment provider and mail"
description: "Model payment provider calls around permanent instruction IDs with four-way outcomes and isolate SMTP delivery into a durable per-order queue with deterministic Message-ID deduplication."
tags: [billing, notifications, decision, payment, notification]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:36:00-03:00" }
x-spec-id: ADR-0007
---

# Context

External counterparties ([payment provider](../concepts/payment-provider.md) and SMTP mail servers) fail independently of internal services ([FR-GEN-010](../requirements/general.md#contexts-and-announcements)), and [BR-BIL-008](../rules/br-bil-008-single-charge-and-refund-execution.md) strictly prohibits duplicate charges or duplicate payouts when responses time out.

# Decision

1. **Payment provider:** Execute every `authorize`, `capture`, `void`, and `pay-out` instruction under a permanent deterministic identifier (`ATT-<order>-<n>`, `CAP-<order>`, `VOID-<order>`, `<refund-ref>`) following the normative contract in `contracts/external/payment-provider.openapi.yaml`:
   - **Atomic remainder release on capture & zero-total void:** `capture` (`CAP-<order>`, for `final total >= 0.01`) captures `final total` and atomically releases the remaining authorization (`authorized amount - final total`); a finalized total of `0.00` uses `void` (`VOID-<order>`) to release the full authorization.
   - **Authorization expiry (`valid_until`) against delayed `PUT` races:** Every `authorize` instruction carries a mandatory UTC delivery deadline `valid_until` (`requested_at + provider_request_ttl`, capped at `order cut-off`). The provider must reject any `authorize` `PUT` arriving at or after `valid_until` as `declined("instruction expired")`.
   - **Four-way outcome taxonomy:** Every call maps to `Accepted` (`200 status=accepted`), `Declined(reason)` (`200 status=declined`), `Unknown` (`202` pending or timeout), or `Unavailable` (`503` / transport failure). Any `Unknown` or `Unavailable` instruction persists in Billing as unsettled and is reconciled asynchronously via `GET /instructions/{id}` by `billing-scheduler`.
   - **Safe `404 instruction-unknown` reconciliation:**
     - For `capture`, `void`, and `pay-out`, `404` means the provider never received the instruction; `billing-scheduler` re-issues `PUT /instructions/{id}` under the exact same permanent identifier until settled.
     - For `authorize` (`ATT-<order>-<n>`), `404` before `valid_until` does not prove a delayed `PUT` cannot still arrive. While `now < valid_until` and no cancellation is pending, `billing-scheduler` re-issues `PUT /instructions/{id}` with the identical `id` and `valid_until`. When cancellation is pending or `now >= order cut-off`, Billing waits until `now >= valid_until` and performs a final `GET /instructions/{id}` check: if the delayed `PUT` succeeded before `valid_until`, Billing observes `authorized` and executes `VOID-<order>` under [BIL-R002](../reactions/billing.md#bil-r002-handle-order-cancellation); only if `GET` still returns `404` (or `declined`) at or after `valid_until` does Billing settle the attempt as `declined("provider unavailable")` and run the owning settlement transition ([UC-004](../use-cases/uc-004-lapse-an-unpaid-payment.md) or [BIL-R002](../reactions/billing.md#bil-r002-handle-order-cancellation)).
   - **Permanent refusals & conflicts (`declined`/`422`/`409`):** A permanent provider refusal on `capture`, `void`, or `pay-out`, a `409 instruction-conflict` on any instruction, or a `400`/`401`/`422` contract/auth error is never retried blindly; Billing preserves payment state, marks the instruction permanently failed, and escalates to manual staff operations (`billing.escalations` + `ERROR`/`WARN` log).
2. **E-mail delivery:** Decouple letter composition (`notifications-worker`, atomic with `recipient` and `handled_events`) from SMTP transport (`notifications-mailer` over `lettre` under PostgreSQL advisory lock), sending per order in recording order with deterministic `Message-ID` headers and exponential backoff on transient SMTP errors.

# Consequences

- Timeouts never trigger blind duplicate payment charges or duplicate refund payouts.
- Mail server outages never block event consumption in `notifications-worker`.
- Development simulators (`payment-provider-sim` and Mailpit) exercise the exact production wire protocols.
