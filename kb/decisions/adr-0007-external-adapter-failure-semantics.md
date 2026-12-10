---
type: Architecture Decision
title: "ADR-0007 External adapter failure semantics for payment provider and mail"
description: "Model payment provider calls around permanent instruction IDs with four-way outcomes and isolate SMTP delivery into a durable per-order queue with deterministic Message-ID deduplication."
tags: [billing, notifications, decision, payment, notification]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:10:00-03:00" }
x-spec-id: ADR-0007
---

# Context

External counterparties ([payment provider](../concepts/payment-provider.md) and SMTP mail servers) fail independently of internal services ([FR-GEN-010](../requirements/general.md#contexts-and-announcements)), and [BR-BIL-008](../rules/br-bil-008-single-charge-and-refund-execution.md) strictly prohibits duplicate charges or duplicate payouts when responses time out.

# Decision

1. **Payment provider:** Execute every `authorize`, `capture`, `release`, and `pay-out` instruction under a permanent deterministic identifier (`ATT-<order>-<n>`, `CAP-<order>`, `REL-<order>`, `<refund-ref>`) classifying replies into four outcomes (`Accepted`, `Declined(reason)`, `Unknown`, `Unavailable`). Any `Unknown` instruction persists in Billing and is reconciled asynchronously via `GET /instructions/{id}` by `billing-scheduler` before any retry.
2. **E-mail delivery:** Decouple letter composition (`notifications-worker`, atomic with `recipient` and `handled_events`) from SMTP transport (`notifications-mailer` over `lettre` under PostgreSQL advisory lock), sending per order in recording order with deterministic `Message-ID` headers and exponential backoff on transient SMTP errors.

# Consequences

- Timeouts never trigger blind duplicate payment charges or duplicate refund payouts.
- Mail server outages never block event consumption in `notifications-worker`.
- Development simulators (`payment-provider-sim` and Mailpit) exercise the exact production wire protocols.
