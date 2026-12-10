---
type: Noun Concept
title: "tracking number"
description: "A tracking number is the permanent globally unique carrier identifier assigned to a dispatched shipment."
tags: [shipping, ordering, identifier, dispatch]
status: draft
generated: { by: "antigravity/gemini-4-neon", at: "2026-12-10T22:36:30Z" }
x-spec-concept-kind: identifier
x-spec-owner-context: shipping
---

# Definition

The identifier issued by a [carrier](carrier.md) to trace a dispatched [shipment](shipment.md) from collection through delivery.

# Classification

- Concept kind: `identifier`
- Owner context: [Shipping](../contexts/shipping.md) (communicated to [Ordering](../contexts/ordering.md) via [Shipment Dispatched](../events/shipping.md#shipment-dispatched))

# Structure

- Length from `1` to `64` Unicode code points, with no Unicode control characters and visible characters (neither Unicode `White_Space` nor control) at both first and last positions ([BR-SHP-009](../rules/br-shp-009-tracking-number-form.md)).
- Assigned once at dispatch, permanent thereafter, and globally unique across all shipments ([BR-SHP-010](../rules/br-shp-010-tracking-number-permanence.md)).

# Examples

`TRACK-22`

# Governing rules

[BR-SHP-009](../rules/br-shp-009-tracking-number-form.md) · [BR-SHP-010](../rules/br-shp-010-tracking-number-permanence.md)
