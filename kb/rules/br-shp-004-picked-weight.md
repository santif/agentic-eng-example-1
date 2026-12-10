---
type: Business Rule
title: "BR-SHP-004 Picked weight"
description: "Picked weight ranges from 0 g up to requested weight plus weight tolerance."
tags: [shipping, picking]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:10:00-03:00" }
verified:
  - { by: "process:specctl-attester", at: "2026-12-10T20:44:12Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:05:40Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:11:30Z" }
x-spec-id: BR-SHP-004
x-spec-rule-kind: behavioral
x-spec-rule-scope: structure
---

# Statement

The [picked quantity](../concepts/shipment-line.md#picked-quantity) of a [shipment line](../concepts/shipment-line.md) for a [weighed product](../concepts/weighed-product.md) must be a [weight](../concepts/quantity.md#weight) in whole grams satisfying `0 g <= picked weight <= requested weight + weight tolerance`.

# Explanation

Any whole-gram value within the interval is valid (`50 g` increments apply exclusively to requested weights). A picked weight of `0 g` records stock depletion.

# Examples

Requested `500 g` (upper weight limit `550 g`):

| Picked weight | Verdict |
| :---- | :---- |
| `0 g`, `430 g`, `500 g`, `540 g`, `550 g` | allowed |
| `551 g` | refused (exceeds `550 g` upper weight limit) |
| `2 pieces` | refused (weighed line requires grams) |

# Enforcement

[Shipping](../contexts/shipping.md) refuses a picking result containing a weight below `0 g`, a weight above the upper weight limit, or a piece count on a weighed line, naming the line and its upper weight limit.

# Applies in

[UC-006](../use-cases/uc-006-pick-a-shipment.md)
