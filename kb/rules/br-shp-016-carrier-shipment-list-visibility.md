---
type: Business Rule
title: "BR-SHP-016 Carrier shipment list visibility"
description: "Carrier shipment listings expose solely picked shipments eligible for collection and post-dispatch shipments whose recorded dispatching carrier matches the authenticated carrier."
tags: [shipping, dispatch, delivery]
status: draft
generated: { by: "antigravity/gemini-4-carbon", at: "2026-12-12T10:00:00Z" }
x-spec-id: BR-SHP-016
x-spec-rule-kind: behavioral
x-spec-rule-scope: context-wide
---

# Statement

When an authenticated [carrier](../concepts/carrier.md) lists [shipments](../concepts/shipment.md), [Shipping](../contexts/shipping.md) includes exclusively:

1. shipments currently in [stage](../concepts/shipment.md#stage) `picked` (available for physical collection and dispatch by any carrier under [UC-007](../use-cases/uc-007-dispatch-a-shipment.md)), and
2. shipments currently in stage `dispatched`, `delivered`, or `delivery failed` whose recorded dispatching carrier identifier equals the authenticated carrier.

Every shipment in stage `awaiting picking`, `unfulfillable`, or `cancelled`, and every post-dispatch shipment assigned to another carrier, is excluded.

# Examples

| Shipment stage | Recorded dispatching carrier | Authenticated requesting carrier | Visibility in carrier list |
| :---- | :---- | :---- | :---- |
| `awaiting picking` | `none` | `CARR-1` | excluded |
| `picked` | `none` | `CARR-1` | included |
| `unfulfillable` | `none` | `CARR-1` | excluded |
| `cancelled` | `none` | `CARR-1` | excluded |
| `dispatched` | `CARR-1` | `CARR-1` | included |
| `dispatched` | `CARR-2` | `CARR-1` | excluded |
| `delivered` | `CARR-1` | `CARR-1` | included |
| `delivered` | `CARR-2` | `CARR-1` | excluded |
| `delivery failed` | `CARR-1` | `CARR-1` | included |
| `delivery failed` | `CARR-2` | `CARR-1` | excluded |

# Enforcement

[Shipping](../contexts/shipping.md) enforces this visibility boundary on every [UC-017](../use-cases/uc-017-list-carrier-shipments.md) query prior to applying optional search or stage narrowing so one carrier never observes parcels dispatched by another carrier, consistent with dispatching carrier authority in [BR-SHP-014](br-shp-014-dispatching-carrier-authority.md).

# Applies in

[UC-017](../use-cases/uc-017-list-carrier-shipments.md)
