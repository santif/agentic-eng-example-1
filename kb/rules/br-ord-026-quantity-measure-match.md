---
type: Business Rule
title: "BR-ORD-026 Quantity measure match"
description: "Every order line's requested quantity uses weight in grams for a weighed product and piece count for a unit product."
tags: [ordering, order-content]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:10:00-03:00" }
verified:
  - { by: "process:specctl-attester", at: "2026-12-10T20:44:12Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:05:40Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:11:30Z" }
x-spec-id: BR-ORD-026
x-spec-rule-kind: behavioral
x-spec-rule-scope: structure
---

# Statement

Every [order line](../concepts/order-line.md) must carry a [requested quantity](../concepts/order-line.md#requested-quantity) whose measure kind matches its [product](../concepts/product.md)'s [selling method](../concepts/product.md#selling-method): [weight](../concepts/quantity.md#weight) in whole grams for a [weighed product](../concepts/weighed-product.md), and [piece count](../concepts/quantity.md#piece-count) for a [unit product](../concepts/unit-product.md).

# Examples

| Product selling method | Requested quantity | Verdict |
| :---- | :---- | :---- |
| `weighed product` (`PEAR-CONF`) | `500 g` | allowed |
| `weighed product` (`PEAR-CONF`) | `3 pieces` | refused (weighed product requires weight in grams) |
| `unit product` (`OIL-OLIV-1L`) | `2 pieces` | allowed |
| `unit product` (`OIL-OLIV-1L`) | `500 g` | refused (unit product requires piece count) |

# Enforcement

[Ordering](../contexts/ordering.md) refuses any order line whose submitted measure kind conflicts with the product's selling method, naming the affected line.

# Applies in

[UC-001](../use-cases/uc-001-place-an-order.md)
