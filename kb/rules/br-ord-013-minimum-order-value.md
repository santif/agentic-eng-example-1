---
type: Business Rule
title: "BR-ORD-013 Minimum order value"
description: "Placement requires an estimated merchandise total of at least 15.00."
tags: [ordering, pricing]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:10:00-03:00" }
verified:
  - { by: "process:specctl-attester", at: "2026-12-10T20:44:12Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:05:40Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:11:30Z" }
x-spec-id: BR-ORD-013
x-spec-rule-kind: behavioral
x-spec-rule-scope: transition
---

# Statement

An [order](../concepts/order.md) may enter stage `awaiting payment` at placement only when its [estimated merchandise total](../concepts/merchandise-total.md#estimated-merchandise-total) is at least `15.00` (1,500 cents).

# Explanation

Minimum value is a placement transition guard evaluated exclusively in [UC-001](../use-cases/uc-001-place-an-order.md). An order whose [final merchandise total](../concepts/merchandise-total.md#final-merchandise-total) falls below `15.00` due to stock depletion during picking proceeds to fulfillment.

# Examples

| Estimated merchandise total | Verdict |
| :---- | :---- |
| `15.00` | allowed |
| `14.99` | refused |

# Enforcement

[Ordering](../contexts/ordering.md) refuses placement, returning the computed estimated merchandise total and the `15.00` threshold.

# Applies in

[UC-001](../use-cases/uc-001-place-an-order.md)
