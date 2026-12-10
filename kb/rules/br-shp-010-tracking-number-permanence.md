---
type: Business Rule
title: "BR-SHP-010 Tracking number permanence"
description: "A dispatched shipment must keep its assigned tracking number permanently, and each tracking number must identify at most one shipment."
tags: [shipping, dispatch]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:10:00-03:00" }
verified:
  - { by: "process:specctl-attester", at: "2026-12-10T20:44:12Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:05:40Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:11:30Z" }
x-spec-id: BR-SHP-010
x-spec-rule-kind: behavioral
x-spec-rule-scope: context-wide
---

# Statement

Once assigned to a dispatched [shipment](../concepts/shipment.md), a [tracking number](../concepts/tracking-number.md) must remain permanently bound to that shipment and its dispatching [carrier](../concepts/carrier.md), and each tracking number must identify at most one shipment across [Shipping](../contexts/shipping.md).

# Examples

| Recorded dispatch | Incoming dispatch request | Verdict |
| :---- | :---- | :---- |
| `O-1001`, `C-1`, `TRACK-22`, handover `08:30` | `O-1001`, `C-1`, `TRACK-22`, handover `08:30` | original acceptance returned ([BR-GEN-001](br-gen-001-repeated-requests.md)) |
| `O-1001`, `C-1`, `TRACK-22`, handover `08:30` | `O-1001`, `C-1`, `TRACK-23`, handover `08:30` | refused (tracking number conflict) |
| `O-1001`, `C-1`, `TRACK-22`, handover `08:30` | `O-1001`, `C-2`, `TRACK-22`, handover `08:30` | refused (carrier conflict) |
| `O-1001`, `C-1`, `TRACK-22`, handover `08:30` | `O-1001`, `C-1`, `TRACK-22`, handover `08:45` | refused (handover timestamp conflict) |
| `O-1001`, `C-1`, `TRACK-22`, handover `08:30` | `O-1002`, `C-1`, `TRACK-22`, handover `08:30` | refused (tracking number assigned to another shipment) |

# Enforcement

[Shipping](../contexts/shipping.md) refuses any dispatch confirmation changing a shipment's tracking number, carrier, or handover timestamp, or assigning a tracking number already bound to another shipment.

# Applies in

[UC-007](../use-cases/uc-007-dispatch-a-shipment.md)
