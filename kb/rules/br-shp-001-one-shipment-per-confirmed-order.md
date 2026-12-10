---
type: Business Rule
title: "BR-SHP-001 One shipment per confirmed order"
description: "Each confirmed order receives exactly one shipment."
tags: [shipping, lifecycle]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:10:00-03:00" }
verified:
  - { by: "process:specctl-attester", at: "2026-12-10T20:44:12Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:05:40Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:11:30Z" }
x-spec-id: BR-SHP-001
x-spec-rule-kind: behavioral
x-spec-rule-scope: cross-context
---

# Statement

[Shipping](../contexts/shipping.md) must create exactly one [shipment](../concepts/shipment.md) per [order](../concepts/order.md) upon receiving [Order Confirmed](../events/ordering.md#order-confirmed), containing one [shipment line](../concepts/shipment-line.md) per confirmed [order line](../concepts/order-line.md).

# Explanation

Shipping receives orders exclusively upon confirmation. Emission-order delivery and application per order number ([FR-GEN-011](../requirements/general.md#contexts-and-announcements)) ensure [Order Confirmed](../events/ordering.md#order-confirmed) precedes any subsequent [Order Cancelled](../events/ordering.md#order-cancelled) for a confirmed order, and repeated deliveries of `Order Confirmed` preserve the existing shipment.

# Examples

| Shipment state when `Order Confirmed` arrives | Result |
| :---- | :---- |
| Initial | Create one shipment in `awaiting picking` |
| Existing shipment in any stage | Preserve existing shipment |

# Applies in

[SHP-R001](../reactions/shipping.md#shp-r001-create-shipment)
