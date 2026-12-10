---
type: Business Rule
title: "BR-ORD-006 Requested piece count"
description: "Requested piece count for a unit product ranges from 1 to 50 pieces."
tags: [ordering, order-content]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:10:00-03:00" }
verified:
  - { by: "process:specctl-attester", at: "2026-12-10T20:44:12Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:05:40Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:11:30Z" }
x-spec-id: BR-ORD-006
x-spec-rule-kind: behavioral
x-spec-rule-scope: value
---

# Statement

Every requested [piece count](../concepts/quantity.md#piece-count) must be an integer of at least `1` and at most `50`.

# Explanation

Matching a line's measure kind against its product's [selling method](../concepts/product.md#selling-method) is governed separately by [BR-ORD-026](br-ord-026-quantity-measure-match.md).

# Examples

| Input piece count | Verdict |
| :---- | :---- |
| `1 piece`, `2 pieces`, `50 pieces` | allowed |
| `0 pieces` | refused (below `1`-piece minimum) |
| `51 pieces` | refused (above `50`-piece maximum) |

# Enforcement

[Ordering](../contexts/ordering.md) refuses an order request carrying a requested piece count below `1` or above `50`, naming the affected line.

# Applies in

[UC-001](../use-cases/uc-001-place-an-order.md)
