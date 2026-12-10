---
type: Business Rule
title: "BR-SHP-012 Shipment of a cancelled order"
description: "Order cancellation transitions an awaiting-picking or picked shipment to terminal stage cancelled."
tags: [shipping, lifecycle]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:10:00-03:00" }
verified:
  - { by: "process:specctl-attester", at: "2026-12-10T20:44:12Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:05:40Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:11:30Z" }
x-spec-id: BR-SHP-012
x-spec-rule-kind: behavioral
x-spec-rule-scope: cross-context
---

# Statement

Upon receiving [Order Cancelled](../events/ordering.md#order-cancelled), [Shipping](../contexts/shipping.md) must transition a matching [shipment](../concepts/shipment.md) in stage `awaiting picking` or `picked` to terminal stage `cancelled`. Stage `cancelled` is terminal and halts picking ([BR-SHP-002](br-shp-002-picking-after-cut-off.md)) and carrier dispatch ([BR-SHP-008](br-shp-008-dispatch-of-picked-shipments.md)).

# Explanation

Cancelling a `picked` shipment prior to carrier handover halts dispatch of any parcel whose order Ordering has cancelled; the picker returns packed produce to stock. Shipments already handed to a carrier (`dispatched`, `delivered`, `delivery failed`) preserve their recorded stage and escalate to manual parcel recovery, while terminal `unfulfillable` or `cancelled` shipments preserve their recorded stage (see [SHP-R002](../reactions/shipping.md#shp-r002-cancel-shipment-before-handover)). When a delayed [UC-007](../use-cases/uc-007-dispatch-a-shipment.md) confirmation arrives after cancellation of a `picked` shipment and reports a physical `handover timestamp` satisfying [BR-SHP-015](br-shp-015-dispatch-handover-timestamp.md), Shipping preserves terminal stage `cancelled` while logging the carrier custody details and escalating to manual parcel recovery.

# Examples

| Shipment stage on `Order Cancelled` | Resulting stage | Dispatch eligibility |
| :---- | :---- | :---- |
| `awaiting picking` | `cancelled` | Refused ([BR-SHP-008](br-shp-008-dispatch-of-picked-shipments.md)) |
| `picked` | `cancelled` | Refused ([BR-SHP-008](br-shp-008-dispatch-of-picked-shipments.md)) |
| `unfulfillable`, `cancelled` | Preserved | Refused |
| `dispatched`, `delivered`, `delivery failed` | Preserved (escalated operationally) | Already dispatched |

# Applies in

[SHP-R002](../reactions/shipping.md#shp-r002-cancel-shipment-before-handover)
