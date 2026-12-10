---
type: Business Rule
title: "BR-ORD-008 Placement before cut-off"
description: "Order placement occurs strictly earlier than the order's cut-off."
tags: [ordering, delivery-date, time]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:10:00-03:00" }
verified:
  - { by: "process:specctl-attester", at: "2026-12-10T20:44:12Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:05:40Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:11:30Z" }
x-spec-id: BR-ORD-008
x-spec-rule-kind: behavioral
x-spec-rule-scope: transition
---

# Statement

An [order](../concepts/order.md) may be placed only when current [Shop time](../concepts/order-cut-off.md#shop-time) is strictly earlier than its [order cut-off](../concepts/order-cut-off.md) (`now < order cut-off`).

# Explanation

The earliest selectable delivery date is the next calendar day when current Shop time precedes `20:00`, and two days ahead from `20:00` onwards.

# Examples

| Current Shop time | Delivery date | Verdict |
| :---- | :---- | :---- |
| Tuesday 3 March 2026, `19:59` | Wednesday 4 March 2026 | allowed |
| Tuesday 3 March 2026, `20:00` | Wednesday 4 March 2026 | refused (cut-off reached) |
| Tuesday 3 March 2026, `10:00` | Tuesday 3 March 2026 | refused (cut-off passed) |
| Tuesday 3 March 2026, `20:30` | Thursday 5 March 2026 | allowed |

# Enforcement

[Ordering](../contexts/ordering.md) refuses any order request whose derived cut-off is equal to or earlier than current Shop time.

# Applies in

[UC-001](../use-cases/uc-001-place-an-order.md)
