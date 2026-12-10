---
type: Business Rule
title: "BR-ORD-005 Requested weight"
description: "Requested weight for a weighed product ranges from 50 g to 10,000 g in 50 g increments."
tags: [ordering, order-content]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:10:00-03:00" }
verified:
  - { by: "process:specctl-attester", at: "2026-12-10T20:44:12Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:05:40Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:11:30Z" }
x-spec-id: BR-ORD-005
x-spec-rule-kind: behavioral
x-spec-rule-scope: value
---

# Statement

Every requested [weight](../concepts/quantity.md#weight) must be an integer mass in whole grams that is at least `50 g`, at most `10,000 g`, and an exact multiple of `50 g`.

# Explanation

Matching a line's measure kind against its product's [selling method](../concepts/product.md#selling-method) is governed separately by [BR-ORD-026](br-ord-026-quantity-measure-match.md).

# Examples

| Input weight | Verdict |
| :---- | :---- |
| `50 g`, `500 g`, `10,000 g` | allowed |
| `0 g`, `25 g` | refused (below `50 g` minimum) |
| `520 g` | refused (increment requires a multiple of `50 g`) |
| `10,050 g` | refused (above `10,000 g` maximum) |

# Consequences

Every valid requested weight yields an exact integer [weight tolerance](../concepts/weight-tolerance.md) in multiples of `5 g` under [BR-SHP-003](br-shp-003-weight-tolerance.md).

# Enforcement

[Ordering](../contexts/ordering.md) refuses an order request carrying a requested weight below `50 g`, above `10,000 g`, or deviating from `50 g` increments, naming the affected line.

# Applies in

[UC-001](../use-cases/uc-001-place-an-order.md)
