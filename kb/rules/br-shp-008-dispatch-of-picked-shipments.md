---
type: Business Rule
title: "BR-SHP-008 Dispatch of picked shipments"
description: "A shipment may transition to dispatched only when its current stage is picked."
tags: [shipping, dispatch]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:10:00-03:00" }
verified:
  - { by: "process:specctl-attester", at: "2026-12-10T20:44:12Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:05:40Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:11:30Z" }
x-spec-id: BR-SHP-008
x-spec-rule-kind: behavioral
x-spec-rule-scope: transition
---

# Statement

A [shipment](../concepts/shipment.md) may transition to stage `dispatched` only when its current stage is `picked`.

# Explanation

Shipping decides dispatch strictly from physical fulfillment readiness once picking confirms at least one positive picked quantity. For shipments already in `dispatched`, `delivered`, or `delivery failed`, [UC-007](../use-cases/uc-007-dispatch-a-shipment.md) evaluates repeated-submission idempotence and conflict checks ([BR-GEN-001](br-gen-001-repeated-requests.md), [BR-SHP-010](br-shp-010-tracking-number-permanence.md)) prior to this stage guard. When a delayed confirmation arrives for a shipment in `cancelled` (from `picked`) with a valid `handover timestamp` under [BR-SHP-015](br-shp-015-dispatch-handover-timestamp.md), Shipping refuses dispatch while logging the carrier custody details and escalating to manual parcel recovery ([UC-007](../use-cases/uc-007-dispatch-a-shipment.md) extension 3d).

# Examples

| Current shipment stage | Dispatch request | Verdict |
| :---- | :---- | :---- |
| `picked` | Carrier `C-1`, `TRACK-22`, handover `08:30` | allowed (transitions to `dispatched`) |
| `awaiting picking` | Carrier `C-1`, `TRACK-22`, handover `08:30` | refused (stage is `awaiting picking`) |
| `cancelled` | Carrier `C-1`, `TRACK-22`, handover `08:30` | refused (stage is `cancelled`) |
| `unfulfillable` | Carrier `C-1`, `TRACK-22`, handover `08:30` | refused (stage is `unfulfillable`) |

# Enforcement

[Shipping](../contexts/shipping.md) accepts fresh dispatch confirmations exclusively for stored shipments in stage `picked`, refusing every other shipment stage or order number.

# Applies in

[UC-007](../use-cases/uc-007-dispatch-a-shipment.md)
