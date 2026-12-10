---
type: Business Rule
title: "BR-ORD-018 Customer cancellation"
description: "Customer cancellation is permitted strictly prior to the order cut-off."
tags: [ordering, lifecycle, time]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:10:00-03:00" }
verified:
  - { by: "process:specctl-attester", at: "2026-12-10T20:44:12Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:05:40Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:11:30Z" }
x-spec-id: BR-ORD-018
x-spec-rule-kind: behavioral
x-spec-rule-scope: transition
---

# Statement

A [customer](../concepts/customer.md) may cancel an [order](../concepts/order.md) in stage `awaiting payment` or `confirmed` only when current [Shop time](../concepts/order-cut-off.md#shop-time) is strictly earlier than its [order cut-off](../concepts/order-cut-off.md) (`now < order cut-off`).

# Examples

| Order stage and cut-off | Request time | Verdict |
| :---- | :---- | :---- |
| `confirmed`, cut-off Tuesday `20:00` | Tuesday `19:59` | cancelled (`customer request`) |
| `confirmed`, cut-off Tuesday `20:00` | Tuesday `20:00` | refused |
| `awaiting payment`, cut-off Tuesday `20:00` | Monday `09:00` | cancelled (`customer request`) |

# Enforcement

[Ordering](../contexts/ordering.md) refuses cancellation requests at or after the cut-off while preserving existing order state.

# Applies in

[UC-003](../use-cases/uc-003-cancel-an-order.md)
