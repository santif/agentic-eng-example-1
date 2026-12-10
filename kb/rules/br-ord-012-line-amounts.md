---
type: Business Rule
title: "BR-ORD-012 Line amounts"
description: "Line amounts are whole cents summing to the merchandise total via largest-remainder allocation."
tags: [ordering, pricing]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:10:00-03:00" }
verified:
  - { by: "process:specctl-attester", at: "2026-12-10T20:44:12Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:05:40Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:11:30Z" }
x-spec-id: BR-ORD-012
x-spec-rule-kind: definitional
x-spec-rule-scope: derivation
---

# Statement

For a given set of line quantities, each [order line](../concepts/order-line.md)'s whole-cent [line amount](../concepts/line-amount.md) is the floor of its [exact line amount](../concepts/line-amount.md#exact-line-amount) in whole cents plus `1` cent for the `k` lines ranking highest by fractional remainder, where `k` equals `merchandise total - sum(floor(exact line amounts))`. Equal remainders break ties by earlier ordinal position in the order.

# Examples

| Exact line amounts (cents) | Merchandise total | Allocated line amounts |
| :---- | :---- | :---- |
| `100.5, 100.5, 1,780` | `19.81` | `1.01, 1.00, 17.80` |
| `108.54, 0, 1,780` | `18.89` | `1.09, 0.00, 17.80` |
| `33.4, 33.4, 33.4` | `1.00` | `0.34, 0.33, 0.33` |

# Consequences

- The sum of allocated line amounts equals the [merchandise total](../concepts/merchandise-total.md).
- Every line with an exact line amount of `0` cents has remainder `0` and receives an allocated line amount of `0.00`.

# Applies in

[UC-001](../use-cases/uc-001-place-an-order.md) · [ORD-R004](../reactions/ordering.md#ord-r004-finalize-order-total)
