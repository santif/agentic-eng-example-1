---
type: Business Rule
title: "BR-ORD-003 One line per product"
description: "Each product appears on at most one line within an order."
tags: [ordering, order-content]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:10:00-03:00" }
verified:
  - { by: "process:specctl-attester", at: "2026-12-10T20:44:12Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:05:40Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:11:30Z" }
x-spec-id: BR-ORD-003
x-spec-rule-kind: behavioral
x-spec-rule-scope: structure
---

# Statement

Within one [order](../concepts/order.md), every [order line](../concepts/order-line.md) must reference a distinct [product code](../concepts/product-code.md).

# Explanation

Uniqueness of product code per order enables [shipment lines](../concepts/shipment-line.md), [picking results](../concepts/picking-result.md), and line [refunds](../concepts/refund.md) to address each line directly by its product code.

# Examples

| Requested product codes | Verdict |
| :---- | :---- |
| `PEAR-CONF`, `APPL-GALA`, `OIL-OLIV-1L` | allowed |
| `PEAR-CONF`, `PEAR-CONF` | refused (duplicate product code) |

# Enforcement

[Ordering](../contexts/ordering.md) evaluates each submitted line individually and refuses any order request containing repeated product codes, reporting every repeated product code.

# Applies in

[UC-001](../use-cases/uc-001-place-an-order.md)
