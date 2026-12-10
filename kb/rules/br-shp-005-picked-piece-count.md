---
type: Business Rule
title: "BR-SHP-005 Picked piece count"
description: "Picked piece count ranges from 0 up to requested piece count."
tags: [shipping, picking]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:10:00-03:00" }
verified:
  - { by: "process:specctl-attester", at: "2026-12-10T20:44:12Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:05:40Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:11:30Z" }
x-spec-id: BR-SHP-005
x-spec-rule-kind: behavioral
x-spec-rule-scope: structure
---

# Statement

The [picked quantity](../concepts/shipment-line.md#picked-quantity) of a [shipment line](../concepts/shipment-line.md) for a [unit product](../concepts/unit-product.md) must be a [piece count](../concepts/quantity.md#piece-count) satisfying `0 <= picked piece count <= requested piece count`.

# Examples

Requested `2 pieces`:

| Picked quantity | Verdict |
| :---- | :---- |
| `0 pieces`, `1 piece`, `2 pieces` | allowed |
| `3 pieces` | refused (exceeds requested `2 pieces`) |
| `500 g` | refused (unit line requires pieces) |

# Enforcement

[Shipping](../contexts/shipping.md) refuses a picking result containing a count below `0`, a count above the requested piece count, or a gram weight on a unit line, naming the line.

# Applies in

[UC-006](../use-cases/uc-006-pick-a-shipment.md)
