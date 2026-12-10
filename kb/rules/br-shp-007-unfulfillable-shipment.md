---
type: Business Rule
title: "BR-SHP-007 Unfulfillable shipment"
description: "A shipment whose picking result records zero on every line is classified as unfulfillable."
tags: [shipping, picking, lifecycle]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:10:00-03:00" }
verified:
  - { by: "process:specctl-attester", at: "2026-12-10T20:44:12Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:05:40Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:11:30Z" }
x-spec-id: BR-SHP-007
x-spec-rule-kind: definitional
x-spec-rule-scope: classification
---

# Statement

A [shipment](../concepts/shipment.md) is classified into stage `unfulfillable` when every [picked quantity](../concepts/shipment-line.md#picked-quantity) in its valid [picking result](../concepts/picking-result.md) equals `0`, and into stage `picked` when at least one line carries a positive picked quantity.

# Explanation

Stage `unfulfillable` is terminal, announces [Shipment Unfulfillable](../events/shipping.md#shipment-unfulfillable), and triggers automatic order cancellation ([BR-ORD-019](br-ord-019-automatic-cancellation.md)).

# Examples

| Picked quantities | Resulting shipment stage | Output event |
| :---- | :---- | :---- |
| `540 g`, `0 g`, `2 pieces` | `picked` | `Shipment Picked` |
| `0 g`, `0 g`, `0 pieces` | `unfulfillable` | `Shipment Unfulfillable` |

# Applies in

[UC-006](../use-cases/uc-006-pick-a-shipment.md)
