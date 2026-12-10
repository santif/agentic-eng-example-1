---
type: Business Rule
title: "BR-ORD-010 Exact line amount"
description: "Exact line amount is the exact rational product of agreed price and quantity."
tags: [ordering, pricing]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:10:00-03:00" }
verified:
  - { by: "process:specctl-attester", at: "2026-12-10T20:44:12Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:05:40Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:11:30Z" }
x-spec-id: BR-ORD-010
x-spec-rule-kind: definitional
x-spec-rule-scope: derivation
---

# Statement

The [exact line amount](../concepts/line-amount.md#exact-line-amount) of an [order line](../concepts/order-line.md) for a given [quantity](../concepts/quantity.md) is computed in exact rational cents:

- For a [weighed product](../concepts/weighed-product.md): `(agreed price in cents * weight in grams) / 1,000`.
- For a [unit product](../concepts/unit-product.md): `agreed price in cents * piece count`.

Full rational precision is retained prior to total rounding ([BR-ORD-011](br-ord-011-merchandise-total.md)).

# Examples

| Agreed price | Quantity | Exact line amount |
| :---- | :---- | :---- |
| `2.01` per kg (201 cents) | `500 g` | `100.5` cents |
| `2.01` per kg (201 cents) | `540 g` | `108.54` cents |
| `2.01` per kg (201 cents) | `0 g` | `0` cents |
| `8.90` per piece (890 cents) | `2 pieces` | `1,780` cents |

# Applies in

[UC-001](../use-cases/uc-001-place-an-order.md) · [ORD-R004](../reactions/ordering.md#ord-r004-finalize-order-total)
