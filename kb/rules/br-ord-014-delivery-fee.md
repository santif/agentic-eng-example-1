---
type: Business Rule
title: "BR-ORD-014 Delivery fee"
description: "Delivery fee is 4.90 below 40.00 estimated merchandise total and 0.00 from 40.00 upwards, fixed at placement."
tags: [ordering, pricing]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:10:00-03:00" }
verified:
  - { by: "process:specctl-attester", at: "2026-12-10T20:44:12Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:05:40Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:11:30Z" }
x-spec-id: BR-ORD-014
x-spec-rule-kind: definitional
x-spec-rule-scope: derivation
---

# Statement

The [delivery fee](../concepts/delivery-fee.md) of an [order](../concepts/order.md) is `4.90` (490 cents) when its [estimated merchandise total](../concepts/merchandise-total.md#estimated-merchandise-total) is strictly below `40.00`, and `0.00` (0 cents) when its estimated merchandise total is at least `40.00`.

# Explanation

The delivery fee locks at placement and stays identical at finalization across all weight variations and stock depletions observed during picking.

# Examples

| Estimated merchandise total | Delivery fee |
| :---- | :---- |
| `19.81` | `4.90` |
| `39.99` | `4.90` |
| `40.00` | `0.00` |

# Applies in

[UC-001](../use-cases/uc-001-place-an-order.md)
