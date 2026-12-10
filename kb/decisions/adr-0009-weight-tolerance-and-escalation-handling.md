---
type: Architecture Decision
title: "ADR-0009 Weight tolerance computation, pre-opening payment refusal, and escalations"
description: "Compute the 10% upper weight limit locally in Ordering and Shipping, expose retryable 404 payment-pending directly, and record rule-refused reaction escalations once per case."
tags: [ordering, billing, shipping, decision, picking, payment]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:10:00-03:00" }
x-spec-id: ADR-0009
---

# Context

Three boundary policies need explicit operational resolution: how [BR-SHP-003](../rules/br-shp-003-weight-tolerance.md) is shared between Ordering and Shipping, how [UC-002](../use-cases/uc-002-pay-for-an-order.md) reports payment attempts arriving before Billing processes `Order Placed`, and how rule-refused reactions ([BR-BIL-005](../rules/br-bil-005-capture-within-authorization.md), [BR-BIL-007](../rules/br-bil-007-refund-limit.md), post-handover cancellations in [SHP-R002](../reactions/shipping.md#shp-r002-cancel-shipment-before-handover)) are surfaced operationally.

# Decision

1. **Local weight tolerance derivation:** Compute the deterministic `10%` upper weight limit locally in both Ordering (for [maximum total](../concepts/order-total.md#maximum-total)) and Shipping (for [UC-005](../use-cases/uc-005-view-the-picking-list.md) and [UC-006](../use-cases/uc-006-pick-a-shipment.md)), keeping `Order Confirmed` minimal and free of derived fields.
2. **Direct retryable refusal:** Return `404 {"refusal":"payment-pending"}` directly from [UC-002](../use-cases/uc-002-pay-for-an-order.md) without recording the request identifier in the idempotence journal so the caller may safely retry with the same `Idempotency-Key`.
3. **Persistent escalation table + warning log:** Record each rule-refused escalation once per case inside the owning context's `escalations` table in the reaction transaction and emit a structured `WARN` log entry.

# Consequences

- Event contracts carry only primary facts, never redundant derived bounds.
- Clients observe explicit retryable status when racing against asynchronous payment opening.
- Staff operations have an auditable, deduplicated SQL record of every escalation case.
