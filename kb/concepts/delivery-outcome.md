---
type: Noun Concept
title: "delivery outcome"
description: "A delivery outcome is a carrier's final report stating either delivery with timestamp or failure with failure reason."
tags: [shipping, ordering, choice, delivery]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T11:10:00-03:00" }
x-spec-concept-kind: choice
x-spec-owner-context: shipping
---

# Definition

The single terminal report transmitted by a [carrier](carrier.md) stating the result of its delivery attempt for a dispatched [shipment](shipment.md).

# Classification

- Concept kind: `choice`
- Owner context: [Shipping](../contexts/shipping.md) (communicated to [Ordering](../contexts/ordering.md) via [Shipment Delivered](../events/shipping.md#shipment-delivered) or [Delivery Failed](../events/shipping.md#delivery-failed))

# Structure

Closed two-case permanent choice:

- `delivered`: carries delivery timestamp in [Shop time](order-cut-off.md#shop-time).
- `failed`: carries one [failure reason](#failure-reason).

## failure reason

Closed three-case physical classification attached exclusively to case `failed`:

- `recipient absent`: the carrier arrived at the delivery address and recorded `recipient absent`.
- `parcel damaged`: consignment suffered damage in transit.
- `parcel lost`: consignment was lost in transit.

# Verb concepts

- a [carrier](carrier.md) *reports* a delivery outcome
- a delivery outcome *concludes* exactly one dispatched [shipment](shipment.md)

# Governing rules

[BR-SHP-011](../rules/br-shp-011-one-delivery-outcome.md) · [BR-SHP-013](../rules/br-shp-013-delivery-outcome-timestamp.md) · [BR-SHP-014](../rules/br-shp-014-dispatching-carrier-authority.md) · [BR-ORD-020](../rules/br-ord-020-refund-on-failed-delivery.md) · [BR-ORD-021](../rules/br-ord-021-line-refund.md)
