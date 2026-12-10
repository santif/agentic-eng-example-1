---
type: Business Rule
title: "BR-ORD-017 Confirmation"
description: "An awaiting-payment order transitions to confirmed upon payment authorization."
tags: [ordering, lifecycle]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:10:00-03:00" }
verified:
  - { by: "process:specctl-attester", at: "2026-12-10T20:44:12Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:05:40Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:11:30Z" }
x-spec-id: BR-ORD-017
x-spec-rule-kind: behavioral
x-spec-rule-scope: cross-context
---

# Statement

An [order](../concepts/order.md) in stage `awaiting payment` must transition to stage `confirmed` upon receiving [Payment Authorized](../events/billing.md#payment-authorized).

# Explanation

When an order already stands in stage `cancelled` upon arrival of `Payment Authorized`, the order stays `cancelled` while [Billing](../contexts/billing.md) voids the authorization under [BR-BIL-006](br-bil-006-payment-of-a-cancelled-order.md).

# Examples

| Order stage when `Payment Authorized` arrives | Resulting stage | Output event |
| :---- | :---- | :---- |
| `awaiting payment` | `confirmed` | `Order Confirmed` |
| `cancelled` | `cancelled` | — |

# Applies in

[ORD-R001](../reactions/ordering.md#ord-r001-confirm-order)
