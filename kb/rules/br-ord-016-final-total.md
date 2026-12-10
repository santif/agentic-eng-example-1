---
type: Business Rule
title: "BR-ORD-016 Final total"
description: "Final total is the final merchandise total (at picked quantities and agreed prices) plus delivery fee."
tags: [ordering, pricing]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:10:00-03:00" }
verified:
  - { by: "process:specctl-attester", at: "2026-12-10T20:44:12Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:05:40Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:11:30Z" }
x-spec-id: BR-ORD-016
x-spec-rule-kind: definitional
x-spec-rule-scope: derivation
---

# Statement

The [final total](../concepts/order-total.md#final-total) of an [order](../concepts/order.md) is its [final merchandise total](../concepts/merchandise-total.md#final-merchandise-total) plus its [delivery fee](../concepts/delivery-fee.md), where final merchandise total applies [BR-ORD-011](br-ord-011-merchandise-total.md) to the [picked quantities](../concepts/shipment-line.md#picked-quantity) of its [shipment](../concepts/shipment.md) at locked [agreed prices](../concepts/order-line.md#agreed-price).

# Examples

| Picked lines and delivery fee | Final merchandise total | Final total |
| :---- | :---- | :---- |
| `540 g` and `0 g` at `2.01`/kg + `2` pieces at `8.90`; delivery fee `4.90` | `18.89` (`1,888.54` cents rounded) | `23.79` |
| `1 g` at `0.01`/kg + `0` pieces at `40.00`; delivery fee `0.00` | `0.00` (`0.001` cents rounded) | `0.00` |

# Consequences

Every valid picking result ([BR-SHP-004](br-shp-004-picked-weight.md), [BR-SHP-005](br-shp-005-picked-piece-count.md)) keeps every weighed line at or below its upper weight limit and every unit line at or below its requested piece count. Because [BR-ORD-011](br-ord-011-merchandise-total.md) preserves order across equal or higher quantities and [BR-ORD-014](br-ord-014-delivery-fee.md) fixes the delivery fee at placement, `final total <= maximum total` holds in every valid picking outcome.

# Applies in

[ORD-R004](../reactions/ordering.md#ord-r004-finalize-order-total)
