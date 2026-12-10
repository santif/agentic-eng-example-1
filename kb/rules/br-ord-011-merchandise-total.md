---
type: Business Rule
title: "BR-ORD-011 Merchandise total"
description: "Merchandise total is the sum of exact line amounts rounded half-up to whole cents."
tags: [ordering, pricing]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:10:00-03:00" }
verified:
  - { by: "process:specctl-attester", at: "2026-12-10T20:44:12Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:05:40Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:11:30Z" }
x-spec-id: BR-ORD-011
x-spec-rule-kind: definitional
x-spec-rule-scope: derivation
---

# Statement

The [merchandise total](../concepts/merchandise-total.md) of an [order](../concepts/order.md) for a given set of line [quantities](../concepts/quantity.md) is the sum of all [exact line amounts](../concepts/line-amount.md#exact-line-amount) rounded to whole cents using half-up rounding (`floor(exact sum + 1/2)` in cents).

# Explanation

Summing exact rational line amounts prior to a single rounding step yields `201` cents (`2.01`) for two lines of `100.5` cents.

# Examples

| Exact line amounts (cents) | Exact rational sum (cents) | Merchandise total |
| :---- | :---- | :---- |
| `100.5, 100.5, 1,780` | `1,981` | `19.81` |
| `110.55, 110.55, 1,780` | `2,001.1` | `20.01` |
| `108.54, 0, 1,780` | `1,888.54` | `18.89` |
| `100.5` | `100.5` | `1.01` |
| `0.001` | `0.001` | `0.00` |

# Consequences

The merchandise total is order-preserving with respect to every line quantity: whenever `quantity_A <= quantity_B` on every line, `merchandise total(A) <= merchandise total(B)`.

# Applies in

[UC-001](../use-cases/uc-001-place-an-order.md) · [ORD-R004](../reactions/ordering.md#ord-r004-finalize-order-total)
