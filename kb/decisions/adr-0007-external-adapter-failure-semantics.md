---
type: Architecture Decision
title: "ADR-0007 External adapter failure semantics for payment provider and mail"
description: "Model payment provider calls around permanent instruction IDs with four-way outcomes and isolate SMTP delivery into a durable per-order queue with deterministic Message-ID deduplication."
tags: [billing, notifications, decision, payment, notification]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:30:00-03:00" }
x-spec-id: ADR-0007
---

# Context

External counterparties ([payment provider](../concepts/payment-provider.md) and SMTP mail servers) fail independently of internal services ([FR-GEN-010](../requirements/general.md#contexts-and-announcements)), and [BR-BIL-008](../rules/br-bil-008-single-charge-and-refund-execution.md) strictly prohibits duplicate charges or duplicate payouts when responses time out.

# Decision

1. **Payment provider:** Execute every `authorize`, `capture`, `void`, and `pay-out` instruction under a permanent deterministic identifier (`ATT-<order>-<n>`, `CAP-<order>`, `VOID-<order>`, `<refund-ref>`) following the normative contract in `contracts/external/payment-provider.openapi.yaml`, classifying replies into four outcomes (`Accepted`, `Declined(reason)`, `Unknown`, `Unavailable`). Any `Unknown` or `Unavailable` instruction persists in Billing as unsettled and is reconciled asynchronously via `GET /instructions/{id}` by `billing-scheduler`. If inquiry returns `404 instruction-unknown` (the provider never received the instruction):
   - For `capture`, `void`, and `pay-out`, `billing-scheduler` re-issues `PUT /instructions/{id}` under the exact same permanent identifier until settled.
   - For `authorize` (`ATT-<order>-<n>`), `billing-scheduler` re-issues `PUT /instructions/{id}` if `now < order cut-off` and no cancellation is pending; otherwise (cut-off reached or cancellation pending) it settles the attempt as `declined` with reason `"provider unavailable"` and executes the owning settlement transition ([UC-004](../use-cases/uc-004-lapse-an-unpaid-payment.md) or [BIL-R002](../reactions/billing.md#bil-r002-handle-order-cancellation)) so no attempt stays indefinitely in `awaiting reply`.
2. **E-mail delivery:** Decouple letter composition (`notifications-worker`, atomic with `recipient` and `handled_events`) from SMTP transport (`notifications-mailer` over `lettre` under PostgreSQL advisory lock), sending per order in recording order with deterministic `Message-ID` headers and exponential backoff on transient SMTP errors.

# Consequences

- Timeouts never trigger blind duplicate payment charges or duplicate refund payouts.
- Mail server outages never block event consumption in `notifications-worker`.
- Development simulators (`payment-provider-sim` and Mailpit) exercise the exact production wire protocols.
