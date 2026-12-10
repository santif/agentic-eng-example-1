---
type: Business Rule
title: "BR-SHP-014 Dispatching carrier authority"
description: "Only the carrier recorded at shipment dispatch may report its delivery outcome."
tags: [shipping, delivery]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:10:00-03:00" }
verified:
  - { by: "process:specctl-attester", at: "2026-12-10T20:44:12Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:05:40Z" }
  - { by: "process:specctl-attester", at: "2026-12-10T21:11:30Z" }
x-spec-id: BR-SHP-014
x-spec-rule-kind: behavioral
x-spec-rule-scope: transition
---

# Statement

A [carrier](../concepts/carrier.md) may report a [delivery outcome](../concepts/delivery-outcome.md) for a [shipment](../concepts/shipment.md) only when its authenticated carrier identifier equals the dispatching carrier identifier recorded on that shipment during [UC-007](../use-cases/uc-007-dispatch-a-shipment.md).

# Examples

| Dispatching carrier on shipment | Reporting carrier | Verdict |
| :---- | :---- | :---- |
| `C-1` | `C-1` | allowed |
| `C-1` | `C-2` | refused (reporting carrier differs from dispatching carrier) |

# Enforcement

[Shipping](../contexts/shipping.md) refuses any delivery outcome report submitted by a carrier distinct from the dispatching carrier while preserving shipment state.

# Applies in

[UC-008](../use-cases/uc-008-report-a-delivery-outcome.md)
