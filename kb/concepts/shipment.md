---
type: Noun Concept
title: "shipment"
description: "A shipment is the physical parcel prepared, dispatched, and delivered to fulfil one confirmed order."
tags: [shipping, subject, lifecycle]
status: draft
generated: { by: "antigravity/gemini-4-carbon", at: "2026-12-12T09:45:00Z" }
x-spec-concept-kind: subject
x-spec-owner-context: shipping
---

# Definition

The physical consignment prepared, handed to a [carrier](carrier.md), and delivered to fulfil one confirmed [order](order.md).

# Classification

- Concept kind: `subject`
- Owner context: [Shipping](../contexts/shipping.md)

# Structure

- Correlated one-to-one with a confirmed order by [order number](order-number.md) ([BR-SHP-001](../rules/br-shp-001-one-shipment-per-confirmed-order.md)).
- **Shipment header** (permanent fields copied at creation in [SHP-R001](../reactions/shipping.md#shp-r001-create-shipment)): [order number](order-number.md), [delivery date](delivery-date.md), [order cut-off](order-cut-off.md), [delivery address](delivery-address.md), optional `delivery note` (when present on [Order Confirmed](../events/ordering.md#order-confirmed)), and ordered [shipment lines](shipment-line.md) with requested quantities.

## stage

Forward-only categorization scheme partitioning every shipment into one stage:

| Stage | Meaning |
| :---- | :---- |
| `awaiting picking` | Created upon order confirmation; eligible for picking at or after cut-off. |
| `picked` | Complete picking result recorded with at least one positive picked quantity. |
| `unfulfillable` | Complete picking result recorded with `0` on every line (terminal). |
| `dispatched` | Carrier collected parcel under a permanent unique tracking number and physical handover timestamp. |
| `delivered` | Dispatching carrier reported delivery to recipient (terminal). |
| `delivery failed` | Dispatching carrier reported permanent delivery failure (terminal). |
| `cancelled` | Order cancelled while shipment stood `awaiting picking` or `picked` prior to carrier handover (terminal). |

# Stage properties

Every row lists the full set of properties present in that stage. Line-level stage properties are defined in [shipment line](shipment-line.md#stage-properties).

| Stage | Complete set of present properties |
| :---- | :---- |
| `awaiting picking` | Shipment header (lines in awaiting-picking state) |
| `picked` | Shipment header with picked lines; recorded [picking result](picking-result.md) with positive picked quantity on at least one line; picking timestamp |
| `unfulfillable` | Shipment header with picked lines; recorded picking result with `0` on every line; picking timestamp |
| `dispatched` | All `picked` properties; [carrier](carrier.md) identifier; [tracking number](tracking-number.md); handover timestamp (physical collection time in Shop time); dispatch recording timestamp |
| `delivered` | All `dispatched` properties; delivery timestamp |
| `delivery failed` | All `dispatched` properties; [failure reason](delivery-outcome.md#failure-reason) |
| `cancelled` (from `awaiting picking`) | Shipment header (lines in awaiting-picking state); cancellation timestamp |
| `cancelled` (from `picked`) | Shipment header with picked lines; recorded [picking result](picking-result.md); picking timestamp; cancellation timestamp |

# Verb concepts

- an [order](order.md) *is fulfilled by* at most one shipment
- a shipment *includes* one or more [shipment lines](shipment-line.md)
- a [picker](picker.md) *states* a [picking result](picking-result.md) for a shipment
- a [carrier](carrier.md) *dispatches* a shipment under a [tracking number](tracking-number.md)
- a [delivery outcome](delivery-outcome.md) *concludes* a dispatched shipment

# Governing rules

[BR-SHP-001](../rules/br-shp-001-one-shipment-per-confirmed-order.md) · [BR-SHP-002](../rules/br-shp-002-picking-after-cut-off.md) · [BR-SHP-007](../rules/br-shp-007-unfulfillable-shipment.md) · [BR-SHP-008](../rules/br-shp-008-dispatch-of-picked-shipments.md) · [BR-SHP-010](../rules/br-shp-010-tracking-number-permanence.md) · [BR-SHP-011](../rules/br-shp-011-one-delivery-outcome.md) · [BR-SHP-012](../rules/br-shp-012-shipment-of-a-cancelled-order.md) · [BR-SHP-013](../rules/br-shp-013-delivery-outcome-timestamp.md) · [BR-SHP-014](../rules/br-shp-014-dispatching-carrier-authority.md) · [BR-SHP-015](../rules/br-shp-015-dispatch-handover-timestamp.md) · [BR-SHP-016](../rules/br-shp-016-carrier-shipment-list-visibility.md) · [BR-SHP-017](../rules/br-shp-017-carrier-shipment-list-filtering-and-sort-order.md)
