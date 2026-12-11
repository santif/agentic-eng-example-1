---
type: Architecture Decision
title: "ADR-0008 Tracking view, catalogue placement, and unpaid payment lapse sweep"
description: "Host the product catalogue and consolidated customer tracking view inside Ordering, and execute UC-004 unpaid payment lapses via a periodic leader-elected sweep in Billing."
tags: [ordering, billing, decision, catalogue, lifecycle, time]
status: draft
generated: { by: "antigravity/gemini-4-carbon", at: "2026-12-11T13:40:00Z" }
x-spec-id: ADR-0008
---

# Context

Three structural placement questions affect bounded context cohesion: where to host catalogue administration ([UC-011](../use-cases/uc-011-add-a-product.md) to [UC-013](../use-cases/uc-013-change-product-offer-status.md)), where to maintain the customer order tracking view ([UC-010](../use-cases/uc-010-track-an-order.md)), and how to trigger time-based payment lapsing ([UC-004](../use-cases/uc-004-lapse-an-unpaid-payment.md)).

# Decision

1. **Catalogue inside Ordering:** Keep `product` as an aggregate root inside [Ordering](../contexts/ordering.md) because orders snapshot catalogue prices synchronously at placement ([BR-ORD-004](../rules/br-ord-004-products-on-offer.md), [BR-ORD-009](../rules/br-ord-009-agreed-price.md)) and no other context mutates or queries the catalogue.
2. **Customer tracking view inside Ordering:** Store the consolidated tracking fields and chronological `order_history` alongside `orders` in Ordering, updating them atomically inside each reaction (`ORD-R001` through `ORD-R009`).
3. **Periodic lapse sweep in Billing:** Run `billing-scheduler` under a PostgreSQL advisory lock sweeping overdue open payments and unsettled provider instructions on a configurable interval (`SCHEDULER_INTERVAL_MS`, default `500` ms; `250` ms in Compose), with each payment committed independently under optimistic concurrency.

# Consequences

- Order placement reads current product prices locally with zero cross-context synchronous calls.
- Customer tracking views remain strongly consistent with Ordering's own stage transitions and chronological history ([FR-GEN-012](../requirements/general.md#history-and-time)).
- Multiple `billing-scheduler` replicas provide hot standby failover without duplicate lapse commits.
