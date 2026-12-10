---
type: Business Rule
title: "BR-SHP-013 Delivery outcome timestamp"
description: "A delivered outcome timestamp lies between the shipment's physical handover timestamp and current Shop time inclusive."
tags: [shipping, delivery, time]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:10:00-03:00" }
verified:
  - { by: "process:specctl-attester", at: "2026-12-10T20:44:12Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:05:40Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:11:30Z" }
x-spec-id: BR-SHP-013
x-spec-rule-kind: behavioral
x-spec-rule-scope: transition
---

# Statement

A `delivered` [delivery outcome](../concepts/delivery-outcome.md) may be recorded only when its reported delivery timestamp in [Shop time](../concepts/order-cut-off.md#shop-time) satisfies `handover timestamp <= delivery timestamp <= current Shop time`, where `handover timestamp` is the physical collection time recorded during dispatch ([UC-007](../use-cases/uc-007-dispatch-a-shipment.md)).

# Explanation

Comparing against physical `handover timestamp` (itself bounded below by `picking timestamp` under [BR-SHP-015](br-shp-015-dispatch-handover-timestamp.md)), distinct from dispatch recording time, accommodates delayed carrier notifications: a carrier that collected a parcel at `08:30`, delivered it at `11:20`, and transmitted collection confirmation at `12:00` followed by delivery confirmation at `12:05` passes validation while enforcing chronological bounds between physical handover and current Shop time. Carrier reporting timeliness relative to the 48-hour line refund window ([BR-ORD-021](br-ord-021-line-refund.md)) is governed by carrier operational agreements.

# Examples

Order cut-off Tuesday `20:00`; physical `handover timestamp` Wednesday `08:30`:

| Dispatch recorded at | Report received at (`now`) | Reported `delivery timestamp` | Verdict |
| :---- | :---- | :---- | :---- |
| Wednesday `08:30` | Wednesday `08:30` | Wednesday `08:30` | allowed (exact lower boundary: `08:30 <= 08:30 <= 08:30`) |
| Wednesday `08:30` | Wednesday `11:20` | Wednesday `11:20` | allowed |
| Wednesday `12:00` (delayed carrier confirmation) | Wednesday `12:05` | Wednesday `11:20` | allowed (`08:30 <= 11:20 <= 12:05`) |
| Wednesday `08:30` | Wednesday `11:20` | Wednesday `08:29` | refused (earlier than `handover timestamp`) |
| Wednesday `08:30` | Wednesday `11:20` | Wednesday `11:25` | refused (later than current Shop time) |

# Enforcement

[Shipping](../contexts/shipping.md) refuses a `delivered` outcome report whose delivery timestamp falls earlier than `handover timestamp` or later than current Shop time while preserving shipment state.

# Applies in

[UC-008](../use-cases/uc-008-report-a-delivery-outcome.md)
