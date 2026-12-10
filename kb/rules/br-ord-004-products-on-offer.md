---
type: Business Rule
title: "BR-ORD-004 Products on offer"
description: "Order lines at placement reference exclusively products currently in status on offer."
tags: [ordering, order-content, catalogue]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:10:00-03:00" }
verified:
  - { by: "process:specctl-attester", at: "2026-12-10T20:44:12Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:05:40Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:11:30Z" }
x-spec-id: BR-ORD-004
x-spec-rule-kind: behavioral
x-spec-rule-scope: context-wide
---

# Statement

An [order line](../concepts/order-line.md) may be accepted at order placement only when its [product](../concepts/product.md) exists in the catalogue with [offer status](../concepts/product.md#offer-status) `on offer` at the instant of placement.

# Explanation

Later withdrawal of a product applies exclusively to future orders; placed orders retain their lines, and a picker records `0` when stock is depleted.

# Examples

| Catalogue status at placement | Verdict |
| :---- | :---- |
| `PEAR-CONF` in status `on offer` | allowed |
| `PEAR-CONF` in status `withdrawn` | refused |
| `FIG-FRESH` (code distinct from every registered catalogue product) | refused |

# Enforcement

[Ordering](../contexts/ordering.md) accepts exclusively order lines whose [product code](../concepts/product-code.md) matches a catalogue product in status `on offer`, refusing every other product code by name.

# Applies in

[UC-001](../use-cases/uc-001-place-an-order.md)
