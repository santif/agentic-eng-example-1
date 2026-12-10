---
type: Business Rule
title: "BR-SHP-015 Dispatch handover timestamp"
description: "A shipment's physical handover timestamp lies between its picking timestamp and current Shop time inclusive."
tags: [shipping, dispatch, time]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:10:00-03:00" }
verified:
  - { by: "process:specctl-attester", at: "2026-12-10T20:44:12Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:05:40Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:11:30Z" }
x-spec-id: BR-SHP-015
x-spec-rule-kind: behavioral
x-spec-rule-scope: transition
---

# Statement

A [carrier](../concepts/carrier.md)'s collection confirmation in [UC-007](../use-cases/uc-007-dispatch-a-shipment.md) may be accepted only when its reported physical `handover timestamp` in [Shop time](../concepts/order-cut-off.md#shop-time) satisfies `picking timestamp <= handover timestamp <= current Shop time`, where `picking timestamp` is the Shop time recorded when the [shipment](../concepts/shipment.md) entered stage `picked` in [UC-006](../use-cases/uc-006-pick-a-shipment.md).

# Explanation

Bounding `handover timestamp` below by `picking timestamp` guarantees physical collection follows completed picking, while bounding it above by `current Shop time` accepts delayed carrier collection notifications (for example, physical collection at `08:30` confirmed at `12:00`) while refusing future handover timestamps.

# Examples

Shipment picked Wednesday `07:40`:

| Confirmation received at (`now`) | Reported `handover timestamp` | Verdict |
| :---- | :---- | :---- |
| Wednesday `07:40` | Wednesday `07:40` | allowed (exact lower boundary: `07:40 <= 07:40 <= 07:40`) |
| Wednesday `08:30` | Wednesday `08:30` | allowed |
| Wednesday `12:00` (delayed carrier confirmation) | Wednesday `08:30` | allowed (`07:40 <= 08:30 <= 12:00`) |
| Wednesday `08:30` | Wednesday `07:39` | refused (earlier than `picking timestamp`) |
| Wednesday `08:30` | Wednesday `08:35` | refused (later than current Shop time) |

# Enforcement

[Shipping](../contexts/shipping.md) refuses a dispatch confirmation whose physical `handover timestamp` falls earlier than `picking timestamp` or later than `current Shop time` while preserving shipment state.

# Applies in

[UC-007](../use-cases/uc-007-dispatch-a-shipment.md)
