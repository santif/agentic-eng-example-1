---
type: Business Rule
title: "BR-ORD-009 Agreed price"
description: "An order line's agreed price equals the product price in effect at order placement."
tags: [ordering, pricing]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:10:00-03:00" }
verified:
  - { by: "process:specctl-attester", at: "2026-12-10T20:44:12Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:05:40Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:11:30Z" }
x-spec-id: BR-ORD-009
x-spec-rule-kind: definitional
x-spec-rule-scope: derivation
---

# Statement

The [agreed price](../concepts/order-line.md#agreed-price) of an [order line](../concepts/order-line.md) is the [product price](../concepts/product-price.md) in effect for its [product](../concepts/product.md) at the instant the [order](../concepts/order.md) is placed.

# Explanation

Subsequent updates to the catalogue price in [UC-012](../use-cases/uc-012-set-a-product-price.md) apply to future orders exclusively. All monetary calculations for an order—estimated, maximum, and final—use its locked agreed prices.

# Examples

| Price at placement | Later catalogue price | Agreed price applied at finalization |
| :---- | :---- | :---- |
| `2.01` per kg | `2.49` per kg | `2.01` per kg |
| `2.01` per kg | `1.50` per kg | `2.01` per kg |

# Applies in

[UC-001](../use-cases/uc-001-place-an-order.md) · [ORD-R004](../reactions/ordering.md#ord-r004-finalize-order-total)
