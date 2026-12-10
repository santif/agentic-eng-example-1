---
type: Business Rule
title: "BR-SHP-011 One delivery outcome"
description: "A delivery outcome may be recorded only when the shipment is dispatched, at most once per shipment."
tags: [shipping, delivery]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:10:00-03:00" }
verified:
  - { by: "process:specctl-attester", at: "2026-12-10T20:44:12Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:05:40Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:11:30Z" }
x-spec-id: BR-SHP-011
x-spec-rule-kind: behavioral
x-spec-rule-scope: transition
---

# Statement

A [delivery outcome](../concepts/delivery-outcome.md) may be recorded only when the [shipment](../concepts/shipment.md) stands in stage `dispatched`, and every shipment must receive at most one final delivery outcome.

# Explanation

Dispatching carrier authority is governed separately by [BR-SHP-014](br-shp-014-dispatching-carrier-authority.md) and delivery timestamp bounds by [BR-SHP-013](br-shp-013-delivery-outcome-timestamp.md). For shipments already in `delivered` or `delivery failed`, [UC-008](../use-cases/uc-008-report-a-delivery-outcome.md) evaluates repeated-report idempotence ([BR-GEN-001](br-gen-001-repeated-requests.md)): repeating the identical outcome from the dispatching carrier returns original acceptance, while any conflicting outcome is refused.

# Examples

Shipment dispatched by `C-1` with physical `handover timestamp` Wednesday `08:30`, report received at `11:20`:

| Current shipment state | Incoming report | Verdict |
| :---- | :---- | :---- |
| `dispatched` by `C-1` (`handover 08:30`) | `C-1`: `delivered` at `11:20` (received `11:20`) | allowed (transitions to `delivered`) |
| `delivered` (`11:20`) by `C-1` | `C-1`: `delivered` at `11:20` (received `11:25`) | original acceptance returned |
| `delivered` (`11:20`) by `C-1` | `C-1`: `failed` (`parcel lost`, received `11:25`) | refused (outcome conflict) |
| `picked` | `C-1`: `delivered` at `11:20` (received `11:20`) | refused (stage is `picked`) |

# Enforcement

[Shipping](../contexts/shipping.md) refuses fresh outcome reports targeting shipments in stages distinct from `dispatched` and refuses conflicting outcomes on already concluded shipments.

# Applies in

[UC-008](../use-cases/uc-008-report-a-delivery-outcome.md)
