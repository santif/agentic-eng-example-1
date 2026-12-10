---
type: Business Rule
title: "BR-SHP-003 Weight tolerance"
description: "Weight tolerance is 10% of the requested weight."
tags: [shipping, ordering, picking, pricing]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:10:00-03:00" }
verified:
  - { by: "process:specctl-attester", at: "2026-12-10T20:44:12Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:05:40Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:11:30Z" }
x-spec-id: BR-SHP-003
x-spec-rule-kind: definitional
x-spec-rule-scope: derivation
---

# Statement

The [weight tolerance](../concepts/weight-tolerance.md) of a line for a [weighed product](../concepts/weighed-product.md) is `10%` of its [requested quantity](../concepts/order-line.md#requested-quantity) in grams (`requested weight / 10`).

# Explanation

Because every valid requested weight is a multiple of `50 g` ([BR-ORD-005](br-ord-005-requested-weight.md)), weight tolerance is always an exact multiple of `5 g`. [Ordering](../contexts/ordering.md) applies this rule to compute [maximum total](../concepts/order-total.md#maximum-total) ([BR-ORD-015](br-ord-015-maximum-total.md)), and [Shipping](../contexts/shipping.md) applies it to bound picked weights ([BR-SHP-004](br-shp-004-picked-weight.md)).

# Examples

| Requested weight | Weight tolerance | Upper weight limit |
| :---- | :---- | :---- |
| `50 g` | `5 g` | `55 g` |
| `500 g` | `50 g` | `550 g` |
| `10,000 g` | `1,000 g` | `11,000 g` |

# Applies in

[UC-001](../use-cases/uc-001-place-an-order.md) · [UC-005](../use-cases/uc-005-view-the-picking-list.md) · [UC-006](../use-cases/uc-006-pick-a-shipment.md)
