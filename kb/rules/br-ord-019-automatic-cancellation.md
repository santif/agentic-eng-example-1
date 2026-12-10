---
type: Business Rule
title: "BR-ORD-019 Automatic cancellation"
description: "An order transitions to cancelled upon payment lapse or unfulfillable shipment."
tags: [ordering, lifecycle]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:10:00-03:00" }
verified:
  - { by: "process:specctl-attester", at: "2026-12-10T20:44:12Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:05:40Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:11:30Z" }
x-spec-id: BR-ORD-019
x-spec-rule-kind: behavioral
x-spec-rule-scope: cross-context
---

# Statement

An [order](../concepts/order.md) in stage `awaiting payment` must transition to `cancelled` with reason `payment lapsed` upon receiving [Payment Lapsed](../events/billing.md#payment-lapsed), and an order in stage `confirmed` must transition to `cancelled` with reason `shipment unfulfillable` upon receiving [Shipment Unfulfillable](../events/shipping.md#shipment-unfulfillable).

# Explanation

[Billing](../contexts/billing.md) owns payment lapse decisions ([BR-BIL-003](br-bil-003-lapse-of-unpaid-payments.md)) and [Shipping](../contexts/shipping.md) owns shipment fulfillability decisions ([BR-SHP-007](br-shp-007-unfulfillable-shipment.md)).

# Examples

| Current order stage | Received event | Resulting stage and reason |
| :---- | :---- | :---- |
| `awaiting payment` | `Payment Lapsed` | `cancelled` (`payment lapsed`) |
| `confirmed` | `Shipment Unfulfillable` | `cancelled` (`shipment unfulfillable`) |
| `cancelled` (`customer request`) | `Payment Lapsed` | `cancelled` (`customer request`, preserved) |

# Applies in

[ORD-R002](../reactions/ordering.md#ord-r002-cancel-lapsed-payment-order) · [ORD-R003](../reactions/ordering.md#ord-r003-cancel-unfulfillable-order)
