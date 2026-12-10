---
type: Business Rule
title: "BR-SHP-002 Picking after cut-off"
description: "Picking applies exclusively to awaiting-picking shipments at or after the order cut-off."
tags: [shipping, picking, time]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:10:00-03:00" }
verified:
  - { by: "process:specctl-attester", at: "2026-12-10T20:44:12Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:05:40Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:11:30Z" }
x-spec-id: BR-SHP-002
x-spec-rule-kind: behavioral
x-spec-rule-scope: transition
---

# Statement

A [shipment](../concepts/shipment.md) may be listed for picking and picked only when its stage is `awaiting picking` and current [Shop time](../concepts/order-cut-off.md#shop-time) is equal to or later than its [order cut-off](../concepts/order-cut-off.md) (`now >= order cut-off`).

# Explanation

Alignment at `20:00` Shop time with [BR-ORD-018](br-ord-018-customer-cancellation.md) separates the customer cancellation window (`now < cut-off`) from physical picking (`now >= cut-off`).

# Examples

Order cut-off Tuesday `20:00`:

| Shipment stage | Current Shop time vs cut-off | Verdict |
| :---- | :---- | :---- |
| `awaiting picking` | Tuesday `19:59` (`< Tuesday 20:00`) | refused (prior to cut-off) |
| `awaiting picking` | Tuesday `20:00` (`>= Tuesday 20:00`) | allowed |
| `cancelled` | Wednesday `07:40` (`>= Tuesday 20:00`) | refused (stage is `cancelled`) |

# Enforcement

[Shipping](../contexts/shipping.md) includes solely awaiting-picking post-cut-off shipments in [UC-005](../use-cases/uc-005-view-the-picking-list.md) and refuses early picking submissions or submissions targeting shipments in stages distinct from `awaiting picking` in [UC-006](../use-cases/uc-006-pick-a-shipment.md).

# Applies in

[UC-005](../use-cases/uc-005-view-the-picking-list.md) · [UC-006](../use-cases/uc-006-pick-a-shipment.md)
