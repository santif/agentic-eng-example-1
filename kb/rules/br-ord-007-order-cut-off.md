---
type: Business Rule
title: "BR-ORD-007 Order cut-off"
description: "Order cut-off is 20:00 Shop time on the calendar day preceding the delivery date."
tags: [ordering, delivery-date, time]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:10:00-03:00" }
verified:
  - { by: "process:specctl-attester", at: "2026-12-10T20:44:12Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:05:40Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:11:30Z" }
x-spec-id: BR-ORD-007
x-spec-rule-kind: definitional
x-spec-rule-scope: derivation
---

# Statement

The [order cut-off](../concepts/order-cut-off.md) of an [order](../concepts/order.md) is `20:00` in [Shop time](../concepts/order-cut-off.md#shop-time) on the calendar day immediately preceding its [delivery date](../concepts/delivery-date.md).

# Explanation

[Ordering](../contexts/ordering.md) derives this timestamp once at placement and transmits it on [Order Placed](../events/ordering.md#order-placed) and [Order Confirmed](../events/ordering.md#order-confirmed). [Billing](../contexts/billing.md) and [Shipping](../contexts/shipping.md) enforce the received timestamp directly.

# Examples

| Delivery date | Order cut-off (Shop time) |
| :---- | :---- |
| Wednesday 4 March 2026 | Tuesday 3 March 2026, `20:00` |
| Monday 9 March 2026 | Sunday 8 March 2026, `20:00` |

# Applies in

[UC-001](../use-cases/uc-001-place-an-order.md)
